use std::sync::LazyLock;

use cpui::{Bitmap, Color, Theme};
use image::imageops::{self, FilterType};
use image::{ImageBuffer, Rgba};

const NAVY: u32 = 0x0f172a;
const CYAN: u32 = 0x06b6d4;
const DEEP_CYAN: u32 = 0x0e7490;
const ICON_SIZE: u32 = 64;

pub fn icon() -> Bitmap {
    static ICON: LazyLock<Bitmap> = LazyLock::new(|| {
        let logo = Bitmap::from_png(include_bytes!("../../assets/logo-256.png")).expect("logo-256.png");
        let (width, height) = logo.size();
        let pixels = logo.rgba().to_vec();
        let view = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, pixels.clone()).expect("Bitmap は 幅×高さ×4");
        let opaque = |x: u32, y: u32| pixels[((y * width + x) * 4 + 3) as usize] > 0;
        let xs = || (0..width).filter(|&x| (0..height).any(|y| opaque(x, y)));
        let ys = || (0..height).filter(|&y| (0..width).any(|x| opaque(x, y)));
        let (left, right) = (xs().min().unwrap_or(0), xs().max().map_or(width, |x| x + 1));
        let (top, bottom) = (ys().min().unwrap_or(0), ys().max().map_or(height, |y| y + 1));
        let side = (right - left).max(bottom - top);
        let cropped = imageops::crop_imm(&view, left, top, right - left, bottom - top).to_image();
        let mut square = ImageBuffer::from_pixel(side, side, Rgba([0, 0, 0, 0]));
        imageops::overlay(&mut square, &cropped, i64::from(side - (right - left)) / 2, i64::from(side - (bottom - top)) / 2);
        let small = imageops::resize(&square, ICON_SIZE, ICON_SIZE, FilterType::CatmullRom);
        Bitmap::from_rgba(ICON_SIZE, ICON_SIZE, small.into_raw()).expect("64×64")
    });
    ICON.clone()
}

pub fn selected(theme: &Theme) -> Color {
    Color::hex(if theme.is_dark() { 0x1e3354 } else { 0xbae6fd })
}

pub fn accent_ink(theme: &Theme) -> Color {
    Color::hex(if theme.is_dark() { CYAN } else { DEEP_CYAN })
}

pub fn theme(base: Theme) -> Theme {
    let hex = Color::hex;
    let sized = Theme {
        radius_sm: 4.0,
        radius: 6.0,
        radius_lg: 8.0,
        row_height: 36.0,
        shadow: hex(0x000000).alpha(0.0),
        ..base
    };
    let colored = if base.is_dark() {
        Theme {
            background: hex(0x18181b),
            surface: hex(0x222226),
            muted: hex(0x2d2d32),
            foreground: hex(0xf4f4f5),
            muted_foreground: hex(0xa8a8b0),
            border: hex(0x333338),
            border_strong: hex(0x52525b),
            secondary: hex(0x2d2d32),
            secondary_foreground: hex(0xf4f4f5),
            success: hex(0x34d399),
            ..sized
        }
    } else {
        Theme {
            background: hex(0xf8fafc),
            surface: hex(0xffffff),
            muted: hex(0xeef2f6),
            foreground: hex(NAVY),
            muted_foreground: hex(0x475569),
            border: hex(0xe2e8f0),
            border_strong: hex(0xcbd5e1),
            secondary: hex(0xeef2f6),
            secondary_foreground: hex(NAVY),
            success: hex(0x047857),
            success_foreground: hex(0xffffff),
            ..sized
        }
    };
    let accented = colored.with_accent(hex(CYAN));
    Theme {
        accent_foreground: hex(NAVY),
        accent_hover: hex(CYAN).mix(hex(0xffffff), 0.16),
        accent_active: hex(CYAN).mix(hex(0xffffff), 0.28),
        ring: accent_ink(&colored).alpha(if base.is_dark() { 0.6 } else { 0.8 }),
        selection: selected(&colored),
        ..accented
    }
}
