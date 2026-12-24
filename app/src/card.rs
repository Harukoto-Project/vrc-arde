mod design;
mod paint;

use std::sync::Arc;

use cpui::{App, Bitmap, Context, FontSet, Frame, Offscreen, Rect, TextAntialias, Theme, Ui};

pub use design::{HEIGHT, WIDTH};

use crate::config::{Card, Side};
use crate::i18n::{Lang, Strings};
use crate::photo;

const KEPT: usize = 3;

struct Drawn {
    card: Card,
    photo: Option<Bitmap>,
    lang: Lang,
    bitmap: Bitmap,
}

struct Fitted {
    source: Bitmap,
    side: Side,
    rgba: Arc<[u8]>,
}

pub struct Renderer {
    context: Context,
    target: Option<(Lang, Offscreen)>,
    fitted: Option<Fitted>,
    drawn: Vec<Drawn>,
}

fn same(a: Option<&Bitmap>, b: Option<&Bitmap>) -> bool {
    a.map(|bitmap| bitmap.rgba().as_ptr()) == b.map(|bitmap| bitmap.rgba().as_ptr())
}

fn fonts(lang: Lang) -> FontSet {
    let mut fonts = FontSet::default();
    fonts.ui = lang.card_fonts();
    fonts.cjk_language = Some(lang.tag().to_owned());
    fonts
}

fn fit_photo(source: &Bitmap, side: Side) -> Vec<u8> {
    let (width, height) = (design::PHOTO_WIDTH, HEIGHT);
    let mut rgba = photo::cover(source, width, height);
    let slope = (width as f32 - design::PHOTO_BOTTOM) / height as f32;
    for (y, row) in rgba.chunks_exact_mut(width as usize * 4).enumerate() {
        let edge = width as f32 - slope * (y as f32 + 0.5);
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let from_outer = if side == Side::Left { x } else { width as usize - 1 - x };
            let coverage = (edge - from_outer as f32).clamp(0.0, 1.0);
            pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
        }
    }
    rgba
}

struct Scene {
    card: Card,
    photo: Option<Arc<[u8]>>,
    strings: &'static Strings,
}

impl App for Scene {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.custom_area(0, WIDTH as f32, HEIGHT as f32).opaque();
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, _rect: Rect) {
        paint::paint(frame, &self.card, self.photo.as_deref(), self.strings);
    }
}

impl Renderer {
    pub fn new() -> Renderer {
        let mut context = Context::new(Theme::light());
        context.set_text_antialias(TextAntialias::Grayscale);
        Renderer { context, target: None, fitted: None, drawn: Vec::new() }
    }

    pub fn bitmap(&mut self, card: &Card, photo: Option<&Bitmap>, lang: Lang) -> Bitmap {
        let found = self.drawn.iter().position(|d| d.card == *card && d.lang == lang && same(d.photo.as_ref(), photo));
        let drawn = match found {
            Some(index) => self.drawn.remove(index),
            None => Drawn { card: card.clone(), photo: photo.cloned(), lang, bitmap: self.draw(card, photo, lang) },
        };
        let bitmap = drawn.bitmap.clone();
        self.drawn.insert(0, drawn);
        self.drawn.truncate(KEPT);
        bitmap
    }

    fn draw(&mut self, card: &Card, photo: Option<&Bitmap>, lang: Lang) -> Bitmap {
        if self.target.as_ref().is_none_or(|(drawn, _)| *drawn != lang) {
            let target = Offscreen::with_fonts(WIDTH as f32, HEIGHT as f32, 1.0, &fonts(lang));
            self.target = Some((lang, target.expect("文字を描くフォントがありません")));
        }
        if let Some(source) = photo {
            let reusable = self.fitted.as_ref().is_some_and(|f| f.side == card.side && same(Some(&f.source), photo));
            if !reusable {
                self.fitted = Some(Fitted { source: source.clone(), side: card.side, rgba: fit_photo(source, card.side).into() });
            }
        }
        let photo = photo.and(self.fitted.as_ref()).map(|fitted| fitted.rgba.clone());
        let (_, target) = self.target.as_mut().expect("直前に作った");
        target.invalidate();
        self.context.frame(target, &mut Scene { card: card.clone(), photo, strings: lang.strings() });
        let pixels = &target.snapshot().pixels;
        let rgba: Vec<u8> = pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        Bitmap::from_rgba(WIDTH, HEIGHT, rgba).expect("1920×1080")
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::config::{Hours, Mode, Palette};

    const PALETTES: [Palette; 4] = [Palette::Cyan, Palette::Coral, Palette::Mint, Palette::Lilac];

    pub fn sample(palette: Palette, mode: Mode, side: Side) -> Card {
        Card {
            id: "shiratama".into(),
            name: "しらたま".into(),
            message: "夜にワールドを巡って、写真を撮っています。".into(),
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
        [16, 8, 0].into_iter().all(|shift| ((a >> shift) & 0xff).abs_diff((b >> shift) & 0xff) <= 4)
    }

    fn red() -> Bitmap {
        Bitmap::from_rgba(96, 135, [255, 0, 0, 255].repeat(96 * 135)).unwrap()
    }

    #[test]
    fn 全配色と明るさと左右で地と帯と写真が正しい位置にある() {
        let mut renderer = Renderer::new();
        let photo = red();
        for palette in PALETTES {
            for mode in [Mode::Light, Mode::Dark] {
                let tone = design::tone(palette, mode);
                for side in [Side::Left, Side::Right] {
                    let card = sample(palette, mode, side);
                    let at = |x: u32| if side == Side::Left { x } else { WIDTH - 1 - x };
                    let ground_x = if side == Side::Left { 1000 } else { 40 };
                    let empty = renderer.bitmap(&card, None, Lang::Ja);
                    assert_eq!(empty.size(), (1920, 1080));
                    assert!(near(pixel(&empty, ground_x, 20), tone.ground));
                    assert!(near(pixel(&empty, at(756), 2), tone.primary));
                    assert!(near(pixel(&empty, at(660), 1077), tone.secondary));
                    assert!(!near(pixel(&empty, at(100), 100), tone.ground));
                    let filled = renderer.bitmap(&card, Some(&photo), Lang::Ja);
                    assert!(near(pixel(&filled, at(100), 100), 0xff0000));
                    assert!(near(pixel(&filled, at(640), 1070), 0xff0000));
                    assert!(near(pixel(&filled, at(730), 540), tone.ground));
                    assert!(near(pixel(&filled, at(708), 540), design::mix(tone.primary, tone.secondary, 0.5)));
                }
            }
        }
    }

    #[test]
    fn 時間帯がどちらもなければ目盛りも出さない() {
        let mut renderer = Renderer::new();
        let tone = design::tone(Palette::Cyan, Mode::Light);
        let mut card = sample(Palette::Cyan, Mode::Light, Side::Left);
        let inked = |bitmap: &Bitmap| (1075..1520).any(|x| (808..848).any(|y| !near(pixel(bitmap, x, y), tone.ground)));
        assert!(inked(&renderer.bitmap(&card, None, Lang::Ja)));
        card.weekday = None;
        assert!(inked(&renderer.bitmap(&card, None, Lang::Ja)));
        card.holiday = None;
        assert!(!inked(&renderer.bitmap(&card, None, Lang::Ja)));
    }

    #[test]
    fn 内容と写真と言語が同じなら描き直さない() {
        let mut renderer = Renderer::new();
        let mut card = sample(Palette::Cyan, Mode::Light, Side::Left);
        let photo = red();
        let first = renderer.bitmap(&card, Some(&photo), Lang::Ja);
        assert!(same(Some(&first), Some(&renderer.bitmap(&card, Some(&photo), Lang::Ja))));
        assert!(!same(Some(&first), Some(&renderer.bitmap(&card, None, Lang::Ja))));
        assert!(!same(Some(&first), Some(&renderer.bitmap(&card, Some(&photo), Lang::En))));
        card.name.push('!');
        assert!(!same(Some(&first), Some(&renderer.bitmap(&card, Some(&photo), Lang::Ja))));
    }

    struct Widths(Vec<(Lang, &'static str, f32)>);

    impl App for Widths {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.custom_area(0, 100, 100);
        }

        fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, _rect: Rect) {
            let font = cpui::Font::ui(design::QUIET).bold();
            for (_, label, width) in &mut self.0 {
                *width = frame.measure(font, label);
            }
        }
    }

    #[test]
    fn 項目名はどの言語でも232pxに収まる() {
        for lang in Lang::ALL {
            let s = lang.strings();
            let labels = [
                s.card_env, s.card_voice, s.card_language, s.card_friend, s.card_avatar, s.card_weekday, s.card_holiday,
                s.card_likes, s.card_dislikes,
            ];
            let mut widths = Widths(labels.map(|label| (lang, label, 0.0)).to_vec());
            let mut target = Offscreen::with_fonts(100.0, 100.0, 1.0, &fonts(lang)).unwrap();
            Context::new(Theme::light()).frame(&mut target, &mut widths);
            for (lang, label, width) in widths.0 {
                assert!(width > 0.0 && width <= design::LABEL_WIDTH, "{lang:?} {label} {width}");
            }
        }
    }

    #[test]
    #[ignore = "描き直しの時間を測る: cargo test --release -- --ignored --nocapture 描き直し"]
    fn 描き直しの時間() {
        let mut renderer = Renderer::new();
        let photo = Bitmap::from_rgba(1152, 1620, [90, 120, 150, 255].repeat(1152 * 1620)).unwrap();
        let mut card = sample(Palette::Cyan, Mode::Light, Side::Left);
        let mut time = |label: &str, card: &Card| {
            let start = std::time::Instant::now();
            renderer.bitmap(card, Some(&photo), Lang::Ja);
            println!("{label}: {:?}", start.elapsed());
        };
        time("初回(フォントと写真の準備)", &card);
        for index in 0..5 {
            card.message.push('。');
            time(&format!("文字の変更 {index}"), &card);
        }
        card.side = Side::Right;
        time("写真の左右の変更", &card);
    }
}
