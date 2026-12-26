//! AVFoundation camera backend for macOS.
//!
//! A worker thread owns the AVCaptureSession and converts the latest BGRA
//! pixel buffer from the video-data delegate into the same RGBA snapshot
//! contract as the Windows and Linux backends.

use std::ffi::{CStr, c_char, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{
    AnyClass, AnyObject, AnyProtocol, Bool as ObjcBool, ClassBuilder, NSObject, Sel,
};
use objc2::{ClassType, class, msg_send, sel};
use objc2_foundation::NSString;

use crate::photo::save_photo;
use crate::{CameraDevice, CameraFrame, CameraSnapshot};

const FRAME_TIMEOUT: Duration = Duration::from_secs(8);
const POLL_TIMEOUT_MS: u64 = 16;
const K_CV_PIXEL_FORMAT_TYPE_32_BGRA: u32 = 0x4247_5241;
const K_CV_PIXEL_BUFFER_LOCK_READ_ONLY: u64 = 1;
const DELIVERY_QUEUE_LABEL: &CStr = c"dev.ansa.camera";

#[repr(C)]
struct CMSampleBuffer {
    _private: [u8; 0],
}

#[repr(C)]
struct CVPixelBuffer {
    _private: [u8; 0],
}

type CVReturn = i32;
type OSType = u32;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetImageBuffer(sample_buffer: *mut CMSampleBuffer) -> *mut CVPixelBuffer;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferLockBaseAddress(pixel_buffer: *mut CVPixelBuffer, lock_flags: u64) -> CVReturn;
    fn CVPixelBufferUnlockBaseAddress(
        pixel_buffer: *mut CVPixelBuffer,
        unlock_flags: u64,
    ) -> CVReturn;
    fn CVPixelBufferGetBaseAddress(pixel_buffer: *mut CVPixelBuffer) -> *mut c_void;
    fn CVPixelBufferGetBytesPerRow(pixel_buffer: *mut CVPixelBuffer) -> usize;
    fn CVPixelBufferGetWidth(pixel_buffer: *mut CVPixelBuffer) -> usize;
    fn CVPixelBufferGetHeight(pixel_buffer: *mut CVPixelBuffer) -> usize;
    fn CVPixelBufferGetPixelFormatType(pixel_buffer: *mut CVPixelBuffer) -> OSType;
    static kCVPixelBufferPixelFormatTypeKey: *const c_void;
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *mut c_void) -> *mut c_void;
    fn dispatch_release(object: *mut c_void);
    fn dispatch_sync_f(
        queue: *mut c_void,
        context: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );
}

pub(super) enum Message {
    Select(String),
    Capture(Arc<CameraFrame>, bool, PathBuf),
    Stop,
    Frame(u64, Result<CameraFrame, String>),
}

struct DelegateState {
    tx: Sender<Message>,
    generation: u64,
}

struct MacDevice {
    info: CameraDevice,
    object: Retained<AnyObject>,
}

impl Clone for MacDevice {
    fn clone(&self) -> Self {
        Self {
            info: self.info.clone(),
            object: self.object.clone(),
        }
    }
}

static DELEGATE_CLASS: OnceLock<Result<&'static AnyClass, String>> = OnceLock::new();

fn delegate_class() -> Result<&'static AnyClass, String> {
    match DELEGATE_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"AnsaCameraOutputDelegate", NSObject::class())
            .ok_or_else(|| "Could not register the macOS camera delegate.".to_owned())?;
        builder.add_ivar::<usize>(c"_state");
        if let Some(protocol) = AnyProtocol::get(c"AVCaptureVideoDataOutputSampleBufferDelegate") {
            builder.add_protocol(protocol);
        }
        unsafe {
            builder.add_method(
                sel!(captureOutput:didOutputSampleBuffer:fromConnection:),
                capture_output as extern "C-unwind" fn(_, _, _, _, _),
            );
        }
        Ok(builder.register())
    }) {
        Ok(class) => Ok(*class),
        Err(error) => Err(error.clone()),
    }
}

unsafe fn delegate_state(this: &AnyObject) -> Option<&'static DelegateState> {
    let class = AnyClass::get(c"AnsaCameraOutputDelegate")?;
    let ivar = class.instance_variable(c"_state")?;
    let base = (this as *const AnyObject).cast::<u8>();
    let slot = unsafe { base.offset(ivar.offset()).cast::<usize>() };
    let pointer = unsafe { *slot } as *const DelegateState;
    if pointer.is_null() {
        None
    } else {
        Some(unsafe { &*pointer })
    }
}

extern "C-unwind" fn capture_output(
    this: &AnyObject,
    _cmd: Sel,
    _output: *mut AnyObject,
    sample_buffer: *mut c_void,
    _connection: *mut AnyObject,
) {
    let Some(state) = (unsafe { delegate_state(this) }) else {
        return;
    };
    let result = if sample_buffer.is_null() {
        Err("Camera returned an empty frame.".to_owned())
    } else {
        unsafe { sample_buffer_to_frame(sample_buffer.cast::<CMSampleBuffer>()) }
    };
    let _ = state.tx.send(Message::Frame(state.generation, result));
}

unsafe fn sample_buffer_to_frame(sample: *mut CMSampleBuffer) -> Result<CameraFrame, String> {
    let image = unsafe { CMSampleBufferGetImageBuffer(sample) };
    if image.is_null() {
        return Err("Camera returned an empty frame.".to_owned());
    }
    if unsafe { CVPixelBufferGetPixelFormatType(image) } != K_CV_PIXEL_FORMAT_TYPE_32_BGRA {
        return Err("Camera returned an unsupported frame format.".to_owned());
    }
    let width = unsafe { CVPixelBufferGetWidth(image) };
    let height = unsafe { CVPixelBufferGetHeight(image) };
    let stride = unsafe { CVPixelBufferGetBytesPerRow(image) };
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err("Camera returned an invalid frame size.".to_owned());
    }
    if unsafe { CVPixelBufferLockBaseAddress(image, K_CV_PIXEL_BUFFER_LOCK_READ_ONLY) } != 0 {
        return Err("Could not lock the camera frame.".to_owned());
    }
    let base = unsafe { CVPixelBufferGetBaseAddress(image) };
    let result = if base.is_null() {
        Err("Camera returned an empty frame.".to_owned())
    } else {
        match stride.checked_mul(height) {
            Some(length) => {
                let data = unsafe { std::slice::from_raw_parts(base.cast::<u8>(), length) };
                crate::frame::bgra_to_rgba(data, width, height, stride)
            }
            None => Err("Camera returned an invalid frame size.".to_owned()),
        }
    };
    unsafe {
        let _ = CVPixelBufferUnlockBaseAddress(image, K_CV_PIXEL_BUFFER_LOCK_READ_ONLY);
    }
    result
}

fn nsstring_to_string(value: *mut AnyObject) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let string: &NSString = unsafe { &*value.cast::<NSString>() };
    Some(string.to_string())
}

fn ns_error_message(error: *mut AnyObject) -> Option<String> {
    if error.is_null() {
        return None;
    }
    let description: *mut AnyObject = unsafe { msg_send![error, localizedDescription] };
    nsstring_to_string(description)
}

fn denied_error() -> String {
    "Camera access was denied. Allow ansa to use the camera in System Settings > Privacy & Security > Camera."
        .to_owned()
}

fn ensure_camera_access(stopped: &AtomicBool) -> Result<(), String> {
    autoreleasepool(|_| {
        let media_type = NSString::from_str("vide");
        let status: isize = unsafe {
            msg_send![
                class!(AVCaptureDevice),
                authorizationStatusForMediaType: &*media_type
            ]
        };
        match status {
            // AVAuthorizationStatusAuthorized
            3 => Ok(()),
            // Restricted or denied.
            1 | 2 => Err(denied_error()),
            // Not determined: ask the user once and wait for the answer.
            0 => {
                let (tx, rx) = mpsc::channel();
                let block = RcBlock::new(move |granted: ObjcBool| {
                    let _ = tx.send(granted.as_bool());
                });
                let _: () = unsafe {
                    msg_send![
                        class!(AVCaptureDevice),
                        requestAccessForMediaType: &*media_type,
                        completionHandler: &*block
                    ]
                };
                loop {
                    if stopped.load(Ordering::Relaxed) {
                        return Err("Camera access request was cancelled.".to_owned());
                    }
                    match rx.recv_timeout(Duration::from_millis(100)) {
                        Ok(true) => return Ok(()),
                        Ok(false) => return Err(denied_error()),
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            return Err("Camera access request did not finish.".to_owned());
                        }
                    }
                }
            }
            _ => Err("Camera access is unavailable on this Mac.".to_owned()),
        }
    })
}

fn enumerate_devices() -> Result<Vec<MacDevice>, String> {
    autoreleasepool(|_| {
        let media_type = NSString::from_str("vide");
        let array: *mut AnyObject = unsafe {
            msg_send![
                class!(AVCaptureDevice),
                devicesWithMediaType: &*media_type
            ]
        };
        if array.is_null() {
            return Ok(Vec::new());
        }
        let count: usize = unsafe { msg_send![array, count] };
        let mut devices = Vec::new();
        for index in 0..count.min(64) {
            let object: *mut AnyObject = unsafe { msg_send![array, objectAtIndex: index] };
            if object.is_null() {
                continue;
            }
            let id_object: *mut AnyObject = unsafe { msg_send![object, uniqueID] };
            let Some(id) = nsstring_to_string(id_object) else {
                continue;
            };
            let name_object: *mut AnyObject = unsafe { msg_send![object, localizedName] };
            let name = nsstring_to_string(name_object).unwrap_or_else(|| "Camera".to_owned());
            let Some(object) = (unsafe { Retained::retain(object) }) else {
                continue;
            };
            devices.push(MacDevice {
                info: CameraDevice { id, name },
                object,
            });
        }
        Ok(devices)
    })
}

unsafe extern "C" fn flush_noop(_: *mut c_void) {}

struct MacStream {
    session: Retained<AnyObject>,
    output: Retained<AnyObject>,
    _input: Retained<AnyObject>,
    _delegate: Retained<AnyObject>,
    _state: Box<DelegateState>,
    queue: *mut c_void,
}

impl MacStream {
    fn open(
        device: &MacDevice,
        generation: u64,
        tx: Sender<Message>,
        stopped: &AtomicBool,
    ) -> Result<Self, String> {
        ensure_camera_access(stopped)?;
        autoreleasepool(|_| {
            let mut error: *mut AnyObject = std::ptr::null_mut();
            let input: *mut AnyObject = unsafe {
                msg_send![
                    class!(AVCaptureDeviceInput),
                    deviceInputWithDevice: &*device.object,
                    error: &mut error
                ]
            };
            if input.is_null() {
                return Err(ns_error_message(error)
                    .unwrap_or_else(|| "Could not open the selected camera.".to_owned()));
            }
            let input = unsafe { Retained::retain(input) }
                .ok_or_else(|| "Could not open the selected camera.".to_owned())?;

            let session: *mut AnyObject = unsafe { msg_send![class!(AVCaptureSession), alloc] };
            let session: *mut AnyObject = unsafe { msg_send![session, init] };
            let session = unsafe { Retained::from_raw(session) }
                .ok_or_else(|| "Could not create a camera session.".to_owned())?;
            let output: *mut AnyObject =
                unsafe { msg_send![class!(AVCaptureVideoDataOutput), alloc] };
            let output: *mut AnyObject = unsafe { msg_send![output, init] };
            let output = unsafe { Retained::from_raw(output) }
                .ok_or_else(|| "Could not create a camera output.".to_owned())?;

            let _: () = unsafe { msg_send![&*session, beginConfiguration] };
            let can_add_input: bool = unsafe { msg_send![&*session, canAddInput: &*input] };
            if !can_add_input {
                let _: () = unsafe { msg_send![&*session, commitConfiguration] };
                return Err("The selected camera cannot be added to a capture session.".to_owned());
            }
            let _: () = unsafe { msg_send![&*session, addInput: &*input] };

            let number: *mut AnyObject = unsafe {
                msg_send![
                    class!(NSNumber),
                    numberWithUnsignedInt: K_CV_PIXEL_FORMAT_TYPE_32_BGRA
                ]
            };
            let key = unsafe { kCVPixelBufferPixelFormatTypeKey };
            if !number.is_null() && !key.is_null() {
                let key: &AnyObject = unsafe { &*key.cast::<AnyObject>() };
                let settings: *mut AnyObject = unsafe {
                    msg_send![
                        class!(NSDictionary),
                        dictionaryWithObject: number,
                        forKey: key
                    ]
                };
                if !settings.is_null() {
                    let _: () = unsafe { msg_send![&*output, setVideoSettings: settings] };
                }
            }
            let _: () = unsafe { msg_send![&*output, setAlwaysDiscardsLateVideoFrames: true] };
            let can_add_output: bool = unsafe { msg_send![&*session, canAddOutput: &*output] };
            if !can_add_output {
                let _: () = unsafe { msg_send![&*session, commitConfiguration] };
                return Err("The selected camera output is unavailable.".to_owned());
            }
            let preset = NSString::from_str("AVCaptureSessionPreset1280x720");
            let can_set_preset: bool =
                unsafe { msg_send![&*session, canSetSessionPreset: &*preset] };
            if can_set_preset {
                let _: () = unsafe { msg_send![&*session, setSessionPreset: &*preset] };
            }
            let _: () = unsafe { msg_send![&*session, addOutput: &*output] };
            let _: () = unsafe { msg_send![&*session, commitConfiguration] };

            let queue = unsafe {
                dispatch_queue_create(DELIVERY_QUEUE_LABEL.as_ptr(), std::ptr::null_mut())
            };
            if queue.is_null() {
                return Err("Could not create the camera delivery queue.".to_owned());
            }

            let class = match delegate_class() {
                Ok(class) => class,
                Err(error) => {
                    unsafe { dispatch_release(queue) };
                    return Err(error);
                }
            };
            let delegate: *mut AnyObject = unsafe { msg_send![class, alloc] };
            let delegate: *mut AnyObject = unsafe { msg_send![delegate, init] };
            let delegate = match unsafe { Retained::from_raw(delegate) } {
                Some(delegate) => delegate,
                None => {
                    unsafe { dispatch_release(queue) };
                    return Err("Could not create the camera delegate.".to_owned());
                }
            };
            let state = Box::new(DelegateState { tx, generation });
            let state_pointer = (&*state as *const DelegateState) as usize;
            let ivar = class
                .instance_variable(c"_state")
                .ok_or_else(|| "Camera delegate state is missing.".to_owned())?;
            let base = (Retained::as_ptr(&delegate) as *mut AnyObject).cast::<u8>();
            unsafe {
                *base.offset(ivar.offset()).cast::<usize>() = state_pointer;
            }
            let queue_object: &AnyObject = unsafe { &*queue.cast::<AnyObject>() };
            let _: () = unsafe {
                msg_send![
                    &*output,
                    setSampleBufferDelegate: &*delegate,
                    queue: queue_object
                ]
            };
            let _: () = unsafe { msg_send![&*session, startRunning] };

            Ok(Self {
                session,
                output,
                _input: input,
                _delegate: delegate,
                _state: state,
                queue,
            })
        })
    }
}

impl Drop for MacStream {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let _: () = unsafe { msg_send![&*self.session, stopRunning] };
            let nil: *mut AnyObject = std::ptr::null_mut();
            let nil_queue: *mut c_void = std::ptr::null_mut();
            let _: () = unsafe {
                msg_send![
                    &*self.output,
                    setSampleBufferDelegate: nil,
                    queue: nil_queue
                ]
            };
            unsafe {
                dispatch_sync_f(self.queue, std::ptr::null_mut(), flush_noop);
                dispatch_release(self.queue);
            }
        });
    }
}

fn preview_error(state: &Mutex<CameraSnapshot>, error: String) {
    let mut state = state.lock().unwrap();
    state.loading = false;
    state.frame = None;
    state.error = Some(error);
}

pub(super) fn start(
    state: &Arc<Mutex<CameraSnapshot>>,
    stopped: &Arc<AtomicBool>,
) -> Option<Sender<Message>> {
    let (tx, rx) = mpsc::channel();
    let worker_tx = tx.clone();
    let worker_state = Arc::clone(state);
    let worker_stopped = Arc::clone(stopped);
    match std::thread::Builder::new()
        .name("ansa-camera".into())
        .spawn(move || {
            if let Err(error) = run(&worker_state, &worker_tx, &rx, &worker_stopped) {
                preview_error(&worker_state, error);
            }
        }) {
        Ok(_) => Some(tx),
        Err(error) => {
            preview_error(state, format!("Could not start camera preview: {error}"));
            None
        }
    }
}

fn run(
    state: &Mutex<CameraSnapshot>,
    tx: &Sender<Message>,
    rx: &Receiver<Message>,
    stopped: &AtomicBool,
) -> Result<(), String> {
    let mut devices = enumerate_devices()?;
    {
        let mut snapshot = state.lock().unwrap();
        snapshot.devices = devices.iter().map(|device| device.info.clone()).collect();
        snapshot.selected = None;
        snapshot.frame = None;
        snapshot.error = None;
        snapshot.loading = false;
    }
    if devices.is_empty() {
        preview_error(
            state,
            "No cameras found. Connect a camera and reopen Open Camera.".into(),
        );
    }
    let mut current = devices.first().cloned();
    let mut generation = 0u64;

    loop {
        if stopped.load(Ordering::Relaxed) {
            break;
        }
        let Some(device) = current.take() else {
            match rx.recv() {
                Ok(Message::Stop) | Err(_) => break,
                Ok(Message::Select(id)) => {
                    if !devices.iter().any(|candidate| candidate.info.id == id)
                        && let Ok(refreshed) = enumerate_devices()
                    {
                        devices = refreshed;
                        state.lock().unwrap().devices =
                            devices.iter().map(|device| device.info.clone()).collect();
                    }
                    current = devices
                        .iter()
                        .find(|candidate| candidate.info.id == id)
                        .cloned();
                }
                Ok(Message::Capture(frame, mirrored, path)) => {
                    let photo = save_photo(&frame, mirrored, &path).map(|()| path);
                    state.lock().unwrap().photo = Some(photo);
                }
                Ok(Message::Frame(_, _)) => {}
            }
            continue;
        };

        generation = generation.wrapping_add(1);
        let current_generation = generation;
        {
            let mut snapshot = state.lock().unwrap();
            snapshot.selected = Some(device.info.id.clone());
            snapshot.frame = None;
            snapshot.photo = None;
            snapshot.error = None;
            snapshot.loading = true;
        }
        let stream = match MacStream::open(&device, current_generation, tx.clone(), stopped) {
            Ok(stream) => stream,
            Err(error) => {
                preview_error(state, error);
                continue;
            }
        };
        let mut deadline = Instant::now() + FRAME_TIMEOUT;
        let mut next_device = None;
        let mut exit = false;
        loop {
            if stopped.load(Ordering::Relaxed) {
                exit = true;
                break;
            }
            let message = match rx.recv_timeout(Duration::from_millis(POLL_TIMEOUT_MS)) {
                Ok(message) => Some(message),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    exit = true;
                    break;
                }
            };
            let mut stop = false;
            let mut stream_failed = false;
            if let Some(message) = message {
                match message {
                    Message::Stop => stop = true,
                    Message::Select(id) => {
                        if id != device.info.id
                            && let Some(found) = devices
                                .iter()
                                .find(|candidate| candidate.info.id == id)
                                .cloned()
                        {
                            next_device = Some(found);
                        }
                    }
                    Message::Capture(frame, mirrored, path) => {
                        let photo = save_photo(&frame, mirrored, &path).map(|()| path);
                        state.lock().unwrap().photo = Some(photo);
                    }
                    Message::Frame(frame_generation, result) => {
                        if frame_generation == current_generation {
                            match result {
                                Ok(frame) => {
                                    deadline = Instant::now() + FRAME_TIMEOUT;
                                    let mut snapshot = state.lock().unwrap();
                                    snapshot.frame = Some(Arc::new(frame));
                                    snapshot.loading = false;
                                }
                                Err(error) => {
                                    preview_error(state, error);
                                    stream_failed = true;
                                }
                            }
                        }
                    }
                }
            }
            if stop {
                exit = true;
                break;
            }
            if next_device.is_some() || stream_failed {
                break;
            }
            if Instant::now() >= deadline {
                preview_error(
                    state,
                    "The camera stopped sending video. Select it again to retry.".into(),
                );
                break;
            }
        }
        drop(stream);
        if exit {
            break;
        }
        current = next_device;
    }
    Ok(())
}
