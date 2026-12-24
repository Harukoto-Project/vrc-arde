use cpui::Rect;

use crate::config::{Card, Hours, Mode, Palette, Side};
use crate::i18n::Strings;
use crate::photo;

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;
pub const SCALE: f32 = 1.2;
pub const LEFT: f32 = 120.0;
pub const RIGHT: f32 = 1800.0;
pub const TOP: f32 = 376.0;
pub const PHOTO_WIDTH: u32 = photo::FRAME.0;
pub const PHOTO_HEIGHT: u32 = photo::FRAME.1;
pub const PHOTO_RADIUS: f32 = 29.0;
pub const PHOTO_BORDER: f32 = 3.6;
pub const COLUMN_WIDTH: f32 = 960.0;
pub const NAME_SIZES: [f32; 4] = [98.0, 82.0, 68.0, 56.0];
pub const ID_SIZE: f32 = 34.0;
pub const MESSAGE_SIZE: f32 = 34.0;
pub const MESSAGE_LINE: f32 = 46.0;
pub const VALUE_SIZE: f32 = 30.0;
pub const LABEL_SIZE: f32 = 22.0;
pub const FRIEND_SIZE: f32 = 32.0;
pub const HOUR_TEXT_SIZE: f32 = 26.0;
pub const ICON: f32 = 52.0;
pub const INDENT: f32 = 68.0;
pub const BAR_X: f32 = 200.0;
pub const HOUR_WIDTH: f32 = 22.0;
pub const BAR_WIDTH: f32 = HOUR_WIDTH * 24.0;
pub const BAR_HEIGHT: f32 = 20.0;
pub const HOUR_TEXT_X: f32 = BAR_X + BAR_WIDTH + 14.0;
pub const HOUR_LABEL_WIDTH: f32 = BAR_X - INDENT - 8.0;
pub const HOURS_ROW: f32 = 36.0;
pub const AXIS_HEIGHT: f32 = 26.0;
pub const LABEL_HEIGHT: f32 = 86.0;
pub const LABEL_MIN: f32 = 288.0;
pub const LABEL_MAX: f32 = 720.0;
pub const LABEL_PADDING: f32 = 56.0;
pub const TRACK_OPACITY: f32 = 0.2;

#[derive(Clone, Copy)]
pub struct Theme {
    pub bright: u32,
    pub deep: u32,
    pub dark: u32,
    pub light: u32,
}

pub const fn theme(palette: Palette) -> Theme {
    match palette {
        Palette::Sakura => Theme { bright: 0xf49aba, deep: 0xa66cdb, dark: 0x342947, light: 0xfff3f7 },
        Palette::Aurora => Theme { bright: 0x63dfd5, deep: 0x7299ff, dark: 0x192d49, light: 0xeafcff },
        Palette::Midnight => Theme { bright: 0xbc9cff, deep: 0x60d9ff, dark: 0x20213e, light: 0xf0edff },
    }
}

#[derive(Clone, Copy)]
pub struct Tone {
    pub ground: u32,
    pub ink: u32,
    pub secondary: u32,
    pub placeholder: u32,
    pub bright: u32,
    pub deep: u32,
    pub frame_dark: u32,
    pub badge_ink: u32,
    pub empty: u32,
    pub border: u32,
    pub icon_line: u32,
    pub icon_fill: u32,
    pub deco: Option<u32>,
}

pub fn tone(palette: Palette, mode: Mode) -> Tone {
    let Theme { bright, deep, dark, light } = theme(palette);
    let (secondary, badge_ink, border, icons, deco) = match palette {
        Palette::Sakura => (0x7c4fa8, 0x1c1028, 0xbc9bd7, (0x614a99, 0xf4eaff), None),
        Palette::Aurora => (0x2b62a8, 0x0b1a2e, 0x8db6e8, (0x2b62a8, 0xd3f2f6), Some(deep)),
        Palette::Midnight => (0x5b47ab, 0x14142c, 0xa99be0, (0x4b3f9e, 0xe0dcfb), Some(bright)),
    };
    let base = Tone {
        ground: light,
        ink: dark,
        secondary,
        placeholder: mix(dark, light, 0.3),
        bright,
        deep,
        frame_dark: dark,
        badge_ink,
        empty: mix(light, deep, 0.13),
        border,
        icon_line: icons.0,
        icon_fill: icons.1,
        deco,
    };
    match mode {
        Mode::Light => base,
        Mode::Dark => {
            let ground = mix(dark, 0x000000, 0.45);
            let ink = 0xf6f4fb;
            Tone {
                ground,
                ink,
                secondary: bright,
                placeholder: mix(ink, ground, 0.35),
                empty: mix(ground, deep, 0.14),
                border: mix(deep, ground, 0.2),
                icon_line: bright,
                icon_fill: mix(ground, deep, 0.32),
                ..base
            }
        }
    }
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let x = ((a >> shift) & 0xff) as f32;
        let y = ((b >> shift) & 0xff) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    Name,
    Vrchat,
    X,
    Friend,
    Message,
    Environment,
    Voice,
    Language,
    Avatar,
    Weekday,
    Holiday,
    Likes,
    Dislikes,
    Photo,
}

impl Region {
    pub fn text(self, card: &Card) -> Option<&str> {
        Some(match self {
            Region::Name => &card.name,
            Region::Vrchat => &card.vrchat,
            Region::X => &card.x,
            Region::Friend => &card.friend,
            Region::Message => &card.message,
            Region::Environment => &card.environment,
            Region::Voice => &card.voice,
            Region::Language => &card.language,
            Region::Avatar => &card.avatar,
            Region::Likes => &card.likes,
            Region::Dislikes => &card.dislikes,
            Region::Weekday | Region::Holiday | Region::Photo => return None,
        })
    }

    pub fn text_mut(self, card: &mut Card) -> Option<&mut String> {
        Some(match self {
            Region::Name => &mut card.name,
            Region::Vrchat => &mut card.vrchat,
            Region::X => &mut card.x,
            Region::Friend => &mut card.friend,
            Region::Message => &mut card.message,
            Region::Environment => &mut card.environment,
            Region::Voice => &mut card.voice,
            Region::Language => &mut card.language,
            Region::Avatar => &mut card.avatar,
            Region::Likes => &mut card.likes,
            Region::Dislikes => &mut card.dislikes,
            Region::Weekday | Region::Holiday | Region::Photo => return None,
        })
    }

    pub fn max_length(self) -> usize {
        match self {
            Region::Message => 200,
            Region::Likes | Region::Dislikes => 120,
            _ => 64,
        }
    }

    pub fn label(self, s: &Strings) -> &'static str {
        match self {
            Region::Name => s.field_name,
            Region::Vrchat => s.field_vrchat,
            Region::X => s.field_x,
            Region::Friend => s.card_friend,
            Region::Message => s.field_message,
            Region::Environment => s.card_env,
            Region::Voice => s.card_voice,
            Region::Language => s.card_language,
            Region::Avatar => s.card_avatar,
            Region::Weekday => s.card_weekday,
            Region::Holiday => s.card_holiday,
            Region::Likes => s.card_likes,
            Region::Dislikes => s.card_dislikes,
            Region::Photo => s.field_photo,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub region: Region,
    pub area: Rect,
    pub text: Rect,
    pub size: f32,
}

pub fn em(text: &str) -> f32 {
    text.chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | ' ' => 0.34,
            'm' | 'w' | 'M' | 'W' | '@' => 0.94,
            c if c.is_ascii_uppercase() => 0.72,
            c if u32::from(c) < 0x2e80 => 0.62,
            _ => 1.0,
        })
        .sum()
}

pub fn name_size(name: &str, width: f32) -> f32 {
    let em = em(name);
    NAME_SIZES.into_iter().find(|size| em * size <= width).unwrap_or(NAME_SIZES[NAME_SIZES.len() - 1])
}

pub fn photo_x(side: Side) -> f32 {
    if side == Side::Left { LEFT } else { RIGHT - PHOTO_WIDTH as f32 }
}

pub fn column_x(side: Side) -> f32 {
    if side == Side::Left { RIGHT - COLUMN_WIDTH } else { LEFT }
}

fn slot(region: Region, area: Rect, text: Rect, size: f32) -> Slot {
    Slot { region, area, text, size }
}

pub fn layout(card: &Card, editor: bool) -> Vec<Slot> {
    let shown = |region: Region| editor || region.text(card).is_some_and(|text| !text.trim().is_empty());
    let mut slots = Vec::new();

    let friend = shown(Region::Friend).then(|| {
        let text = if card.friend.trim().is_empty() { 8.0 } else { em(card.friend.trim()) };
        let width = (text * FRIEND_SIZE * 1.04 + LABEL_PADDING * 2.0).clamp(LABEL_MIN, LABEL_MAX).round();
        let x = RIGHT - width;
        let area = Rect::new(x, 128.0, width, 34.0 + LABEL_HEIGHT);
        let text = Rect::new(x + LABEL_PADDING, 162.0, width - LABEL_PADDING * 2.0, LABEL_HEIGHT);
        slot(Region::Friend, area, text, FRIEND_SIZE)
    });
    if shown(Region::Name) {
        let width = friend.map_or(RIGHT, |friend| friend.area.x - 32.0) - LEFT;
        let area = Rect::new(LEFT, 200.0, width, 108.0);
        slots.push(slot(Region::Name, area, area, name_size(card.name.trim(), width)));
    }
    let mut x = LEFT;
    for (region, width) in [(Region::Vrchat, 560.0), (Region::X, 480.0)] {
        if shown(region) {
            let area = Rect::new(x, 314.0, width - 24.0, 44.0);
            slots.push(slot(region, area, area, ID_SIZE));
            x += width;
        }
    }
    slots.extend(friend);

    let left = column_x(card.side);
    let mut y = TOP;
    if shown(Region::Message) {
        let area = Rect::new(left, y, COLUMN_WIDTH, MESSAGE_LINE * 2.0);
        let text = Rect::new(left + INDENT, y, COLUMN_WIDTH - INDENT, MESSAGE_LINE * 2.0);
        slots.push(slot(Region::Message, area, text, MESSAGE_SIZE));
        y += MESSAGE_LINE * 2.0 + 24.0;
    }

    let cells = [Region::Environment, Region::Voice, Region::Language, Region::Avatar];
    let cells: Vec<Region> = cells.into_iter().filter(|&region| shown(region)).collect();
    let cell = (COLUMN_WIDTH - 24.0) / 2.0;
    for (index, &region) in cells.iter().enumerate() {
        let x = left + (index % 2) as f32 * (cell + 24.0);
        let top = y + (index / 2) as f32 * 88.0;
        let area = Rect::new(x, top, cell, 72.0);
        let text = Rect::new(x + INDENT, top + 30.0, cell - INDENT, 42.0);
        slots.push(slot(region, area, text, VALUE_SIZE));
    }
    let rows = cells.len().div_ceil(2) as f32;
    if rows > 0.0 {
        y += rows * 88.0 - 16.0 + 24.0;
    }

    let mut hours = false;
    for (region, value) in [(Region::Weekday, card.weekday), (Region::Holiday, card.holiday)] {
        if editor || value.is_some() {
            let area = Rect::new(left, y, COLUMN_WIDTH, HOURS_ROW);
            let text = Rect::new(left + HOUR_TEXT_X, y, COLUMN_WIDTH - HOUR_TEXT_X, HOURS_ROW);
            slots.push(slot(region, area, text, HOUR_TEXT_SIZE));
            y += HOURS_ROW;
            hours = true;
        }
    }
    if hours {
        y += AXIS_HEIGHT + 20.0;
    }

    for region in [Region::Likes, Region::Dislikes] {
        if shown(region) {
            let area = Rect::new(left, y, COLUMN_WIDTH, 72.0);
            let text = Rect::new(left + INDENT, y + 30.0, COLUMN_WIDTH - INDENT, 42.0);
            slots.push(slot(region, area, text, VALUE_SIZE));
            y += 86.0;
        }
    }

    let area = Rect::new(photo_x(card.side), TOP, PHOTO_WIDTH as f32, PHOTO_HEIGHT as f32);
    slots.push(slot(Region::Photo, area, area, 0.0));
    slots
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::tests::sample;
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
        assert_eq!(name_size("しらたま", 1000.0), 98.0);
        assert_eq!(name_size(&"あ".repeat(12), 1000.0), 82.0);
        assert_eq!(name_size(&"あ".repeat(40), 1000.0), 56.0);
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    }

    #[test]
    fn 編集できる範囲は枠の内側で重ならない() {
        let full = sample(Palette::Aurora, Mode::Light, Side::Left);
        let long = Card {
            name: "あ".repeat(64),
            friend: "あ".repeat(64),
            ..full.clone()
        };
        let sparse = Card { friend: String::new(), voice: String::new(), weekday: None, ..full.clone() };
        for card in [full, long, sparse, Card::default()] {
            for side in [Side::Left, Side::Right] {
                for editor in [false, true] {
                    let card = Card { side, ..card.clone() };
                    let slots = layout(&card, editor);
                    for (index, slot) in slots.iter().enumerate() {
                        let a = slot.area;
                        let region = slot.region;
                        assert!(a.x >= LEFT && a.right() <= RIGHT && a.y >= 120.0 && a.bottom() <= 960.0, "{region:?} {a:?}");
                        assert!(a.w > 0.0 && a.h > 0.0);
                        for other in &slots[index + 1..] {
                            assert!(!overlap(a, other.area), "{region:?} {:?}", other.region);
                        }
                    }
                    if editor {
                        assert_eq!(slots.len(), 14);
                    }
                }
            }
        }
    }

    #[test]
    fn 空の項目は詰めて受け取る名刺に隙間を残さない() {
        let mut card = sample(Palette::Aurora, Mode::Light, Side::Left);
        card.message.clear();
        card.environment.clear();
        card.vrchat.clear();
        let slots = layout(&card, false);
        let find = |region| slots.iter().find(|slot| slot.region == region).map(|slot| slot.area);
        assert!(find(Region::Message).is_none() && find(Region::Environment).is_none() && find(Region::Vrchat).is_none());
        assert_eq!(find(Region::X).unwrap().x, LEFT);
        let voice = find(Region::Voice).unwrap();
        assert_eq!((voice.x, voice.y), (column_x(Side::Left), TOP));
        assert_eq!(layout(&Card::default(), false).iter().map(|slot| slot.region).collect::<Vec<_>>(), [Region::Photo]);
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
        for palette in [Palette::Sakura, Palette::Aurora, Palette::Midnight] {
            for mode in [Mode::Light, Mode::Dark] {
                let t = tone(palette, mode);
                for text in [t.ink, t.secondary, t.placeholder] {
                    assert!(ratio(text, t.ground) >= 4.5, "{palette:?} {mode:?} {text:06x}");
                }
                assert!(ratio(t.secondary, t.empty) >= 4.5, "{palette:?} {mode:?} 写真の案内");
                for fill in [t.bright, t.deep] {
                    assert!(ratio(t.badge_ink, fill) >= 4.5, "{palette:?} {mode:?} 札 {fill:06x}");
                }
                assert!(ratio(t.icon_line, t.ground) >= 3.0, "{palette:?} {mode:?} アイコン");
            }
        }
    }
}
