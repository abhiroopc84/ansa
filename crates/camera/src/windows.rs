use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::{Error, GUID, HRESULT, Ref, Result, implement};

use crate::{CameraDevice, CameraFrame, CameraSnapshot};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const FRAME_TIMEOUT: Duration = Duration::from_secs(8);

pub(super) enum Message {
    Select(String),
    Capture(Arc<CameraFrame>, bool, PathBuf),
    Stop,
    Sample(u64, Result<Sample>),
}

pub(super) enum Sample {
    Frame(CameraFrame),
    FormatChanged,
    Pending,
}

pub(super) fn start(
    state: &Arc<Mutex<CameraSnapshot>>,
    stopped: &Arc<AtomicBool>,
) -> Option<Sender<Message>> {
    let (tx, rx) = mpsc::channel();
    let worker_tx = tx.clone();
    let worker_state = Arc::clone(state);
    let stopped = Arc::clone(stopped);
    match std::thread::Builder::new()
        .name("ansa-camera".into())
        .spawn(move || {
            if let Err(error) = run(&worker_state, &worker_tx, &rx, &stopped) {
                preview_error(&worker_state, camera_error(&error));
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
) -> Result<()> {
    let _runtime = Runtime::start()?;
    let devices = cameras()?;
    state.lock().unwrap().devices = devices.iter().map(|(device, _)| device.clone()).collect();
    let mut next = devices.first();
    let mut stream = None;
    let mut generation = 0;
    let mut deadline = Instant::now() + FRAME_TIMEOUT;
    if next.is_none() {
        preview_error(
            state,
            "No cameras found. Connect a camera and reopen Open Camera.".into(),
        );
    }

    loop {
        if stopped.load(Ordering::Relaxed) {
            next = None;
            // Release the device before finishing any already-requested PNG.
            drop(stream.take());
        }
        if let Some((device, activation)) = next.take() {
            drop(stream.take());
            generation += 1;
            {
                let mut state = state.lock().unwrap();
                state.selected = Some(device.id.clone());
                state.frame = None;
                state.photo = None;
                state.error = None;
                state.loading = true;
            }
            match Stream::open(activation, generation, tx.clone()) {
                Ok(opened) => {
                    stream = Some(opened);
                    deadline = Instant::now() + FRAME_TIMEOUT;
                }
                Err(error) => preview_error(state, camera_error(&error)),
            }
        }
        let message = if stream.is_some() {
            let remaining = deadline.checked_duration_since(Instant::now());
            match remaining.map_or(Err(mpsc::RecvTimeoutError::Timeout), |time| {
                rx.recv_timeout(time)
            }) {
                Ok(message) => message,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    drop(stream.take());
                    preview_error(
                        state,
                        "The camera stopped sending video. Select it again to retry.".into(),
                    );
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else if let Ok(message) = rx.recv() {
            message
        } else {
            break;
        };
        match message {
            Message::Stop => break,
            Message::Select(id) => {
                if stream.is_none() || state.lock().unwrap().selected.as_deref() != Some(&id) {
                    next = devices.iter().find(|(device, _)| device.id == id);
                }
            }
            Message::Capture(frame, mirrored, path) => {
                let photo = save_photo(&frame, mirrored, &path).map(|()| path);
                state.lock().unwrap().photo = Some(photo);
            }
            Message::Sample(id, result) => {
                let Some(current) = stream.as_ref().filter(|_| id == generation) else {
                    continue;
                };
                let result = result
                    .and_then(|sample| match sample {
                        Sample::Frame(frame) => {
                            let mut state = state.lock().unwrap();
                            state.frame = Some(Arc::new(frame));
                            state.loading = false;
                            deadline = Instant::now() + FRAME_TIMEOUT;
                            Ok(())
                        }
                        Sample::FormatChanged => current.update_format(),
                        Sample::Pending => Ok(()),
                    })
                    .and_then(|()| current.read());
                if let Err(error) = result {
                    drop(stream.take());
                    preview_error(state, camera_error(&error));
                }
            }
        }
    }
    Ok(())
}

fn preview_error(state: &Mutex<CameraSnapshot>, error: String) {
    let mut state = state.lock().unwrap();
    state.loading = false;
    state.frame = None;
    state.error = Some(error);
}

fn camera_error(error: &Error) -> String {
    match error.code() {
        E_ACCESSDENIED => {
            "Camera access was denied. Allow desktop apps to access your camera in Windows Settings."
                .into()
        }
        _ => format!("Camera unavailable: {error}"),
    }
}

struct Runtime;

impl Runtime {
    fn start() -> Result<Self> {
        // The dedicated worker owns both the COM apartment and MF startup.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                CoUninitialize();
                return Err(error);
            }
        }
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

fn attributes(capacity: u32) -> Result<IMFAttributes> {
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, capacity)? };
    attributes.ok_or_else(|| Error::new(E_FAIL, "Media Foundation did not return attributes."))
}

fn cameras() -> Result<Vec<(CameraDevice, IMFActivate)>> {
    let attrs = attributes(1)?;
    let mut list = ptr::null_mut();
    let mut count = 0;
    let mut devices = Vec::new();
    // MFEnumDeviceSources returns an array of owned COM references in COM task
    // memory. Move each reference out before freeing the array.
    unsafe {
        attrs.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        MFEnumDeviceSources(&attrs, &mut list, &mut count)?;
        for index in 0..count as usize {
            if let Some(activation) = list.add(index).read()
                && let Ok(id) = device_string(
                    &activation,
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                )
            {
                let name = device_string(&activation, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                    .unwrap_or_else(|_| "Camera".into());
                devices.push((CameraDevice { id, name }, activation));
            }
        }
        CoTaskMemFree(Some(list.cast()));
    }
    Ok(devices)
}

fn device_string(activation: &IMFActivate, key: &GUID) -> Result<String> {
    unsafe {
        let length = activation.GetStringLength(key)? as usize;
        let mut text = vec![0; length + 1];
        activation.GetString(key, &mut text, None)?;
        Ok(String::from_utf16_lossy(&text[..length]))
    }
}

struct Source(IMFActivate);

impl Drop for Source {
    fn drop(&mut self) {
        // ShutdownObject also resets the activation for a later switch back.
        unsafe {
            let _ = self.0.ShutdownObject();
        }
    }
}

struct Stream {
    reader: IMFSourceReader,
    _source: Source,
    format: Arc<Mutex<Option<Format>>>,
}

impl Stream {
    fn open(activation: &IMFActivate, generation: u64, tx: Sender<Message>) -> Result<Self> {
        let source = Source(activation.clone());
        let format = Arc::new(Mutex::new(None));
        let callback: IMFSourceReaderCallback = Callback {
            generation,
            tx,
            format: Arc::clone(&format),
        }
        .into();
        let attrs = attributes(4)?;
        unsafe {
            attrs.SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &callback)?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            attrs.SetUINT32(&MF_SOURCE_READER_DISABLE_DXVA, 1)?;
            attrs.SetUINT32(&MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN, 1)?;
            let media_source: IMFMediaSource = source.0.ActivateObject()?;
            let reader = MFCreateSourceReaderFromMediaSource(&media_source, &attrs)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
            configure(&reader)?;
            let stream = Self {
                reader,
                _source: source,
                format,
            };
            stream.update_format()?;
            stream.read()?;
            Ok(stream)
        }
    }

    fn read(&self) -> Result<()> {
        // All out parameters must be null when a reader uses a callback.
        unsafe { self.reader.ReadSample(VIDEO, 0, None, None, None, None) }
    }

    fn update_format(&self) -> Result<()> {
        let media_type = unsafe { self.reader.GetCurrentMediaType(VIDEO)? };
        *self.format.lock().unwrap() = Some(Format::from_media_type(&media_type)?);
        Ok(())
    }
}

fn configure(reader: &IMFSourceReader) -> Result<()> {
    // Prefer a moderate 30 fps preview. Keep larger native modes as a
    // fallback for devices with no smaller compatible modes.
    let mut modes = Vec::new();
    unsafe {
        for index in 0.. {
            let mode = match reader.GetNativeMediaType(VIDEO, index) {
                Ok(mode) => mode,
                Err(error) if error.code() == MF_E_NO_MORE_TYPES => break,
                Err(error) => return Err(error),
            };
            let Ok(size) = mode.GetUINT64(&MF_MT_FRAME_SIZE) else {
                continue;
            };
            let (width, height) = unpack(size);
            let (numerator, denominator) = unpack(mode.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0));
            let fps = numerator.checked_div(denominator).unwrap_or(0);
            let area = u64::from(width) * u64::from(height);
            modes.push((
                (
                    width > 1280 || height > 720,
                    fps < 24,
                    area.abs_diff(1280 * 720),
                    fps.abs_diff(30),
                ),
                mode,
            ));
        }
        modes.sort_by_key(|(rank, _)| *rank);
        let rgb = MFCreateMediaType()?;
        rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        let mut result = Err(Error::new(E_FAIL, "No compatible camera video format."));
        for (_, mode) in modes {
            result = reader
                .SetCurrentMediaType(VIDEO, None, &mode)
                .and_then(|()| reader.SetCurrentMediaType(VIDEO, None, &rgb));
            if result.is_ok() {
                break;
            }
        }
        result
    }
}

fn unpack(value: u64) -> (u32, u32) {
    ((value >> 32) as u32, value as u32)
}

#[derive(Clone, Copy)]
struct Format {
    width: u32,
    height: u32,
    stride: i32,
}

impl Format {
    fn from_media_type(media_type: &IMFMediaType) -> Result<Self> {
        unsafe {
            let (width, height) = unpack(media_type.GetUINT64(&MF_MT_FRAME_SIZE)?);
            if width == 0
                || height == 0
                || width > 4096
                || height > 4096
                || media_type.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_RGB32
            {
                return Err(Error::new(E_FAIL, "Unsupported camera frame format."));
            }
            let stride = match media_type.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
                Ok(stride) => stride as i32,
                Err(_) => MFGetStrideForBitmapInfoHeader(MFVideoFormat_RGB32.data1, width)?,
            };
            Ok(Self {
                width,
                height,
                stride,
            })
        }
    }

    fn copy(self, sample: &IMFSample) -> Result<CameraFrame> {
        let mut data = ptr::null_mut();
        let mut len = 0;
        // Media Foundation keeps the contiguous byte buffer valid while locked.
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            buffer.Lock(&mut data, None, Some(&mut len))?;
            let frame = if data.is_null() {
                Err(Error::new(E_FAIL, "Camera returned an empty frame."))
            } else {
                self.rgba(std::slice::from_raw_parts(data, len as usize))
            };
            buffer.Unlock()?;
            frame
        }
    }

    fn rgba(self, data: &[u8]) -> Result<CameraFrame> {
        let width_bytes = self.width as usize * 4;
        let height = self.height as usize;
        let stride = self.stride.unsigned_abs() as usize;
        let required_bytes = (height - 1)
            .checked_mul(stride)
            .and_then(|offset| offset.checked_add(width_bytes));
        if stride < width_bytes || required_bytes.is_none_or(|size| size > data.len()) {
            return Err(Error::new(E_FAIL, "Camera returned a truncated frame."));
        }
        let mut rgba = Vec::with_capacity(width_bytes * height);
        for row in 0..height {
            let row = if self.stride < 0 {
                height - 1 - row
            } else {
                row
            };
            let start = row * stride;
            for pixel in data[start..start + width_bytes].as_chunks::<4>().0 {
                rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }
        }
        Ok(CameraFrame {
            width: self.width,
            height: self.height,
            rgba,
        })
    }
}

#[implement(IMFSourceReaderCallback)]
struct Callback {
    generation: u64,
    tx: Sender<Message>,
    format: Arc<Mutex<Option<Format>>>,
}

impl IMFSourceReaderCallback_Impl for Callback_Impl {
    fn OnReadSample(
        &self,
        status: HRESULT,
        _: u32,
        flags: u32,
        _: i64,
        sample: Ref<'_, IMFSample>,
    ) -> Result<()> {
        let result = status.ok().and_then(|()| {
            if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32 != 0 {
                return Err(Error::new(
                    E_FAIL,
                    "The camera disconnected or stopped sending video.",
                ));
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                return Ok(Sample::FormatChanged);
            }
            match (sample.as_ref(), *self.format.lock().unwrap()) {
                (Some(sample), Some(format)) => format.copy(sample).map(Sample::Frame),
                _ => Ok(Sample::Pending),
            }
        });
        let _ = self.tx.send(Message::Sample(self.generation, result));
        Ok(())
    }

    fn OnFlush(&self, _: u32) -> Result<()> {
        Ok(())
    }

    fn OnEvent(&self, _: u32, _: Ref<'_, IMFMediaEvent>) -> Result<()> {
        Ok(())
    }
}

fn save_photo(frame: &CameraFrame, mirrored: bool, path: &Path) -> std::result::Result<(), String> {
    let stride = (frame.width as usize)
        .checked_mul(4)
        .filter(|stride| *stride > 0)
        .ok_or("The camera frame has an invalid width.")?;
    if frame.height == 0 || stride.checked_mul(frame.height as usize) != Some(frame.rgba.len()) {
        return Err("The camera frame has an invalid size.".into());
    }
    let directory = path.parent().ok_or("Choose a folder for the photo.")?;
    let mut file = tempfile::NamedTempFile::new_in(directory)
        .map_err(|error| format!("Could not create photo: {error}"))?;
    let mut flipped;
    let pixels = if mirrored {
        flipped = frame.rgba.clone();
        for row in flipped.chunks_exact_mut(stride) {
            row.as_chunks_mut::<4>().0.reverse();
        }
        &flipped
    } else {
        &frame.rgba
    };
    PngEncoder::new(file.as_file_mut())
        .write_image(pixels, frame.width, frame.height, ExtendedColorType::Rgba8)
        .map_err(|error| format!("Could not encode photo: {error}"))?;
    file.persist_noclobber(path)
        .map_err(|error| format!("Could not save photo: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padded_bottom_up_bgrx_becomes_opaque_top_down_rgba() {
        let data = [9, 8, 7, 0, 99, 99, 99, 99, 3, 2, 1, 0];
        let format = Format {
            width: 1,
            height: 2,
            stride: -8,
        };
        assert_eq!(
            format.rgba(&data).unwrap().rgba,
            [1, 2, 3, 255, 7, 8, 9, 255]
        );
        assert!(format.rgba(&data[..11]).is_err());
    }

    #[test]
    fn captures_mirrored_png_without_overwriting_an_existing_photo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.png");
        let frame = CameraFrame {
            width: 2,
            height: 1,
            rgba: vec![100, 101, 102, 255, 200, 201, 202, 255],
        };
        save_photo(&frame, true, &path).unwrap();
        assert!(save_photo(&frame, false, &path).is_err());
        assert_eq!(
            image::open(path).unwrap().into_rgba8().into_raw(),
            [200, 201, 202, 255, 100, 101, 102, 255]
        );
    }
}
