use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

use cpui::Bitmap;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ExtendedColorType, ImageBuffer, ImageDecoder, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};

const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_SIDE: u32 = 16384;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;
const MAX_UPLOAD: usize = 3 * 1024 * 1024;
const MAX_SOURCE: u32 = 3072;
const OUTPUT_STEPS: u32 = 24;
pub const FRAME: (u32, u32) = (636, 576);
pub const MAX_ZOOM: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PhotoError {
    Unreadable,
    TooLarge,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Crop { x: 0.5, y: 0.5, zoom: 1.0 }
    }
}

#[derive(Clone)]
pub struct Shot {
    pub source: Bitmap,
    pub crop: Crop,
}

impl Shot {
    pub fn new(source: Bitmap) -> Shot {
        Shot { source, crop: Crop::default() }
    }

    pub fn matches(&self, other: &Shot) -> bool {
        self.source.rgba().as_ptr() == other.source.rgba().as_ptr() && self.crop == other.crop
    }
}

fn finite(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn window((width, height): (u32, u32), aspect: f32, zoom: f32) -> (f32, f32) {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
    let zoom = finite(zoom, 1.0).clamp(1.0, MAX_ZOOM);
    let (w, h) = if width / height > aspect { (height * aspect, height) } else { (width, width / aspect) };
    ((w / zoom).min(width), (h / zoom).min(height))
}

pub fn clamped(crop: Crop, size: (u32, u32), aspect: f32) -> Crop {
    let zoom = finite(crop.zoom, 1.0).clamp(1.0, MAX_ZOOM);
    let (w, h) = window(size, aspect, zoom);
    let center = |value: f32, part: f32, whole: u32| {
        let half = (part / whole.max(1) as f32 / 2.0).min(0.5);
        finite(value, 0.5).clamp(half, 1.0 - half)
    };
    Crop { x: center(crop.x, w, size.0), y: center(crop.y, h, size.1), zoom }
}

pub fn source_rect(size: (u32, u32), aspect: f32, crop: Crop) -> (f32, f32, f32, f32) {
    let crop = clamped(crop, size, aspect);
    let (w, h) = window(size, aspect, crop.zoom);
    let (width, height) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let x = (crop.x * width - w / 2.0).clamp(0.0, width - w);
    let y = (crop.y * height - h / 2.0).clamp(0.0, height - h);
    (x, y, w, h)
}

pub fn pan(crop: Crop, size: (u32, u32), aspect: f32, (dx, dy): (f32, f32)) -> Crop {
    let crop = clamped(crop, size, aspect);
    let (w, h) = window(size, aspect, crop.zoom);
    let x = crop.x - finite(dx, 0.0) * w / size.0.max(1) as f32;
    let y = crop.y - finite(dy, 0.0) * h / size.1.max(1) as f32;
    clamped(Crop { x, y, ..crop }, size, aspect)
}

pub fn zoom_to(crop: Crop, size: (u32, u32), aspect: f32, zoom: f32, (u, v): (f32, f32)) -> Crop {
    let crop = clamped(crop, size, aspect);
    let (u, v) = (finite(u, 0.5).clamp(0.0, 1.0), finite(v, 0.5).clamp(0.0, 1.0));
    let (x, y, w, h) = source_rect(size, aspect, crop);
    let (at_x, at_y) = (x + w * u, y + h * v);
    let zoom = finite(zoom, crop.zoom).clamp(1.0, MAX_ZOOM);
    let (w, h) = window(size, aspect, zoom);
    let x = (at_x + w * (0.5 - u)) / size.0.max(1) as f32;
    let y = (at_y + h * (0.5 - v)) / size.1.max(1) as f32;
    clamped(Crop { x, y, zoom }, size, aspect)
}

fn pixel_rect(size: (u32, u32), aspect: f32, crop: Crop) -> (u32, u32, u32, u32) {
    let (x, y, w, h) = source_rect(size, aspect, crop);
    let part = |start: f32, length: f32, whole: u32| {
        let length = (length.round() as u32).clamp(1, whole.max(1));
        ((start.round() as u32).min(whole.max(1) - length), length)
    };
    let ((x, w), (y, h)) = (part(x, w, size.0), part(y, h, size.1));
    (x, y, w, h)
}

fn aspect() -> f32 {
    FRAME.0 as f32 / FRAME.1 as f32
}

pub fn render(source: &Bitmap, crop: Crop, width: u32, height: u32) -> Vec<u8> {
    let size = source.size();
    let view = ImageBuffer::<Rgba<u8>, &[u8]>::from_raw(size.0, size.1, source.rgba()).expect("Bitmap は 幅×高さ×4");
    let (x, y, w, h) = pixel_rect(size, width as f32 / height as f32, crop);
    let part = imageops::crop_imm(&view, x, y, w, h);
    let resized = imageops::resize(&*part, width, height, FilterType::CatmullRom);
    resized.as_raw().as_chunks::<4>().0.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect()
}

pub fn preview(source: &Bitmap, crop: Crop, width: u32, height: u32) -> Vec<u8> {
    let size = source.size();
    let (x, y, w, h) = source_rect(size, width as f32 / height as f32, crop);
    let (columns, rows) = (size.0 as usize, size.1 as usize);
    let along = |index: u32, count: u32, start: f32, length: f32, limit: usize| {
        let at = (start + (index as f32 + 0.5) / count as f32 * length - 0.5).clamp(0.0, (limit - 1) as f32);
        let first = at as usize;
        (first, (first + 1).min(limit - 1), ((at - first as f32) * 256.0) as u32)
    };
    let across: Vec<_> = (0..width).map(|index| along(index, width, x, w, columns)).collect();
    let rgba = source.rgba();
    let mut out = Vec::with_capacity((width * height * 3) as usize);
    for row in 0..height {
        let (top, bottom, down) = along(row, height, y, h, rows);
        let (top, bottom) = (&rgba[top * columns * 4..], &rgba[bottom * columns * 4..]);
        for &(left, right, side) in &across {
            for channel in 0..3 {
                let mix = |row: &[u8]| {
                    u32::from(row[left * 4 + channel]) * (256 - side) + u32::from(row[right * 4 + channel]) * side
                };
                out.push(((mix(top) * (256 - down) + mix(bottom) * down) >> 16) as u8);
            }
        }
    }
    out
}

pub fn encode(shot: &Shot) -> Result<Vec<u8>, PhotoError> {
    let (_, _, width, _) = pixel_rect(shot.source.size(), aspect(), shot.crop);
    let (step_x, step_y) = (FRAME.0 / 12, FRAME.1 / 12);
    let steps = (width / step_x).clamp(1, OUTPUT_STEPS);
    let (width, height) = (step_x * steps, step_y * steps);
    let rgb = render(&shot.source, shot.crop, width, height);
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(&rgb, width, height, ExtendedColorType::Rgb8)
        .map_err(failure)?;
    if jpeg.len() > MAX_UPLOAD {
        return Err(PhotoError::TooLarge);
    }
    Ok(jpeg)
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

fn bitmap(image: RgbaImage) -> Result<Bitmap, PhotoError> {
    let (width, height) = image.dimensions();
    Bitmap::from_rgba(width, height, image.into_raw()).ok_or(PhotoError::Unreadable)
}

pub fn load(bytes: &[u8]) -> Result<Bitmap, PhotoError> {
    bitmap(decode(bytes)?.into_rgba8())
}

pub fn prepare(path: &Path) -> Result<Bitmap, PhotoError> {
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
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    if longest > MAX_SOURCE {
        let shrunk = |side: u32| ((u64::from(side) * u64::from(MAX_SOURCE) / u64::from(longest)) as u32).max(1);
        image = imageops::resize(&image, shrunk(width), shrunk(height), FilterType::CatmullRom);
    }
    bitmap(image)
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
        prepare(&file(name, &encoded(&image, format))).unwrap().size()
    }

    #[test]
    fn 大きい写真は縮めて小さい写真は広げない() {
        assert_eq!(prepared("big.png", 4000, 6000, ImageFormat::Png), (2048, 3072));
        assert_eq!(prepared("wide.jpg", 4000, 1000, ImageFormat::Jpeg), (3072, 768));
        assert_eq!(prepared("small.webp", 96, 135, ImageFormat::WebP), (96, 135));
    }

    const ASPECT: f32 = 636.0 / 576.0;

    fn covers(size: (u32, u32), crop: Crop) {
        let (x, y, w, h) = source_rect(size, ASPECT, crop);
        let (width, height) = (size.0 as f32, size.1 as f32);
        assert!(x >= 0.0 && y >= 0.0 && w > 0.0 && h > 0.0, "{size:?} {crop:?} {x} {y} {w} {h}");
        assert!(x + w <= width + 0.01 && y + h <= height + 0.01, "{size:?} {crop:?} {x} {y} {w} {h}");
        assert!((w / h - ASPECT).abs() < 0.001, "{size:?} {crop:?} {w} {h}");
        let (x, y, w, h) = pixel_rect(size, ASPECT, crop);
        assert!(w >= 1 && h >= 1 && x + w <= size.0 && y + h <= size.1, "{size:?} {crop:?}");
    }

    #[test]
    fn 拡大1倍は中央を枠いっぱいに切り抜く() {
        assert_eq!(pixel_rect((1920, 1080), ASPECT, Crop::default()), (364, 0, 1193, 1080));
        assert_eq!(pixel_rect((636, 2000), ASPECT, Crop::default()), (0, 712, 636, 576));
        assert_eq!(pixel_rect((768, 1080), ASPECT, Crop::default()), (0, 192, 768, 696));
    }

    #[test]
    fn どんな値でも写真は枠を覆う() {
        let values = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e30, -1.0, 0.0, 0.3, 0.5, 1.0, 2.5, 4.0, 1e30];
        for size in [(1, 1), (1, 10000), (10000, 1), (3, 7), (636, 576), (3072, 2304)] {
            for x in values {
                for y in values {
                    for zoom in values {
                        let crop = Crop { x, y, zoom };
                        covers(size, crop);
                        covers(size, pan(crop, size, ASPECT, (x, y)));
                        covers(size, zoom_to(crop, size, ASPECT, zoom, (x, y)));
                        let c = clamped(crop, size, ASPECT);
                        assert!((0.0..=1.0).contains(&c.x) && (0.0..=1.0).contains(&c.y) && (1.0..=4.0).contains(&c.zoom));
                    }
                }
            }
        }
    }

    #[test]
    fn 動かすと写真が指の向きに動き端で止まる() {
        let size = (2000, 1000);
        let start = Crop { zoom: 2.0, ..Crop::default() };
        let (x, y, w, h) = source_rect(size, ASPECT, start);
        let moved = source_rect(size, ASPECT, pan(start, size, ASPECT, (0.25, -0.1)));
        assert!((moved.0 - (x - w * 0.25)).abs() < 0.01 && (moved.1 - (y + h * 0.1)).abs() < 0.01);
        assert_eq!(source_rect(size, ASPECT, pan(start, size, ASPECT, (100.0, 100.0))).0, 0.0);
        let far = source_rect(size, ASPECT, pan(start, size, ASPECT, (-100.0, -100.0)));
        assert!((far.0 + far.2 - 2000.0).abs() < 0.01 && (far.1 + far.3 - 1000.0).abs() < 0.01);
    }

    #[test]
    fn 指した場所を中心に拡大する() {
        let size = (2000, 1500);
        let under = |crop, (u, v): (f32, f32)| {
            let (x, y, w, h) = source_rect(size, ASPECT, crop);
            (x + w * u, y + h * v)
        };
        for anchor in [(0.5, 0.5), (0.2, 0.7), (0.9, 0.1)] {
            let before = Crop { zoom: 1.5, ..Crop::default() };
            let after = zoom_to(before, size, ASPECT, 3.0, anchor);
            let (a, b) = (under(before, anchor), under(after, anchor));
            assert_eq!(after.zoom, 3.0);
            assert!((a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1, "{a:?} {b:?}");
        }
        assert_eq!(zoom_to(Crop::default(), size, ASPECT, 9.0, (0.5, 0.5)).zoom, MAX_ZOOM);
    }

    fn striped() -> Bitmap {
        let (width, height) = (1600u32, 900u32);
        let rgba: Vec<u8> = (0..width * height)
            .flat_map(|index| {
                let (x, y) = (index % width, index / width);
                [(x / 8) as u8, (y / 4) as u8, 90, 255]
            })
            .collect();
        Bitmap::from_rgba(width, height, rgba).unwrap()
    }

    #[test]
    fn 送るjpegは枠の比率で名刺と同じ範囲が写る() {
        let shot = Shot { source: striped(), crop: Crop { x: 0.7, y: 0.4, zoom: 1.8 } };
        let sent = load(&encode(&shot).unwrap()).unwrap();
        let (width, height) = sent.size();
        assert_eq!(u64::from(width) * u64::from(FRAME.1), u64::from(height) * u64::from(FRAME.0));
        assert!(width <= 1272 && height <= 1152);
        let card = render(&shot.source, shot.crop, FRAME.0, FRAME.1);
        let again = render(&sent, Crop::default(), FRAME.0, FRAME.1);
        let preview = preview(&shot.source, shot.crop, FRAME.0, FRAME.1);
        for other in [again, preview] {
            assert_eq!(other.len(), card.len());
            let total: u64 = card.iter().zip(&other).map(|(&a, &b)| u64::from(a.abs_diff(b))).sum();
            assert!(total / (card.len() as u64) < 3, "{}", total / card.len() as u64);
        }
        let other = render(&shot.source, Crop::default(), FRAME.0, FRAME.1);
        assert!(card[0].abs_diff(other[0]) > 20);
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
