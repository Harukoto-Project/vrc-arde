use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use cpui::Bitmap;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};

const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_SIDE: u32 = 16384;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;
const MAX_UPLOAD: usize = 3 * 1024 * 1024;
const WIDTH: u32 = 1152;
const HEIGHT: u32 = 1620;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PhotoError {
    Unreadable,
    TooLarge,
}

#[derive(Clone)]
pub struct Photo {
    pub jpeg: Arc<[u8]>,
    pub bitmap: Bitmap,
}

fn failure(error: image::ImageError) -> PhotoError {
    match error {
        image::ImageError::Limits(_) => PhotoError::TooLarge,
        _ => PhotoError::Unreadable,
    }
}

fn decode(bytes: &[u8]) -> Result<DynamicImage, PhotoError> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| PhotoError::Unreadable)?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP)) {
        return Err(PhotoError::Unreadable);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(failure)?;
    if decoder.total_bytes() > MAX_ALLOC {
        return Err(PhotoError::TooLarge);
    }
    let orientation = decoder.orientation().map_err(failure)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(failure)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn crop((width, height): (u32, u32), (ratio_width, ratio_height): (u32, u32)) -> (u32, u32, u32, u32) {
    let scaled = |side: u32, by: u32, over: u32| ((u64::from(side) * u64::from(by) / u64::from(over)) as u32).max(1);
    let w = width.min(scaled(height, ratio_width, ratio_height));
    let h = height.min(scaled(width, ratio_height, ratio_width));
    ((width - w) / 2, (height - h) / 2, w, h)
}

pub fn cover(source: &Bitmap, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = source.size();
    let view = ImageBuffer::<Rgba<u8>, &[u8]>::from_raw(w, h, source.rgba()).expect("Bitmap は 幅×高さ×4");
    let (x, y, w, h) = crop((w, h), (width, height));
    let part = imageops::crop_imm(&view, x, y, w, h);
    imageops::resize(&*part, width, height, FilterType::CatmullRom).into_raw()
}

fn bitmap(image: RgbaImage) -> Result<Bitmap, PhotoError> {
    let (width, height) = image.dimensions();
    Bitmap::from_rgba(width, height, image.into_raw()).ok_or(PhotoError::Unreadable)
}

pub fn load(bytes: &[u8]) -> Result<Bitmap, PhotoError> {
    bitmap(decode(bytes)?.into_rgba8())
}

pub fn prepare(path: &Path) -> Result<Photo, PhotoError> {
    let mut bytes = Vec::new();
    let file = File::open(path).map_err(|_| PhotoError::Unreadable)?;
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).map_err(|_| PhotoError::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(PhotoError::TooLarge);
    }
    let mut image = decode(&bytes)?.into_rgba8();
    for Rgba([r, g, b, a]) in image.pixels_mut() {
        for channel in [r, g, b] {
            *channel = ((u32::from(*channel) * u32::from(*a) + 255 * (255 - u32::from(*a)) + 127) / 255) as u8;
        }
        *a = 255;
    }
    let (x, y, width, height) = crop(image.dimensions(), (768, 1080));
    let mut image = imageops::crop_imm(&image, x, y, width, height).to_image();
    if width > WIDTH || height > HEIGHT {
        let scale = (f64::from(WIDTH) / f64::from(width)).min(f64::from(HEIGHT) / f64::from(height));
        let shrunk = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
        let (width, height) = (shrunk(width), shrunk(height));
        image = imageops::resize(&image, width, height, FilterType::CatmullRom);
    }
    let mut jpeg = Vec::new();
    let rgb = DynamicImage::ImageRgba8(image).into_rgb8();
    JpegEncoder::new_with_quality(&mut jpeg, 90).encode_image(&rgb).map_err(failure)?;
    if jpeg.len() > MAX_UPLOAD {
        return Err(PhotoError::TooLarge);
    }
    let bitmap = bitmap(DynamicImage::ImageRgb8(rgb).into_rgba8())?;
    Ok(Photo { jpeg: jpeg.into(), bitmap })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use image::RgbImage;

    use super::*;

    fn encoded(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("arde-photo-{}-{name}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        path
    }

    fn prepared(name: &str, width: u32, height: u32, format: ImageFormat) -> (u32, u32) {
        let image = DynamicImage::ImageRgb8(RgbImage::new(width, height));
        let photo = prepare(&file(name, &encoded(&image, format))).unwrap();
        assert_eq!(load(&photo.jpeg).unwrap().size(), photo.bitmap.size());
        photo.bitmap.size()
    }

    #[test]
    fn 中央を768対1080で切り抜く() {
        assert_eq!(crop((1920, 1080), (768, 1080)), (576, 0, 768, 1080));
        assert_eq!(crop((768, 2000), (768, 1080)), (0, 460, 768, 1080));
        assert_eq!(crop((1, 100), (768, 1080)), (0, 49, 1, 1));
    }

    #[test]
    fn 大きい写真は縮めて小さい写真は広げない() {
        assert_eq!(prepared("big.png", 2000, 3000, ImageFormat::Png), (1152, 1620));
        assert_eq!(prepared("wide.jpg", 4000, 1000, ImageFormat::Jpeg), (711, 1000));
        assert_eq!(prepared("small.webp", 96, 135, ImageFormat::WebP), (96, 135));
    }

    #[test]
    fn exifの向きを直す() {
        let mut image = RgbImage::new(64, 32);
        for (x, _, pixel) in image.enumerate_pixels_mut() {
            *pixel = if x < 32 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) };
        }
        let jpeg = encoded(&DynamicImage::ImageRgb8(image), ImageFormat::Jpeg);
        let exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut rotated = jpeg[..2].to_vec();
        rotated.extend([0xff, 0xe1, 0, exif.len() as u8 + 2]);
        rotated.extend(exif);
        rotated.extend(&jpeg[2..]);
        let upright = load(&rotated).unwrap();
        assert_eq!(upright.size(), (32, 64));
        let pixel = |x: usize, y: usize| &upright.rgba()[(y * 32 + x) * 4..][..3];
        assert!(pixel(16, 8)[0] > 200 && pixel(16, 56)[2] > 200);
    }

    fn png_claiming(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = encoded(&DynamicImage::ImageRgba8(RgbaImage::new(1, 1)), ImageFormat::Png);
        bytes[16..20].copy_from_slice(&width.to_be_bytes());
        bytes[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = !bytes[12..29].iter().fold(!0u32, |crc, &byte| {
            (0..8).fold(crc ^ u32::from(byte), |c, _| (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg()))
        });
        bytes[29..33].copy_from_slice(&crc.to_be_bytes());
        bytes
    }

    #[test]
    fn 上限を超える画像と対象外の形式は読まない() {
        assert_eq!(load(&png_claiming(MAX_SIDE + 1, 1)), Err(PhotoError::TooLarge));
        assert_eq!(load(&png_claiming(9000, 9000)), Err(PhotoError::TooLarge));
        assert_eq!(load(b"GIF89a\x01\0\x01\0\0\0\0;"), Err(PhotoError::Unreadable));
        assert_eq!(load(b"text"), Err(PhotoError::Unreadable));
        let huge = file("huge.png", b"");
        File::options().write(true).open(&huge).unwrap().set_len(MAX_FILE + 1).unwrap();
        assert_eq!(prepare(&huge).map(|_| ()), Err(PhotoError::TooLarge));
    }
}
