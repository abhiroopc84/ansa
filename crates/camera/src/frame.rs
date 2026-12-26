//! Pixel-buffer conversions shared by the camera backends.
//!
//! Every backend returns packed, top-down RGBA frames. These helpers validate
//! dimensions, row strides and truncated buffers before converting so a bad
//! driver frame produces an explicit error instead of a panic.

use crate::CameraFrame;

const MAX_DIM: usize = 4096;

fn checked_rgba_len(width: usize, height: usize) -> Result<usize, String> {
    width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())
}

fn validate_size(width: usize, height: usize) -> Result<(), String> {
    if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
        return Err("Camera returned an invalid frame size.".to_owned());
    }
    Ok(())
}

fn frame(width: usize, height: usize, rgba: Vec<u8>) -> CameraFrame {
    CameraFrame {
        width: width as u32,
        height: height as u32,
        rgba,
    }
}

fn row_extent(
    height: usize,
    stride: usize,
    row_bytes: usize,
    data_len: usize,
) -> Result<(), String> {
    if stride < row_bytes {
        return Err("Camera returned an invalid frame stride.".to_owned());
    }
    let required = stride
        .checked_mul(height - 1)
        .and_then(|offset| offset.checked_add(row_bytes))
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    if required > data_len {
        return Err("Camera returned a truncated frame.".to_owned());
    }
    Ok(())
}

fn clamp_u8(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

fn yuv_to_rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    // BT.601 studio-swing conversion used by UVC-style YUYV/NV12 streams.
    let c = i32::from(y) - 16;
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    [
        clamp_u8((298 * c + 409 * e + 128) >> 8),
        clamp_u8((298 * c - 100 * d - 208 * e + 128) >> 8),
        clamp_u8((298 * c + 516 * d + 128) >> 8),
    ]
}

fn push_rgba(rgba: &mut Vec<u8>, [r, g, b]: [u8; 3]) {
    rgba.extend_from_slice(&[r, g, b, 255]);
}

fn push_yuv_pair(rgba: &mut Vec<u8>, y0: u8, y1: u8, u: u8, v: u8) {
    push_rgba(rgba, yuv_to_rgb(y0, u, v));
    push_rgba(rgba, yuv_to_rgb(y1, u, v));
}

/// Converts packed 32-bit BGRA (top-down, possibly padded rows) to RGBA.
pub(crate) fn bgra_to_rgba(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
) -> Result<CameraFrame, String> {
    validate_size(width, height)?;
    let row_bytes = width
        .checked_mul(4)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    row_extent(height, stride, row_bytes, data.len())?;
    let mut rgba = Vec::with_capacity(checked_rgba_len(width, height)?);
    for row in 0..height {
        let start = row * stride;
        for pixel in data[start..start + row_bytes].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    Ok(frame(width, height, rgba))
}

/// Converts packed 24-bit RGB (`bgr = false`) or BGR (`bgr = true`) to RGBA.
pub(crate) fn rgb24_to_rgba(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    bgr: bool,
) -> Result<CameraFrame, String> {
    validate_size(width, height)?;
    let row_bytes = width
        .checked_mul(3)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    row_extent(height, stride, row_bytes, data.len())?;
    let mut rgba = Vec::with_capacity(checked_rgba_len(width, height)?);
    for row in 0..height {
        let start = row * stride;
        for pixel in data[start..start + row_bytes].as_chunks::<3>().0 {
            if bgr {
                push_rgba(&mut rgba, [pixel[2], pixel[1], pixel[0]]);
            } else {
                push_rgba(&mut rgba, [pixel[0], pixel[1], pixel[2]]);
            }
        }
    }
    Ok(frame(width, height, rgba))
}

/// Converts 8-bit greyscale pixels to opaque RGBA.
pub(crate) fn gray_to_rgba(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
) -> Result<CameraFrame, String> {
    validate_size(width, height)?;
    row_extent(height, stride, width, data.len())?;
    let mut rgba = Vec::with_capacity(checked_rgba_len(width, height)?);
    for row in 0..height {
        let start = row * stride;
        for &value in &data[start..start + width] {
            push_rgba(&mut rgba, [value, value, value]);
        }
    }
    Ok(frame(width, height, rgba))
}

/// Converts packed YUYV (Y0 U Y1 V) to RGBA.
pub(crate) fn yuyv_to_rgba(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
) -> Result<CameraFrame, String> {
    validate_size(width, height)?;
    if !width.is_multiple_of(2) {
        return Err("Camera returned an odd-width YUYV frame.".to_owned());
    }
    let row_bytes = width
        .checked_mul(2)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    row_extent(height, stride, row_bytes, data.len())?;
    let mut rgba = Vec::with_capacity(checked_rgba_len(width, height)?);
    for row in 0..height {
        let start = row * stride;
        for pixel in data[start..start + row_bytes].as_chunks::<4>().0 {
            push_yuv_pair(&mut rgba, pixel[0], pixel[2], pixel[1], pixel[3]);
        }
    }
    Ok(frame(width, height, rgba))
}

/// Converts packed UYVY (U Y0 V Y1) to RGBA.
pub(crate) fn uyvy_to_rgba(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
) -> Result<CameraFrame, String> {
    validate_size(width, height)?;
    if !width.is_multiple_of(2) {
        return Err("Camera returned an odd-width UYVY frame.".to_owned());
    }
    let row_bytes = width
        .checked_mul(2)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    row_extent(height, stride, row_bytes, data.len())?;
    let mut rgba = Vec::with_capacity(checked_rgba_len(width, height)?);
    for row in 0..height {
        let start = row * stride;
        for pixel in data[start..start + row_bytes].as_chunks::<4>().0 {
            push_yuv_pair(&mut rgba, pixel[1], pixel[3], pixel[0], pixel[2]);
        }
    }
    Ok(frame(width, height, rgba))
}

/// Converts NV12 (Y plane followed by an interleaved UV plane) to RGBA.
pub(crate) fn nv12_to_rgba(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
) -> Result<CameraFrame, String> {
    validate_size(width, height)?;
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err("Camera returned an odd-dimension NV12 frame.".to_owned());
    }
    let y_stride = stride.max(width);
    let y_bytes = y_stride
        .checked_mul(height)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    let uv_stride = y_stride;
    let uv_bytes = uv_stride
        .checked_mul(height / 2)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    let required = y_bytes
        .checked_add(uv_bytes)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    if required > data.len() {
        return Err("Camera returned a truncated frame.".to_owned());
    }
    let mut rgba = Vec::with_capacity(checked_rgba_len(width, height)?);
    for y in 0..height {
        let y_row = y * y_stride;
        let uv_row = y_bytes + (y / 2) * uv_stride;
        for x in (0..width).step_by(2) {
            let u = data[uv_row + x];
            let v = data[uv_row + x + 1];
            push_yuv_pair(&mut rgba, data[y_row + x], data[y_row + x + 1], u, v);
        }
    }
    Ok(frame(width, height, rgba))
}

/// Converts planar I420 / YU12 (Y, U, V planes) to RGBA.
pub(crate) fn i420_to_rgba(
    data: &[u8],
    width: usize,
    height: usize,
    stride: usize,
) -> Result<CameraFrame, String> {
    validate_size(width, height)?;
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err("Camera returned an odd-dimension I420 frame.".to_owned());
    }
    let y_stride = stride.max(width);
    if !y_stride.is_multiple_of(2) {
        return Err("Camera returned an unsupported I420 stride.".to_owned());
    }
    let c_stride = y_stride / 2;
    let y_bytes = y_stride
        .checked_mul(height)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    let c_bytes = c_stride
        .checked_mul(height / 2)
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    let required = y_bytes
        .checked_add(
            c_bytes
                .checked_mul(2)
                .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?,
        )
        .ok_or_else(|| "Camera returned an invalid frame size.".to_owned())?;
    if required > data.len() {
        return Err("Camera returned a truncated frame.".to_owned());
    }
    let u_plane = y_bytes;
    let v_plane = y_bytes + c_bytes;
    let mut rgba = Vec::with_capacity(checked_rgba_len(width, height)?);
    for y in 0..height {
        let y_row = y * y_stride;
        let c_row = (y / 2) * c_stride;
        for x in (0..width).step_by(2) {
            let u = data[u_plane + c_row + x / 2];
            let v = data[v_plane + c_row + x / 2];
            push_yuv_pair(&mut rgba, data[y_row + x], data[y_row + x + 1], u, v);
        }
    }
    Ok(frame(width, height, rgba))
}

/// Decodes a Motion JPEG frame into RGBA.
pub(crate) fn mjpeg_to_rgba(data: &[u8]) -> Result<CameraFrame, String> {
    let image = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg)
        .map_err(|error| format!("Camera returned an invalid JPEG frame: {error}"))?;
    let rgba = image.into_rgba8();
    let (width, height) = rgba.dimensions();
    let width = width as usize;
    let height = height as usize;
    validate_size(width, height)?;
    Ok(frame(width, height, rgba.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_rows_respect_stride_and_swap_channels() {
        let data = [10, 20, 30, 255, 40, 50, 60, 255, 99, 99];
        let converted = bgra_to_rgba(&data, 2, 1, 10).unwrap();
        assert_eq!(converted.rgba, [30, 20, 10, 255, 60, 50, 40, 255]);
        assert!(bgra_to_rgba(&data[..7], 2, 1, 10).is_err());
    }

    #[test]
    fn rgb24_and_bgr24_convert_with_padding() {
        let rgb = [1, 2, 3, 4, 5, 6, 9];
        let converted = rgb24_to_rgba(&rgb, 2, 1, 7, false).unwrap();
        assert_eq!(converted.rgba, [1, 2, 3, 255, 4, 5, 6, 255]);
        let bgr = [3, 2, 1, 6, 5, 4];
        let converted = rgb24_to_rgba(&bgr, 2, 1, 6, true).unwrap();
        assert_eq!(converted.rgba, [1, 2, 3, 255, 4, 5, 6, 255]);
    }

    #[test]
    fn yuyv_white_and_black_pairs_convert_to_rgba() {
        let data = [235, 128, 16, 128];
        let converted = yuyv_to_rgba(&data, 2, 1, 4).unwrap();
        assert_eq!(converted.rgba, [255, 255, 255, 255, 0, 0, 0, 255]);
        let uyvy = [128, 235, 128, 16];
        let converted = uyvy_to_rgba(&uyvy, 2, 1, 4).unwrap();
        assert_eq!(converted.rgba, [255, 255, 255, 255, 0, 0, 0, 255]);
    }

    #[test]
    fn nv12_and_i420_convert_even_frames() {
        let nv12 = [235, 16, 235, 16, 128, 128];
        let converted = nv12_to_rgba(&nv12, 2, 2, 2).unwrap();
        assert_eq!(
            converted.rgba,
            [
                255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255,
            ]
        );
        let i420 = [235, 16, 235, 16, 128, 128];
        let converted = i420_to_rgba(&i420, 2, 2, 2).unwrap();
        assert_eq!(
            converted.rgba,
            [
                255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255,
            ]
        );
    }

    #[test]
    fn rejects_truncated_and_odd_frames() {
        assert!(yuyv_to_rgba(&[0, 0, 0], 2, 1, 4).is_err());
        assert!(nv12_to_rgba(&[0; 16], 1, 2, 1).is_err());
    }

    #[test]
    fn gray_expands_each_pixel() {
        let converted = gray_to_rgba(&[7, 255], 2, 1, 2).unwrap();
        assert_eq!(converted.rgba, [7, 7, 7, 255, 255, 255, 255, 255]);
    }
}
