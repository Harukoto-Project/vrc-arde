use cpui::{Bitmap, Color, Theme};

const NAVY: u32 = 0x0f172a;
const CYAN: u32 = 0x06b6d4;
const DEEP_CYAN: u32 = 0x0e7490;

pub fn icon() -> Bitmap {
    let mut pixels = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32i32 {
        for x in 0..32i32 {
            let (dx, dy) = (x * 2 - 31, y * 2 - 31);
            let corner = (dx.abs() - 17).max(0).pow(2) + (dy.abs() - 17).max(0).pow(2) <= 14 * 14;
            let dot = dx * dx + dy * dy <= 13 * 13;
            pixels.extend(if dot { [6, 182, 212, 255] } else if corner { [15, 23, 42, 255] } else { [0; 4] });
        }
    }
    Bitmap::from_rgba(32, 32, pixels).expect("32×32")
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
