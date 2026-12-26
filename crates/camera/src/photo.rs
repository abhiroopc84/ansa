//! Atomic PNG saving shared by all camera backends.

use std::path::Path;

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

use crate::CameraFrame;

pub(crate) fn save_photo(frame: &CameraFrame, mirrored: bool, path: &Path) -> Result<(), String> {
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
