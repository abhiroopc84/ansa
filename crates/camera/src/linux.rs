//! Video4Linux2 camera backend for Linux.
//!
//! Device discovery, format negotiation and mapped streaming are implemented
//! directly against the stable V4L2 userspace ABI so the crate does not need
//! bindgen or libclang at build time. A single worker thread owns the device,
//! negotiates a supported pixel format and feeds the same snapshot contract
//! as the Windows Media Foundation backend.

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::photo::save_photo;
use crate::{CameraDevice, CameraFrame, CameraSnapshot};

const FRAME_TIMEOUT: Duration = Duration::from_secs(8);
const POLL_TIMEOUT_MS: i32 = 16;

pub(super) enum Message {
    Select(String),
    Capture(Arc<CameraFrame>, bool, PathBuf),
    Stop,
}

const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
const V4L2_CAP_STREAMING: u32 = 0x0400_0000;
const V4L2_CAP_DEVICE_CAPS: u32 = 0x8000_0000;
const V4L2_BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const V4L2_MEMORY_MMAP: u32 = 1;
const V4L2_FIELD_ANY: u32 = 0;
const V4L2_BUF_FLAG_ERROR: u32 = 0x0000_0040;

const IOC_WRITE: u32 = 1;
const IOC_READ: u32 = 2;

const fn ioc(direction: u32, kind: u8, number: u8, size: usize) -> u64 {
    ((direction << 30) | ((size as u32) << 16) | ((kind as u32) << 8) | number as u32) as u64
}

#[repr(C)]
#[derive(Clone, Copy)]
struct V4l2Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct V4l2Fmtdesc {
    index: u32,
    type_: u32,
    flags: u32,
    description: [u8; 32],
    pixelformat: u32,
    mbus_code: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct V4l2PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    rest: [u32; 5],
}

#[repr(C)]
union V4l2FormatPayload {
    pix: V4l2PixFormat,
    raw: [u8; 200],
    align: [u64; 25],
}

#[repr(C)]
struct V4l2Format {
    type_: u32,
    fmt: V4l2FormatPayload,
}

#[repr(C)]
struct V4l2RequestBuffers {
    count: u32,
    type_: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct V4l2Timecode {
    type_: u32,
    flags: u32,
    frames: u8,
    seconds: u8,
    minutes: u8,
    hours: u8,
    userbits: [u8; 4],
}

#[repr(C)]
union V4l2BufferM {
    offset: u32,
    userptr: usize,
    ptr: *mut std::ffi::c_void,
    fd: i32,
}

#[repr(C)]
union V4l2BufferRequest {
    request_fd: i32,
    reserved: u32,
}

#[repr(C)]
struct V4l2Buffer {
    index: u32,
    type_: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    timestamp: libc::timeval,
    timecode: V4l2Timecode,
    sequence: u32,
    memory: u32,
    m: V4l2BufferM,
    length: u32,
    reserved2: u32,
    request: V4l2BufferRequest,
}

// V4L2 ioctl request numbers are derived from the structure sizes above.
// Compile-time checks keep the hand-written ABI definitions aligned.
const _: () = {
    assert!(std::mem::size_of::<V4l2Capability>() == 104);
    assert!(std::mem::size_of::<V4l2Fmtdesc>() == 64);
    assert!(std::mem::size_of::<V4l2PixFormat>() == 48);
    assert!(std::mem::size_of::<V4l2Format>() == 208);
    assert!(std::mem::size_of::<V4l2RequestBuffers>() == 20);
    assert!(std::mem::size_of::<V4l2Buffer>() == 88);
};

const VIDIOC_QUERYCAP: u64 = ioc(IOC_READ, b'V', 0, std::mem::size_of::<V4l2Capability>());
const VIDIOC_ENUM_FMT: u64 = ioc(
    IOC_READ | IOC_WRITE,
    b'V',
    2,
    std::mem::size_of::<V4l2Fmtdesc>(),
);
const VIDIOC_S_FMT: u64 = ioc(
    IOC_READ | IOC_WRITE,
    b'V',
    5,
    std::mem::size_of::<V4l2Format>(),
);
const VIDIOC_REQBUFS: u64 = ioc(
    IOC_READ | IOC_WRITE,
    b'V',
    8,
    std::mem::size_of::<V4l2RequestBuffers>(),
);
const VIDIOC_QUERYBUF: u64 = ioc(
    IOC_READ | IOC_WRITE,
    b'V',
    9,
    std::mem::size_of::<V4l2Buffer>(),
);
const VIDIOC_QBUF: u64 = ioc(
    IOC_READ | IOC_WRITE,
    b'V',
    15,
    std::mem::size_of::<V4l2Buffer>(),
);
const VIDIOC_DQBUF: u64 = ioc(
    IOC_READ | IOC_WRITE,
    b'V',
    17,
    std::mem::size_of::<V4l2Buffer>(),
);
const VIDIOC_STREAMON: u64 = ioc(IOC_WRITE, b'V', 18, std::mem::size_of::<i32>());
const VIDIOC_STREAMOFF: u64 = ioc(IOC_WRITE, b'V', 19, std::mem::size_of::<i32>());

const fn fourcc(bytes: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*bytes)
}

const FMT_YUYV: u32 = fourcc(b"YUYV");
const FMT_UYVY: u32 = fourcc(b"UYVY");
const FMT_RGB3: u32 = fourcc(b"RGB3");
const FMT_BGR3: u32 = fourcc(b"BGR3");
const FMT_NV12: u32 = fourcc(b"NV12");
const FMT_YU12: u32 = fourcc(b"YU12");
const FMT_I420: u32 = fourcc(b"I420");
const FMT_GREY: u32 = fourcc(b"GREY");
const FMT_Y800: u32 = fourcc(b"Y800");
const FMT_MJPG: u32 = fourcc(b"MJPG");

const PREFERRED_FORMATS: [u32; 8] = [
    FMT_YUYV, FMT_UYVY, FMT_RGB3, FMT_BGR3, FMT_NV12, FMT_YU12, FMT_GREY, FMT_MJPG,
];

fn supported_format(fourcc: u32) -> bool {
    matches!(
        fourcc,
        FMT_YUYV
            | FMT_UYVY
            | FMT_RGB3
            | FMT_BGR3
            | FMT_NV12
            | FMT_YU12
            | FMT_I420
            | FMT_GREY
            | FMT_Y800
            | FMT_MJPG
    )
}

fn xioctl<T>(fd: i32, request: u64, data: &mut T) -> io::Result<()> {
    // `libc::ioctl`'s request argument type differs across Linux targets, so
    // use the raw syscall wrapper like the libv4l bindings do.
    let result = unsafe {
        libc::syscall(
            libc::SYS_ioctl,
            fd as libc::c_long,
            request as libc::c_ulong,
            data as *mut T as usize as libc::c_ulong,
        )
    };
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

struct OwnedDevice {
    fd: OwnedFd,
}

impl OwnedDevice {
    fn open(path: &str) -> io::Result<Self> {
        let c_path = CString::new(Path::new(path).as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid device path"))?;
        let fd = unsafe {
            libc::open(
                c_path.as_ptr(),
                libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
        })
    }

    fn raw(&self) -> i32 {
        self.fd.as_raw_fd()
    }
}

fn query_capabilities(fd: i32) -> io::Result<V4l2Capability> {
    let mut caps: V4l2Capability = unsafe { std::mem::zeroed() };
    xioctl(fd, VIDIOC_QUERYCAP, &mut caps)?;
    Ok(caps)
}

fn c_string(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_owned()
}

fn device_name(caps: &V4l2Capability, path: &Path) -> String {
    let card = c_string(&caps.card);
    if !card.is_empty() {
        return card;
    }
    if let Some(file) = path.file_name().and_then(|name| name.to_str())
        && let Ok(name) = fs::read_to_string(format!("/sys/class/video4linux/{file}/name"))
    {
        let name = name.trim();
        if !name.is_empty() {
            return name.to_owned();
        }
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Camera")
        .to_owned()
}

fn video_nodes() -> Vec<PathBuf> {
    let mut nodes: Vec<(usize, PathBuf)> = Vec::new();
    let Ok(entries) = fs::read_dir("/dev") else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(suffix) = name.strip_prefix("video") else {
            continue;
        };
        let Ok(index) = suffix.parse::<usize>() else {
            continue;
        };
        nodes.push((index, entry.path()));
    }
    nodes.sort_by_key(|(index, _)| *index);
    nodes.into_iter().map(|(_, path)| path).collect()
}

fn enumerate_devices() -> Result<Vec<CameraDevice>, String> {
    let mut devices = Vec::new();
    let mut permission_error = None;
    let mut node_error = None;
    for path in video_nodes() {
        let path_text = path.to_string_lossy().into_owned();
        let device = match OwnedDevice::open(&path_text) {
            Ok(device) => device,
            Err(error) if matches!(error.raw_os_error(), Some(libc::EACCES | libc::EPERM)) => {
                permission_error = Some(format!(
                    "Camera access was denied. Check permissions for {path_text}."
                ));
                continue;
            }
            Err(error) if error.raw_os_error() == Some(libc::ENOENT) => continue,
            Err(_) => continue,
        };
        let caps = match query_capabilities(device.raw()) {
            Ok(caps) => caps,
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(libc::ENOTTY | libc::EINVAL | libc::ENODEV)
                ) =>
            {
                continue;
            }
            Err(error) if matches!(error.raw_os_error(), Some(libc::EACCES | libc::EPERM)) => {
                permission_error = Some(format!(
                    "Camera access was denied. Check permissions for {path_text}."
                ));
                continue;
            }
            Err(error) => {
                node_error = Some(format!("Camera unavailable: {error}"));
                continue;
            }
        };
        let bits = if caps.capabilities & V4L2_CAP_DEVICE_CAPS != 0 {
            caps.device_caps
        } else {
            caps.capabilities
        };
        if bits & V4L2_CAP_VIDEO_CAPTURE == 0 || bits & V4L2_CAP_STREAMING == 0 {
            // Metadata-only nodes share the /dev/video namespace with capture
            // devices and must not appear in the camera picker.
            continue;
        }
        devices.push(CameraDevice {
            id: path_text,
            name: device_name(&caps, &path),
        });
    }
    if devices.is_empty() {
        if let Some(error) = permission_error {
            return Err(error);
        }
        if let Some(error) = node_error {
            return Err(error);
        }
    }
    Ok(devices)
}

fn enumerated_formats(fd: i32) -> Vec<u32> {
    let mut formats = Vec::new();
    for index in 0..64u32 {
        let mut desc: V4l2Fmtdesc = unsafe { std::mem::zeroed() };
        desc.index = index;
        desc.type_ = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        match xioctl(fd, VIDIOC_ENUM_FMT, &mut desc) {
            Ok(()) => formats.push(desc.pixelformat),
            Err(error) if error.raw_os_error() == Some(libc::EINVAL) => break,
            Err(_) => break,
        }
    }
    formats
}

struct NegotiatedFormat {
    fourcc: u32,
    width: u32,
    height: u32,
    stride: u32,
}

fn negotiate_format(fd: i32) -> Result<NegotiatedFormat, String> {
    let available = enumerated_formats(fd);
    let mut candidates = Vec::new();
    for format in PREFERRED_FORMATS {
        if available.is_empty() || available.contains(&format) {
            candidates.push(format);
        }
    }
    if candidates.is_empty() {
        candidates.extend(PREFERRED_FORMATS);
    }
    let mut last_error = None;
    for fourcc in candidates {
        let mut format: V4l2Format = unsafe { std::mem::zeroed() };
        format.type_ = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        format.fmt.pix.width = 1280;
        format.fmt.pix.height = 720;
        format.fmt.pix.pixelformat = fourcc;
        format.fmt.pix.field = V4L2_FIELD_ANY;
        format.fmt.pix.colorspace = 0;
        if let Err(error) = xioctl(fd, VIDIOC_S_FMT, &mut format) {
            last_error = Some(error);
            continue;
        }
        let pix = unsafe { format.fmt.pix };
        if pix.width == 0 || pix.height == 0 || !supported_format(pix.pixelformat) {
            continue;
        }
        let stride = match pix.bytesperline {
            0 => match pix.pixelformat {
                FMT_YUYV | FMT_UYVY => pix.width * 2,
                FMT_RGB3 | FMT_BGR3 => pix.width * 3,
                FMT_MJPG => pix.sizeimage,
                _ => pix.width,
            },
            value => value,
        };
        return Ok(NegotiatedFormat {
            fourcc: pix.pixelformat,
            width: pix.width,
            height: pix.height,
            stride,
        });
    }
    match last_error {
        Some(error) => Err(format!("Camera format negotiation failed: {error}")),
        None => Err("Camera has no compatible video format.".to_owned()),
    }
}

struct MappedBuffer {
    ptr: *mut u8,
    len: usize,
}

impl Drop for MappedBuffer {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            unsafe {
                libc::munmap(self.ptr.cast(), self.len);
            }
        }
    }
}

struct LinuxStream {
    device: OwnedDevice,
    format: NegotiatedFormat,
    buffers: Vec<MappedBuffer>,
    started: bool,
}

impl LinuxStream {
    fn open(path: &str) -> Result<Self, String> {
        let device = OwnedDevice::open(path).map_err(|error| open_error(&error, path))?;
        let fd = device.raw();
        let format = negotiate_format(fd)?;
        let mut request: V4l2RequestBuffers = unsafe { std::mem::zeroed() };
        request.count = 4;
        request.type_ = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        request.memory = V4L2_MEMORY_MMAP;
        xioctl(fd, VIDIOC_REQBUFS, &mut request)
            .map_err(|error| format!("Could not allocate camera buffers: {error}"))?;
        if request.count == 0 {
            return Err("Camera returned no capture buffers.".to_owned());
        }
        let mut stream = Self {
            device,
            format,
            buffers: Vec::with_capacity(request.count as usize),
            started: false,
        };
        for index in 0..request.count {
            let mut buffer: V4l2Buffer = unsafe { std::mem::zeroed() };
            buffer.type_ = V4L2_BUF_TYPE_VIDEO_CAPTURE;
            buffer.memory = V4L2_MEMORY_MMAP;
            buffer.index = index;
            xioctl(fd, VIDIOC_QUERYBUF, &mut buffer)
                .map_err(|error| format!("Could not query camera buffer: {error}"))?;
            let length = buffer.length as usize;
            if length == 0 {
                return Err("Camera returned an empty capture buffer.".to_owned());
            }
            let offset = unsafe { buffer.m.offset };
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    length,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fd,
                    offset as libc::off_t,
                )
            };
            if ptr == libc::MAP_FAILED || ptr.is_null() {
                return Err(format!(
                    "Could not map camera buffer: {}",
                    io::Error::last_os_error()
                ));
            }
            stream.buffers.push(MappedBuffer {
                ptr: ptr.cast(),
                len: length,
            });
        }
        for index in 0..stream.buffers.len() {
            stream
                .queue(index)
                .map_err(|error| format!("Could not queue camera buffer: {error}"))?;
        }
        let mut kind = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        xioctl(fd, VIDIOC_STREAMON, &mut kind)
            .map_err(|error| format!("Could not start camera preview: {error}"))?;
        stream.started = true;
        Ok(stream)
    }

    fn queue(&mut self, index: usize) -> io::Result<()> {
        let mut buffer: V4l2Buffer = unsafe { std::mem::zeroed() };
        buffer.type_ = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        buffer.memory = V4L2_MEMORY_MMAP;
        buffer.index = index as u32;
        xioctl(self.device.raw(), VIDIOC_QBUF, &mut buffer)
    }

    fn next_frame(&mut self, timeout_ms: i32) -> Result<Option<CameraFrame>, String> {
        let fd = self.device.raw();
        let mut descriptor = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            let ready = unsafe { libc::poll(&mut descriptor, 1, timeout_ms) };
            if ready < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(format!("Camera preview failed: {error}"));
            }
            if ready == 0 {
                return Ok(None);
            }
            if descriptor.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                return Err("The camera disconnected or stopped sending video.".to_owned());
            }
            if descriptor.revents & libc::POLLIN != 0 {
                break;
            }
            return Ok(None);
        }
        loop {
            let mut buffer: V4l2Buffer = unsafe { std::mem::zeroed() };
            buffer.type_ = V4L2_BUF_TYPE_VIDEO_CAPTURE;
            buffer.memory = V4L2_MEMORY_MMAP;
            match xioctl(fd, VIDIOC_DQBUF, &mut buffer) {
                Ok(()) => {
                    let index = buffer.index as usize;
                    if index >= self.buffers.len() {
                        return Err("Camera returned an invalid frame buffer.".to_owned());
                    }
                    let failed = buffer.flags & V4L2_BUF_FLAG_ERROR != 0;
                    let frame = if failed {
                        Ok(None)
                    } else {
                        let mapped = &self.buffers[index];
                        let used = if buffer.bytesused == 0 {
                            mapped.len
                        } else {
                            (buffer.bytesused as usize).min(mapped.len)
                        };
                        let data = unsafe { std::slice::from_raw_parts(mapped.ptr, used) };
                        convert_frame(
                            self.format.fourcc,
                            self.format.width,
                            self.format.height,
                            self.format.stride,
                            data,
                        )
                        .map(Some)
                    };
                    self.queue(index)
                        .map_err(|error| format!("Could not requeue camera buffer: {error}"))?;
                    return frame;
                }
                Err(error) if error.raw_os_error() == Some(libc::EAGAIN) => return Ok(None),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error)
                    if matches!(
                        error.raw_os_error(),
                        Some(libc::EIO | libc::ENODEV | libc::ENXIO)
                    ) =>
                {
                    return Err("The camera disconnected or stopped sending video.".to_owned());
                }
                Err(error) => return Err(format!("Camera preview failed: {error}")),
            }
        }
    }
}

impl Drop for LinuxStream {
    fn drop(&mut self) {
        let fd = self.device.raw();
        if self.started {
            let mut kind = V4L2_BUF_TYPE_VIDEO_CAPTURE;
            let _ = xioctl(fd, VIDIOC_STREAMOFF, &mut kind);
            self.started = false;
        }
        // Drop mapped buffers before asking the driver to release them.
        self.buffers.clear();
        let mut request: V4l2RequestBuffers = unsafe { std::mem::zeroed() };
        request.type_ = V4L2_BUF_TYPE_VIDEO_CAPTURE;
        request.memory = V4L2_MEMORY_MMAP;
        let _ = xioctl(fd, VIDIOC_REQBUFS, &mut request);
    }
}

fn convert_frame(
    fourcc: u32,
    width: u32,
    height: u32,
    stride: u32,
    data: &[u8],
) -> Result<CameraFrame, String> {
    let width = width as usize;
    let height = height as usize;
    let stride = stride as usize;
    match fourcc {
        FMT_YUYV => crate::frame::yuyv_to_rgba(data, width, height, stride),
        FMT_UYVY => crate::frame::uyvy_to_rgba(data, width, height, stride),
        FMT_RGB3 => crate::frame::rgb24_to_rgba(data, width, height, stride, false),
        FMT_BGR3 => crate::frame::rgb24_to_rgba(data, width, height, stride, true),
        FMT_NV12 => crate::frame::nv12_to_rgba(data, width, height, stride),
        FMT_YU12 | FMT_I420 => crate::frame::i420_to_rgba(data, width, height, stride),
        FMT_GREY | FMT_Y800 => crate::frame::gray_to_rgba(data, width, height, stride),
        FMT_MJPG => crate::frame::mjpeg_to_rgba(data),
        _ => Err("Camera returned an unsupported frame format.".to_owned()),
    }
}

fn open_error(error: &io::Error, path: &str) -> String {
    match error.raw_os_error() {
        Some(libc::EACCES | libc::EPERM) => {
            format!("Camera access was denied. Check permissions for {path}.")
        }
        Some(libc::EBUSY) => "Camera is in use by another application.".to_owned(),
        Some(libc::ENOENT | libc::ENODEV) => {
            "The camera is no longer available. Select it again to retry.".to_owned()
        }
        _ => format!("Camera unavailable: {error}"),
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
    let worker_state = Arc::clone(state);
    let worker_stopped = Arc::clone(stopped);
    match std::thread::Builder::new()
        .name("ansa-camera".into())
        .spawn(move || {
            if let Err(error) = run(&worker_state, &rx, &worker_stopped) {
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
    rx: &Receiver<Message>,
    stopped: &AtomicBool,
) -> Result<(), String> {
    let mut devices = enumerate_devices()?;
    {
        let mut snapshot = state.lock().unwrap();
        snapshot.devices = devices.clone();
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

    loop {
        if stopped.load(Ordering::Relaxed) {
            break;
        }
        let Some(device) = current.take() else {
            match rx.recv() {
                Ok(Message::Stop) | Err(_) => break,
                Ok(Message::Select(id)) => {
                    if !devices.iter().any(|candidate| candidate.id == id)
                        && let Ok(refreshed) = enumerate_devices()
                    {
                        devices = refreshed;
                        state.lock().unwrap().devices = devices.clone();
                    }
                    current = devices.iter().find(|candidate| candidate.id == id).cloned();
                }
                Ok(Message::Capture(frame, mirrored, path)) => {
                    let photo = save_photo(&frame, mirrored, &path).map(|()| path);
                    state.lock().unwrap().photo = Some(photo);
                }
            }
            continue;
        };

        {
            let mut snapshot = state.lock().unwrap();
            snapshot.selected = Some(device.id.clone());
            snapshot.frame = None;
            snapshot.photo = None;
            snapshot.error = None;
            snapshot.loading = true;
        }
        let mut stream = match LinuxStream::open(&device.id) {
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
            let mut stop = false;
            while let Ok(message) = rx.try_recv() {
                match message {
                    Message::Stop => {
                        stop = true;
                        break;
                    }
                    Message::Select(id) => {
                        if id != device.id
                            && let Some(found) =
                                devices.iter().find(|candidate| candidate.id == id).cloned()
                        {
                            next_device = Some(found);
                        }
                    }
                    Message::Capture(frame, mirrored, path) => {
                        let photo = save_photo(&frame, mirrored, &path).map(|()| path);
                        state.lock().unwrap().photo = Some(photo);
                    }
                }
            }
            if stop {
                exit = true;
                break;
            }
            if next_device.is_some() {
                break;
            }
            match stream.next_frame(POLL_TIMEOUT_MS) {
                Ok(Some(frame)) => {
                    deadline = Instant::now() + FRAME_TIMEOUT;
                    let mut snapshot = state.lock().unwrap();
                    snapshot.frame = Some(Arc::new(frame));
                    snapshot.loading = false;
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        preview_error(
                            state,
                            "The camera stopped sending video. Select it again to retry.".into(),
                        );
                        break;
                    }
                }
                Err(error) => {
                    preview_error(state, error);
                    break;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_numbers_and_struct_sizes_match_linux_uapi() {
        assert_eq!(std::mem::size_of::<V4l2Format>(), 208);
        assert_eq!(VIDIOC_QUERYCAP, 0x8068_5600);
        assert_eq!(VIDIOC_ENUM_FMT, 0xc040_5602);
        assert_eq!(VIDIOC_S_FMT, 0xc0d0_5605);
        assert_eq!(VIDIOC_REQBUFS, 0xc014_5608);
        assert_eq!(VIDIOC_QUERYBUF, 0xc058_5609);
        assert_eq!(VIDIOC_QBUF, 0xc058_560f);
        assert_eq!(VIDIOC_DQBUF, 0xc058_5611);
        assert_eq!(VIDIOC_STREAMON, 0x4004_5612);
        assert_eq!(VIDIOC_STREAMOFF, 0x4004_5613);
    }

    #[test]
    fn fourcc_values_are_little_endian() {
        assert_eq!(FMT_YUYV, u32::from_le_bytes(*b"YUYV"));
        assert_eq!(FMT_MJPG, 0x4750_4a4d);
    }

    #[test]
    fn unsupported_format_is_rejected() {
        assert!(convert_frame(fourcc(b"ABCD"), 2, 2, 2, &[0; 16]).is_err());
        assert!(supported_format(FMT_YUYV));
        assert!(!supported_format(fourcc(b"ABCD")));
    }
}
