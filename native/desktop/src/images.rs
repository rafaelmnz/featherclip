//! Image clips from pixels or files, and decoding stored clip images (bounded by the core).
use crate::history::{Clip, Kind, MAX_IMAGE_BYTES};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

pub fn decode_image(bytes: &[u8]) -> image::ImageResult<image::RgbaImage> {
    Ok(crate::history::decode_clip_image(bytes)?.into_rgba8())
}

/// `name` is the file name it gets when dragged out: the original one for images added
/// from a file, a dated screenshot name for images copied to the clipboard.
pub fn image_clip(width: u32, height: u32, pixels: &[u8], name: Option<String>) -> crate::history::Result<Clip> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png).write_image(pixels, width, height, ExtendedColorType::Rgba8)?;
    let clip = Clip {
        private: false,
        keep: None,
        source: featherclip_core::history::Source::Here,
        kind: Kind::Image,
        body: name.unwrap_or_else(|| {
            crate::history::screenshot_name(crate::history::now_seconds())
        }),
        search_text: format!("Image {width} × {height}"),
        image: Some(png),
        favorite: false,
        file: None,
    };
    clip.validate()?;
    Ok(clip)
}

pub fn image_from_file(path: &Path) -> crate::history::Result<Clip> {
    if !fs::metadata(path)?.is_file() {
        return Err("Select a PNG, JPEG, or WebP image file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Selected image exceeds the 48 MiB limit".into());
    }
    // Only the PNG, JPEG and WebP decoders are built in (see Cargo.toml).
    let pixels = decode_image(&bytes).map_err(|error| -> Box<dyn std::error::Error> {
        match error {
            image::ImageError::Unsupported(_) => "Select a PNG, JPEG, or WebP image file".into(),
            image::ImageError::Limits(_) => "Selected image exceeds the 48 MiB decoded size limit".into(),
            other => other.into(),
        }
    })?;
    let (width, height) = pixels.dimensions();
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| crate::files::valid_name(name))
        .map(str::to_owned);
    image_clip(width, height, pixels.as_raw(), name)
}


