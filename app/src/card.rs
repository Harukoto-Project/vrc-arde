mod art;
pub mod design;
mod paint;

use std::sync::Arc;

use cpui::{App, Bitmap, Context, FontSet, Frame, Offscreen, Rect, TextAntialias, Theme, Ui};

pub use design::{HEIGHT, WIDTH};

use crate::config::Card;
use crate::i18n::Lang;
use crate::photo::{self, Shot};

const KEPT: usize = 4;

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Look {
    pub editor: bool,
    pub draft: bool,
}

#[derive(PartialEq)]
struct Key {
    card: Card,
    lang: Lang,
    editor: bool,
    photo: bool,
}

struct Base {
    key: Key,
    bitmap: Bitmap,
}

struct Sample {
    shot: Shot,
    draft: bool,
    rgb: Arc<[u8]>,
}

struct Composed {
    base: Bitmap,
    shot: Shot,
    draft: bool,
    bitmap: Bitmap,
}

pub struct Renderer {
    context: Context,
    target: Option<(Lang, Offscreen)>,
    art: art::Art,
    bases: Vec<Base>,
    samples: Vec<Sample>,
    composed: Vec<Composed>,
}

fn same(a: &Bitmap, b: &Bitmap) -> bool {
    a.rgba().as_ptr() == b.rgba().as_ptr()
}

fn recall<T>(kept: &mut Vec<T>, matches: impl Fn(&T) -> bool, make: impl FnOnce() -> T) -> &T {
    let item = match kept.iter().position(matches) {
        Some(index) => kept.remove(index),
        None => make(),
    };
    kept.insert(0, item);
    kept.truncate(KEPT);
    &kept[0]
}

fn fonts(lang: Lang) -> FontSet {
    let mut fonts = FontSet::default();
    fonts.ui = lang.card_fonts();
    fonts.cjk_language = Some(lang.tag().to_owned());
    fonts
}

fn blend(under: &mut [u8], over: [u8; 3], coverage: f32) {
    for (under, over) in under.iter_mut().zip(over) {
        *under = (f32::from(*under) + (f32::from(over) - f32::from(*under)) * coverage).round() as u8;
    }
}

fn compose(base: &Bitmap, rgb: &[u8], area: Rect, border: u32) -> Bitmap {
    let mut pixels = base.rgba().to_vec();
    let (width, height) = (design::PHOTO_WIDTH as usize, design::PHOTO_HEIGHT as usize);
    let (left, top) = (area.x as usize, area.y as usize);
    let color = [(border >> 16) as u8, (border >> 8) as u8, border as u8];
    let radius = design::PHOTO_RADIUS;
    let half = (area.w / 2.0, area.h / 2.0);
    let outer = (design::PHOTO_BORDER / 2.0).ceil() as usize + 1;
    for y in 0..height + outer * 2 {
        let py = (top + y - outer) as f32 + 0.5;
        let from_y = (py - area.y - half.1).abs() - (half.1 - radius);
        for x in 0..width + outer * 2 {
            let px = (left + x - outer) as f32 + 0.5;
            let from_x = (px - area.x - half.0).abs() - (half.0 - radius);
            let distance = from_x.max(0.0).hypot(from_y.max(0.0)) + from_x.max(from_y).min(0.0) - radius;
            let at = ((top + y - outer) * WIDTH as usize + left + x - outer) * 4;
            let pixel = &mut pixels[at..at + 3];
            let inside = (0.5 - distance).clamp(0.0, 1.0);
            if inside > 0.0 {
                let column = (x.saturating_sub(outer)).min(width - 1);
                let row = (y.saturating_sub(outer)).min(height - 1);
                let source = &rgb[(row * width + column) * 3..][..3];
                blend(pixel, [source[0], source[1], source[2]], inside);
            }
            let line = (0.5 - (distance.abs() - design::PHOTO_BORDER / 2.0)).clamp(0.0, 1.0);
            if line > 0.0 {
                blend(pixel, color, line);
            }
        }
    }
    Bitmap::from_rgba(WIDTH, HEIGHT, pixels).expect("1920×1080")
}

struct Scene {
    art: art::Art,
    sheet: paint::Sheet,
}

impl App for Scene {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.custom_area(0, WIDTH as f32, HEIGHT as f32).opaque();
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, _rect: Rect) {
        paint::paint(frame, &mut self.art, &self.sheet);
    }
}

impl Renderer {
    pub fn new() -> Renderer {
        let mut context = Context::new(Theme::light());
        context.set_text_antialias(TextAntialias::Grayscale);
        Renderer { context, target: None, art: art::Art::default(), bases: Vec::new(), samples: Vec::new(), composed: Vec::new() }
    }

    pub fn bitmap(&mut self, card: &Card, shot: Option<&Shot>, lang: Lang, look: Look) -> Bitmap {
        let key = Key { card: card.clone(), lang, editor: look.editor, photo: shot.is_some() };
        let base = self.base(key);
        let Some(shot) = shot else { return base };
        let draft = look.draft;
        let found = |c: &Composed| same(&c.base, &base) && c.shot.matches(shot) && c.draft == draft;
        if let Some(index) = self.composed.iter().position(found) {
            let kept = self.composed.remove(index);
            self.composed.insert(0, kept);
            return self.composed[0].bitmap.clone();
        }
        let rgb = recall(
            &mut self.samples,
            |s| s.shot.matches(shot) && s.draft == draft,
            || {
                let (width, height) = (design::PHOTO_WIDTH, design::PHOTO_HEIGHT);
                let sample = if draft { photo::preview } else { photo::render };
                let rgb = sample(&shot.source, shot.crop, width, height).into();
                Sample { shot: shot.clone(), draft, rgb }
            },
        )
        .rgb
        .clone();
        let tone = design::tone(card.palette, card.mode);
        let area = Rect::new(design::photo_x(card.side), design::TOP, design::PHOTO_WIDTH as f32, design::PHOTO_HEIGHT as f32);
        let bitmap = compose(&base, &rgb, area, tone.border);
        self.composed.insert(0, Composed { base, shot: shot.clone(), draft, bitmap: bitmap.clone() });
        self.composed.truncate(KEPT);
        bitmap
    }

    fn base(&mut self, key: Key) -> Bitmap {
        if let Some(index) = self.bases.iter().position(|base| base.key == key) {
            let kept = self.bases.remove(index);
            self.bases.insert(0, kept);
        } else {
            let bitmap = self.draw(&key);
            self.bases.insert(0, Base { key, bitmap });
            self.bases.truncate(KEPT);
        }
        self.bases[0].bitmap.clone()
    }

    fn draw(&mut self, key: &Key) -> Bitmap {
        let lang = key.lang;
        if self.target.as_ref().is_none_or(|(drawn, _)| *drawn != lang) {
            let target = Offscreen::with_fonts(WIDTH as f32, HEIGHT as f32, 1.0, &fonts(lang));
            self.target = Some((lang, target.expect("文字を描くフォントがありません")));
        }
        let (_, target) = self.target.as_mut().expect("直前に作った");
        target.invalidate();
        let sheet = paint::Sheet { card: key.card.clone(), strings: lang.strings(), editor: key.editor, photo: key.photo };
        let mut scene = Scene { art: std::mem::take(&mut self.art), sheet };
        self.context.frame(target, &mut scene);
        self.art = scene.art;
        let pixels = &target.snapshot().pixels;
        let rgba: Vec<u8> = pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        Bitmap::from_rgba(WIDTH, HEIGHT, rgba).expect("1920×1080")
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::config::{Hours, Mode, Palette, Side};
    use crate::photo::Crop;

    pub const PALETTES: [Palette; 3] = [Palette::Sakura, Palette::Aurora, Palette::Midnight];
    const PLAIN: Look = Look { editor: false, draft: false };

    pub fn sample(palette: Palette, mode: Mode, side: Side) -> Card {
        Card {
            id: "shiratama".into(),
            name: "しらたま".into(),
            message: "夜にワールドを巡って、写真を撮っています。気軽に声をかけてください！".into(),
            vrchat: "shiratama_sample".into(),
            x: "@shiratama_sample".into(),
            environment: "PCVR、フルトラ".into(),
            voice: "ボイスあり".into(),
            language: "日本語".into(),
            friend: "話してから歓迎".into(),
            avatar: "マヌカ、しなの".into(),
            likes: "ワールド巡り、写真、深夜の雑談".into(),
            dislikes: "大きな音、無断撮影".into(),
            weekday: Some(Hours { start: 22, end: 2 }),
            holiday: Some(Hours { start: 10, end: 16 }),
            palette,
            mode,
            side,
            links: Vec::new(),
        }
    }

    fn pixel(bitmap: &Bitmap, x: u32, y: u32) -> u32 {
        let at = ((y * WIDTH + x) * 4) as usize;
        bitmap.rgba()[at..at + 3].iter().fold(0, |color, &c| (color << 8) | u32::from(c))
    }

    fn near(a: u32, b: u32) -> bool {
        [16, 8, 0].into_iter().all(|shift| ((a >> shift) & 0xff).abs_diff((b >> shift) & 0xff) <= 24)
    }

    fn red() -> Shot {
        let source = Bitmap::from_rgba(96, 135, [255, 0, 0, 255].repeat(96 * 135)).unwrap();
        Shot { source, crop: Crop::default() }
    }

    #[test]
    fn 全配色と明るさと左右で枠と地と写真が正しい位置にある() {
        let mut renderer = Renderer::new();
        let photo = red();
        for palette in PALETTES {
            for mode in [Mode::Light, Mode::Dark] {
                let tone = design::tone(palette, mode);
                let theme = design::theme(palette);
                for side in [Side::Left, Side::Right] {
                    let card = sample(palette, mode, side);
                    let empty = renderer.bitmap(&card, None, Lang::Ja, PLAIN);
                    assert_eq!(empty.size(), (1920, 1080));
                    assert_eq!(pixel(&empty, 0, 0), theme.dark, "{palette:?} 外側");
                    assert!(near(pixel(&empty, 70, 30), theme.bright), "{palette:?} 左上の角");
                    assert!(near(pixel(&empty, 1850, 1050), theme.deep), "{palette:?} 右下の角");
                    assert!(near(pixel(&empty, 1850, 30), theme.dark), "{palette:?} 右上の角");
                    assert!(near(pixel(&empty, 60, 1050), theme.dark), "{palette:?} 左下の角");
                    assert_eq!(pixel(&empty, 60, 600), tone.ground);
                    let filled = renderer.bitmap(&card, Some(&photo), Lang::Ja, PLAIN);
                    let x = design::photo_x(side) as u32;
                    assert_eq!(pixel(&filled, x + 40, design::TOP as u32 + 40), 0xff0000);
                    assert_eq!(pixel(&filled, x + 318, 940), 0xff0000);
                    assert_eq!(pixel(&filled, x + 2, design::TOP as u32 + 2), tone.ground);
                    assert_eq!(pixel(&filled, x + 318, design::TOP as u32), tone.border);
                    assert_ne!(pixel(&empty, x + 40, design::TOP as u32 + 40), 0xff0000);
                }
            }
        }
    }

    #[test]
    fn 時間帯がどちらもなければ目盛りも出さない() {
        let mut renderer = Renderer::new();
        let tone = design::tone(Palette::Aurora, Mode::Light);
        let mut card = sample(Palette::Aurora, Mode::Light, Side::Left);
        card.likes.clear();
        card.dislikes.clear();
        let axis = design::layout(&card, false).iter().find(|slot| slot.region == design::Region::Holiday).unwrap().area;
        let inked = |bitmap: &Bitmap| {
            let (x, y) = (axis.x as u32 + 190, axis.bottom() as u32);
            (x..x + 500).any(|x| (y + 2..y + 24).any(|y| pixel(bitmap, x, y) != tone.ground))
        };
        assert!(inked(&renderer.bitmap(&card, None, Lang::Ja, PLAIN)));
        card.weekday = None;
        card.holiday = None;
        assert!(!inked(&renderer.bitmap(&card, None, Lang::Ja, PLAIN)));
    }

    #[test]
    fn 空の項目の案内は編集中だけに出る() {
        let mut renderer = Renderer::new();
        let card = Card { name: "n".into(), ..Card::default() };
        let tone = design::tone(card.palette, card.mode);
        let slot = design::layout(&card, true).into_iter().find(|slot| slot.region == design::Region::Environment).unwrap();
        let inked = |bitmap: &Bitmap| {
            let area = slot.area;
            (area.x as u32..area.right() as u32)
                .any(|x| (area.y as u32..area.bottom() as u32).any(|y| pixel(bitmap, x, y) != tone.ground))
        };
        assert!(inked(&renderer.bitmap(&card, None, Lang::Ja, Look { editor: true, draft: false })));
        assert!(!inked(&renderer.bitmap(&card, None, Lang::Ja, PLAIN)));
    }

    #[test]
    fn 内容と写真と言語が同じなら描き直さない() {
        let mut renderer = Renderer::new();
        let mut card = sample(Palette::Aurora, Mode::Light, Side::Left);
        let mut photo = red();
        let first = renderer.bitmap(&card, Some(&photo), Lang::Ja, PLAIN);
        assert!(same(&first, &renderer.bitmap(&card, Some(&photo), Lang::Ja, PLAIN)));
        assert!(!same(&first, &renderer.bitmap(&card, None, Lang::Ja, PLAIN)));
        assert!(!same(&first, &renderer.bitmap(&card, Some(&photo), Lang::En, PLAIN)));
        photo.crop.zoom = 2.0;
        assert!(!same(&first, &renderer.bitmap(&card, Some(&photo), Lang::Ja, PLAIN)));
        photo.crop.zoom = 1.0;
        card.name.push('!');
        assert!(!same(&first, &renderer.bitmap(&card, Some(&photo), Lang::Ja, PLAIN)));
    }

    struct Widths(Vec<(Lang, &'static str, f32, f32)>);

    impl App for Widths {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.custom_area(0, 100, 100);
        }

        fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, _rect: Rect) {
            let font = cpui::Font::ui(design::LABEL_SIZE).bold();
            for (_, label, width, _) in &mut self.0 {
                *width = frame.measure(font, label);
            }
        }
    }

    #[test]
    fn 項目名はどの言語でも欄に収まる() {
        for lang in Lang::ALL {
            let s = lang.strings();
            let cell = (design::COLUMN_WIDTH - 24.0) / 2.0 - design::INDENT;
            let hour = design::HOUR_LABEL_WIDTH;
            let labels = [
                (s.card_env, cell),
                (s.card_voice, cell),
                (s.card_language, cell),
                (s.card_friend, design::LABEL_MIN),
                (s.card_avatar, cell),
                (s.card_weekday, hour),
                (s.card_holiday, hour),
                (s.card_likes, cell),
                (s.card_dislikes, cell),
            ];
            let mut widths = Widths(labels.map(|(label, max)| (lang, label, 0.0, max)).to_vec());
            let mut target = Offscreen::with_fonts(100.0, 100.0, 1.0, &fonts(lang)).unwrap();
            Context::new(Theme::light()).frame(&mut target, &mut widths);
            for (lang, label, width, max) in widths.0 {
                assert!(width > 0.0 && width <= max, "{lang:?} {label} {width}");
            }
        }
    }

    #[test]
    #[ignore = "描き直しの時間を測る: cargo test --release -- --ignored --nocapture 描き直し"]
    fn 描き直しの時間() {
        let mut renderer = Renderer::new();
        let source = Bitmap::from_rgba(3072, 2304, [90, 120, 150, 255].repeat(3072 * 2304)).unwrap();
        let mut shot = Shot { source, crop: Crop::default() };
        let mut card = sample(Palette::Aurora, Mode::Light, Side::Left);
        let mut time = |label: &str, card: &Card, shot: &Shot, draft: bool| {
            let start = std::time::Instant::now();
            renderer.bitmap(card, Some(shot), Lang::Ja, Look { editor: true, draft });
            println!("{label}: {:?}", start.elapsed());
        };
        time("初回(フォントとSVGと写真の準備)", &card, &shot, false);
        for index in 0..5 {
            card.message.push('。');
            time(&format!("文字の変更 {index}"), &card, &shot, false);
        }
        for index in 1..6 {
            shot.crop.zoom = 1.0 + index as f32 * 0.1;
            time(&format!("ドラッグ中 {index}"), &card, &shot, true);
        }
        time("離した後の高品質", &card, &shot, false);
        card.palette = Palette::Sakura;
        time("配色の初回", &card, &shot, false);
        let start = std::time::Instant::now();
        crate::photo::encode(&shot).unwrap();
        println!("JPEGの作成: {:?}", start.elapsed());
    }
}
