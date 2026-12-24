use std::f32::consts::TAU;

use cpui::{Color, ColorStop, Path};

use crate::config::{Hours, Mode, Palette};
use crate::i18n::Strings;

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;
pub const PHOTO_WIDTH: u32 = 768;
pub const PHOTO_BOTTOM: f32 = 672.0;
pub const BAND_WIDTH: f32 = 24.0;
pub const MARGIN: f32 = 80.0;
pub const LABEL_WIDTH: f32 = 232.0;
pub const VALUE_WIDTH: f32 = 760.0;
pub const CONTENT_WIDTH: f32 = 992.0;
pub const NAME_Y: f32 = 80.0;
pub const NAME_HEIGHT: f32 = 120.0;
pub const ID_Y: f32 = 216.0;
pub const ID_HEIGHT: f32 = 48.0;
pub const ID_GAP: f32 = 48.0;
pub const BIO_Y: f32 = 280.0;
pub const BIO_HEIGHT: f32 = 56.0;
pub const SPEC_Y: f32 = 376.0;
pub const HOURS_Y: f32 = 696.0;
pub const AXIS_Y: f32 = 808.0;
pub const AXIS_HEIGHT: f32 = 40.0;
pub const TASTE_Y: f32 = 888.0;
pub const ROW_HEIGHT: f32 = 56.0;
pub const BAR_WIDTH: f32 = 432.0;
pub const BAR_HEIGHT: f32 = 24.0;
pub const HOUR_WIDTH: f32 = 18.0;
pub const HOUR_TEXT_X: f32 = 464.0;
pub const BODY: f32 = 40.0;
pub const QUIET: f32 = 32.0;
pub const TRACK_OPACITY: f32 = 0.18;

#[derive(Clone, Copy)]
pub struct Tone {
    pub ground: u32,
    pub ink: u32,
    pub quiet: u32,
    pub primary: u32,
    pub secondary: u32,
    pub accent: u32,
    pub on_accent: u32,
}

const fn light(ground: u32, primary: u32, secondary: u32, accent: u32) -> Tone {
    Tone { ground, ink: 0x1b1d28, quiet: 0x555b6b, primary, secondary, accent, on_accent: 0xffffff }
}

const fn dark(ground: u32, primary: u32, secondary: u32) -> Tone {
    Tone { ground, ink: 0xf6f7fb, quiet: 0xbfc4d2, primary, secondary, accent: secondary, on_accent: ground }
}

pub const fn tone(palette: Palette, mode: Mode) -> Tone {
    match (palette, mode) {
        (Palette::Cyan, Mode::Light) => light(0xedf7ff, 0x0a5bd3, 0x007a9c, 0x12bfe8),
        (Palette::Cyan, Mode::Dark) => dark(0x12233d, 0x74b6ff, 0x5fe3ec),
        (Palette::Coral, Mode::Light) => light(0xfff1f0, 0xcb3426, 0xcc2e77, 0xff7db0),
        (Palette::Coral, Mode::Dark) => dark(0x3a1a24, 0xff9c86, 0xff9fc6),
        (Palette::Mint, Mode::Light) => light(0xebfaf3, 0x08784c, 0x007787, 0x22cdbe),
        (Palette::Mint, Mode::Dark) => dark(0x0f2d2a, 0x72e3ac, 0x66dce6),
        (Palette::Lilac, Mode::Light) => light(0xfaf1fc, 0x7c4dbd, 0xc2357f, 0xff86c8),
        (Palette::Lilac, Mode::Dark) => dark(0x2c1f40, 0xc9adff, 0xffa3d1),
    }
}

pub enum Shape {
    Ring { center: (f32, f32), radius: f32, width: f32 },
    Dots { first: (f32, f32), cols: u32, rows: u32, pitch: f32, radius: f32 },
    Polygon(&'static [(f32, f32)]),
}

pub struct Decor {
    pub shape: Shape,
    pub accent: bool,
    pub opacity: f32,
}

pub const DECOR: [Decor; 5] = [
    Decor { shape: Shape::Polygon(&[(1290.0, 1080.0), (2020.0, 560.0), (2020.0, 1080.0)]), accent: false, opacity: 0.1 },
    Decor { shape: Shape::Polygon(&[(1600.0, 1080.0), (2020.0, 781.0), (2020.0, 1080.0)]), accent: true, opacity: 0.3 },
    Decor { shape: Shape::Ring { center: (1770.0, 150.0), radius: 230.0, width: 72.0 }, accent: false, opacity: 0.12 },
    Decor {
        shape: Shape::Dots { first: (1692.0, 452.0), cols: 8, rows: 5, pitch: 24.0, radius: 4.0 },
        accent: false,
        opacity: 0.35,
    },
    Decor { shape: Shape::Polygon(&[(1580.0, 640.0), (1676.0, 640.0), (1628.0, 557.0)]), accent: true, opacity: 0.5 },
];

pub fn polygon(points: &[(f32, f32)]) -> Path {
    let mut path = Path::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        if index == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.close();
    path
}

pub fn circle(center: (f32, f32), radius: f32) -> Path {
    let mut path = Path::new();
    path.arc(center, radius, 0.0, TAU).close();
    path
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let x = ((a >> shift) & 0xff) as f32;
        let y = ((b >> shift) & 0xff) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

pub fn stops(from: u32, to: u32) -> [ColorStop; 9] {
    std::array::from_fn(|index| {
        let t = index as f32 / 8.0;
        ColorStop::new(Color::hex(mix(from, to, t)), t)
    })
}

pub fn segments(hours: Hours) -> Vec<(u32, u32)> {
    let (start, end) = (u32::from(hours.start) % 24, u32::from(hours.end) % 24);
    let from = (start + 12) % 24;
    let length = match (end + 24 - start) % 24 {
        0 => 24,
        length => length,
    };
    if from + length <= 24 {
        vec![(from, length)]
    } else {
        vec![(from, 24 - from), (0, from + length - 24)]
    }
}

pub fn hours_label(hours: Hours, s: &Strings) -> String {
    let Hours { start, end } = hours;
    if start == end {
        return s.card_all_day.to_owned();
    }
    let tail = match end {
        0 => "24:00".to_owned(),
        end if end < start => s.card_next_day.replace("{}", &format!("{end}:00")),
        end => format!("{end}:00"),
    };
    format!("{start}:00–{tail}")
}

pub fn name_size(name: &str) -> f32 {
    let em: f32 = name.chars().map(|c| if u32::from(c) < 256 { 0.64 } else { 1.0 }).sum();
    [112.0, 88.0, 64.0].into_iter().find(|size| em * size <= CONTENT_WIDTH).unwrap_or(64.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    fn hours(start: u8, end: u8) -> Hours {
        Hours { start, end }
    }

    #[test]
    fn 時間帯は正午始まりの軸で分ける() {
        assert_eq!(segments(hours(22, 2)), [(10, 4)]);
        assert_eq!(segments(hours(10, 14)), [(22, 2), (0, 2)]);
        assert_eq!(segments(hours(12, 12)), [(0, 24)]);
        assert_eq!(segments(hours(3, 3)), [(15, 9), (0, 15)]);
        assert_eq!(segments(hours(20, 4)), [(8, 8)]);
    }

    #[test]
    fn 時間帯の文字() {
        let s = Lang::Ja.strings();
        assert_eq!(hours_label(hours(22, 2), s), "22:00–翌2:00");
        assert_eq!(hours_label(hours(9, 18), s), "9:00–18:00");
        assert_eq!(hours_label(hours(20, 0), s), "20:00–24:00");
        assert_eq!(hours_label(hours(5, 5), s), "終日");
    }

    #[test]
    fn 色を混ぜる() {
        assert_eq!(mix(0x000000, 0xffffff, 0.0), 0x000000);
        assert_eq!(mix(0x000000, 0xffffff, 1.0), 0xffffff);
        assert_eq!(mix(0x102030, 0x304050, 0.5), 0x203040);
    }

    #[test]
    fn 長い名前は小さくする() {
        assert_eq!(name_size("しらたま"), 112.0);
        assert_eq!(name_size(&"あ".repeat(9)), 88.0);
        assert_eq!(name_size(&"a".repeat(13)), 112.0);
        assert_eq!(name_size(&"あ".repeat(15)), 64.0);
        assert_eq!(name_size(&"あ".repeat(40)), 64.0);
    }

    #[test]
    fn 全配色の文字は地や札と4_5以上の差がある() {
        let luminance = |color: u32| {
            let channel = |shift: u32| {
                let c = f64::from((color >> shift) & 0xff) / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let ratio = |a: u32, b: u32| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for palette in [Palette::Cyan, Palette::Coral, Palette::Mint, Palette::Lilac] {
            for mode in [Mode::Light, Mode::Dark] {
                let t = tone(palette, mode);
                for text in [t.ink, t.quiet, t.primary, t.secondary] {
                    assert!(ratio(text, t.ground) >= 4.5, "{palette:?} {mode:?} {text:06x}");
                }
                for fill in [t.primary, t.secondary] {
                    assert!(ratio(t.on_accent, fill) >= 4.5, "{palette:?} {mode:?} 札 {fill:06x}");
                }
            }
        }
    }
}
