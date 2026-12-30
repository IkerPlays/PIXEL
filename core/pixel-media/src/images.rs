//! Image decoding, encoding, thumbnails and GIF animation export.

use pixel_core::{Error, Result};
use pixel_renderer::Raster;
use std::io::Cursor;
use std::path::Path;

fn err(e: image::ImageError) -> Error {
    Error::msg(e.to_string())
}

fn to_raster(img: image::DynamicImage) -> Result<Raster> {
    let rgba = img.into_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    Raster::from_rgba(w, h, rgba.into_raw()).ok_or_else(|| {
        Error::msg(format!(
            "image {w}x{h} exceeds the {} px limit",
            Raster::MAX_SIDE
        ))
    })
}

fn decode_reader<R: std::io::BufRead + std::io::Seek>(
    mut reader: image::ImageReader<R>,
) -> Result<image::DynamicImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(Raster::MAX_SIDE as u32);
    limits.max_image_height = Some(Raster::MAX_SIDE as u32);
    reader.limits(limits);
    // Cameras store photos sideways and say how to turn them.
    let mut decoder = reader.into_decoder().map_err(err)?;
    let orientation = image::ImageDecoder::orientation(&mut decoder).map_err(err)?;
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(err)?;
    image.apply_orientation(orientation);
    Ok(image)
}

pub fn load(path: &Path) -> Result<Raster> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    to_raster(decode_reader(reader)?)
}

pub fn decode(bytes: &[u8]) -> Result<Raster> {
    let reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    to_raster(decode_reader(reader)?)
}

/// Pixel dimensions without decoding the whole file.
pub fn dimensions(path: &Path) -> Result<(u32, u32)> {
    // By content, so that a misnamed file is still measured.
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    reader.into_dimensions().map_err(err)
}

/// Channels and bits per channel, read from the header.
pub fn channels(path: &Path) -> Result<(u8, u8)> {
    use image::ImageDecoder as _;
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let color = reader.into_decoder().map_err(err)?.color_type();
    let count = color.channel_count();
    Ok((count, (color.bits_per_pixel() / u16::from(count)) as u8))
}

/// Downscaled copy that fits in `side` x `side`, keeping the aspect ratio.
pub fn thumbnail(path: &Path, side: u32) -> Result<Raster> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    to_raster(decode_reader(reader)?.thumbnail(side, side))
}

fn buffer(r: &Raster) -> Result<image::RgbaImage> {
    image::RgbaImage::from_raw(r.width as u32, r.height as u32, r.pixels.clone())
        .ok_or_else(|| Error::msg("invalid image buffer"))
}

pub fn encode_png(r: &Raster) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    buffer(r)?
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(err)?;
    Ok(out.into_inner())
}

pub fn save_png(r: &Raster, path: &Path) -> Result<()> {
    pixel_core::write_atomic(path, &encode_png(r)?)
}

/// Saves as JPEG, which has no transparency. `quality` is 1 to 100.
pub fn save_jpeg(r: &Raster, path: &Path, quality: u8) -> Result<()> {
    pixel_core::write_atomic(path, &encode_jpeg(r, quality)?)
}

pub fn encode_jpeg(r: &Raster, quality: u8) -> Result<Vec<u8>> {
    let rgb = image::DynamicImage::ImageRgba8(buffer(r)?).into_rgb8();
    let mut out = Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100))
        .encode_image(&rgb)
        .map_err(err)?;
    Ok(out.into_inner())
}

/// Writes a looping GIF. Frames must share one size.
pub fn save_gif(frames: &[Raster], fps: u32, path: &Path) -> Result<()> {
    use image::codecs::gif::{GifEncoder, Repeat};
    if frames.is_empty() {
        return Err(Error::msg("no frames to export"));
    }
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 10);
        encoder.set_repeat(Repeat::Infinite).map_err(err)?;
        let delay = image::Delay::from_numer_denom_ms(1000, fps.max(1));
        for frame in frames {
            encoder
                .encode_frame(image::Frame::from_parts(buffer(frame)?, 0, 0, delay))
                .map_err(err)?;
        }
    }
    pixel_core::write_atomic(path, &out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_round_trip_and_gif() {
        let r = Raster::filled(5, 3, [1, 2, 3, 255]);
        assert_eq!(decode(&encode_png(&r).unwrap()).unwrap(), r);
        let path = std::env::temp_dir().join(format!("pixel-gif-{}.gif", std::process::id()));
        save_gif(&[r.clone(), r], 12, &path).unwrap();
        assert!(std::fs::read(&path).unwrap().starts_with(b"GIF89a"));
        std::fs::remove_file(path).unwrap();
        assert!(decode(b"nope").is_err());
    }
}
