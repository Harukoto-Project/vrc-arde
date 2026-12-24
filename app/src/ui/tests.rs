use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use cpui::{Context, Key, Offscreen};
use cpui_desktop::Acquired;

use super::*;
use crate::api::Profile;
use crate::card::tests::sample;
use crate::config::{Mode, Palette, Side};

fn arde(card: Card) -> Arde {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let id = format!("arde-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let Ok(Acquired::Held(instance)) = SingleInstance::acquire(&id) else { panic!("テスト用の起動ができません") };
    let config = Config { card, language: "ja".into(), ..Config::default() };
    let mut arde = Arde::new(config, std::env::temp_dir().join(format!("{id}.json")), None, instance);
    arde.page = Page::Profile;
    arde
}

struct Screen {
    app: Arde,
    context: Context,
    target: Offscreen,
}

impl Screen {
    fn new(app: Arde, (width, height): (f32, f32), base: Theme) -> Screen {
        let target = Offscreen::with_fonts(width, height, 1.0, &fonts(Lang::Ja)).unwrap();
        let mut context = Context::new(theme(base));
        context.set_locale(Lang::Ja.locale());
        let mut screen = Screen { app, context, target };
        screen.settle();
        screen
    }

    fn frame(&mut self) {
        self.context.frame(&mut self.target, &mut self.app);
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame();
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        self.frame();
        self.frame();
    }

    fn find(&self, label: &str) -> (f32, f32) {
        let tree = self.context.accessibility();
        let node = tree.nodes.iter().find(|(_, node)| node.label() == Some(label));
        let bounds = node.and_then(|(_, node)| node.bounds()).unwrap_or_else(|| panic!("{label} がありません"));
        (((bounds.x0 + bounds.x1) / 2.0) as f32, ((bounds.y0 + bounds.y1) / 2.0) as f32)
    }

    fn click(&mut self, at: (f32, f32)) {
        self.context.input.pointer = Some(at);
        self.frame();
        (self.context.input.pressed, self.context.input.down) = (true, true);
        self.frame();
        (self.context.input.released, self.context.input.down) = (true, false);
        self.frame();
        self.settle();
    }

    fn press(&mut self, key: Key) {
        self.context.input.push_key(key);
        self.frame();
        self.settle();
    }

    fn save(&self, path: &Path) {
        let snapshot = self.target.snapshot();
        let rgb: Vec<u8> = snapshot.pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        image::save_buffer(path, &rgb, snapshot.width, snapshot.height, image::ExtendedColorType::Rgb8).unwrap();
    }
}

#[test]
fn 拡大表示を開いて閉じる() {
    let s = Lang::Ja.strings();
    let card = sample(Palette::Cyan, Mode::Light, Side::Left);
    let mut screen = Screen::new(arde(card), (1360.0, 800.0), Theme::light());
    let preview = screen.find(s.open_card);

    screen.click(preview);
    assert_eq!(screen.app.popout, Some(Subject::Draft));
    let pixels = &screen.target.snapshot().pixels;
    assert!([0, 1359, 799 * 1360, 800 * 1360 - 1].iter().all(|&at| pixels[at] & 0x00e0_e0e0 == 0), "背景が窓全体を覆う");
    screen.press(Key::Escape);
    assert_eq!(screen.app.popout, None);

    screen.click(preview);
    screen.click((12.0, 400.0));
    assert_eq!(screen.app.popout, None);

    screen.click(preview);
    screen.click((680.0, 420.0));
    assert_eq!(screen.app.popout, Some(Subject::Draft));
    screen.click(screen.find(s.close));
    assert_eq!(screen.app.popout, None);
}

#[test]
fn キーボードで拡大表示を開ける() {
    let card = sample(Palette::Cyan, Mode::Light, Side::Left);
    let mut screen = Screen::new(arde(card), (1360.0, 800.0), Theme::light());
    let preview = screen.find(Lang::Ja.strings().open_card);
    screen.click(preview);
    screen.press(Key::Escape);
    screen.press(Key::Enter);
    assert_eq!(screen.app.popout, Some(Subject::Draft));
}

fn photo(shade: u8) -> Photo {
    let bitmap = Bitmap::from_rgba(1, 1, vec![shade, shade, shade, 255]).unwrap();
    Photo { jpeg: vec![shade].into(), bitmap }
}

#[test]
fn 送れなかった写真は次の保存まで残す() {
    let card = sample(Palette::Cyan, Mode::Light, Side::Left);
    let mut app = arde(card.clone());
    let change = PhotoChange::Set(photo(1));
    app.photo_change = Some(change.clone());
    let failed = Some((change.clone(), Err(Error::Api("photo_unavailable".into()))));
    app.handle(Message::Saved(Box::new(card.clone()), Ok(()), failed));
    assert!(app.photo_change.is_some() && app.photo.is_none());
    assert!(matches!(app.toasts.pop(), Some(Toast::Error(text)) if text.contains(Lang::Ja.strings().err_photo_unavailable)));

    app.handle(Message::Saved(Box::new(card), Ok(()), Some((change, Ok(())))));
    assert!(app.photo_change.is_none() && app.photo.is_some());
}

#[test]
fn 古い返事は捨てる() {
    let mut app = arde(Card::default());
    app.photo_epoch = 1;
    app.handle(Message::OwnPhoto(0, Some(photo(1).bitmap)));
    assert!(app.photo.is_none());

    app.picks = 2;
    app.handle(Message::Picked(1, Ok(photo(1))));
    assert!(app.photo_change.is_none());

    app.received.insert(7, ReceivedPhoto { key: "new".into(), bitmap: None });
    app.handle(Message::ReceivedPhoto(7, "old".into(), Some(photo(1).bitmap)));
    assert!(app.received[&7].bitmap.is_none());
}

fn sample_photo() -> Bitmap {
    let (width, height) = (768u32, 1080u32);
    let rgba = (0..width * height).flat_map(|index| {
        let (x, y) = ((index % width) as f32, (index / width) as f32);
        let head = (x - 384.0).hypot(y - 430.0) < 200.0;
        let body = y > 640.0 && (x - 384.0).abs() < (y - 640.0) * 0.6 + 120.0;
        let sky = [(60.0 + y / 8.0) as u8, (90.0 + x / 8.0) as u8, 160, 255];
        if head { [236, 200, 180, 255] } else if body { [52, 60, 92, 255] } else { sky }
    });
    Bitmap::from_rgba(width, height, rgba.collect::<Vec<u8>>()).unwrap()
}

#[test]
#[ignore = "画面の確認用: ARDE_SHOTS=<フォルダ> cargo test -- --ignored 画面を書き出す"]
fn 画面を書き出す() {
    let Some(folder) = std::env::var_os("ARDE_SHOTS").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&folder).unwrap();
    let mut renderer = card::Renderer::new();
    let photo = sample_photo();
    for (name, palette) in
        [("cyan", Palette::Cyan), ("coral", Palette::Coral), ("mint", Palette::Mint), ("lilac", Palette::Lilac)]
    {
        for (mode_name, mode) in [("light", Mode::Light), ("dark", Mode::Dark)] {
            for (side_name, side) in [("left", Side::Left), ("right", Side::Right)] {
                let shown = (side == Side::Left).then_some(&photo);
                let bitmap = renderer.bitmap(&sample(palette, mode, side), shown, Lang::Ja);
                export::write_png(&bitmap, &folder.join(format!("card-{name}-{mode_name}-{side_name}.png"))).unwrap();
            }
        }
    }
    let long = Card {
        name: "とてもとてもとてもとてもとてもとても長い名前のしらたま".into(),
        message: "ひとこと".repeat(50),
        friend: "話してから歓迎".repeat(8),
        language: String::new(),
        weekday: None,
        holiday: Some(crate::config::Hours { start: 5, end: 5 }),
        ..sample(Palette::Mint, Mode::Light, Side::Left)
    };
    export::write_png(&renderer.bitmap(&long, None, Lang::Ja), &folder.join("card-long.png")).unwrap();
    let english = sample(Palette::Coral, Mode::Dark, Side::Right);
    export::write_png(&renderer.bitmap(&english, Some(&photo), Lang::En), &folder.join("card-en.png")).unwrap();

    let card = Card { links: vec!["https://example.com/shiratama".into()], ..sample(Palette::Cyan, Mode::Light, Side::Left) };
    let shot = |name: &str, size: (f32, f32), base: Theme, page: Page| {
        let mut app = arde(card.clone());
        app.page = page;
        app.photo = Some(photo.clone());
        let received = Profile { card: card.clone(), vrc_name: "しらたま".into(), photo: None };
        app.cards = vec![Encounter { id: 1, at: "2026-12-24 10:00:00".into(), card: received }];
        app.selected = Some(1);
        let screen = Screen::new(app, size, base);
        screen.save(&folder.join(format!("{name}.png")));
        screen
    };
    shot("profile-light", (1360.0, 800.0), Theme::light(), Page::Profile);
    shot("profile-dark", (1360.0, 800.0), Theme::dark(), Page::Profile);
    shot("profile-narrow", (960.0, 600.0), Theme::light(), Page::Profile);
    shot("profile-form", (1360.0, 2000.0), Theme::light(), Page::Profile);
    shot("home-light", (1360.0, 800.0), Theme::light(), Page::Home);
    shot("home-narrow-dark", (960.0, 600.0), Theme::dark(), Page::Home);
    shot("book-light", (1360.0, 800.0), Theme::light(), Page::Book);
    shot("settings-light", (1360.0, 800.0), Theme::light(), Page::Settings);
    let mut screen = shot("popout-before", (1360.0, 800.0), Theme::light(), Page::Profile);
    let preview = screen.find(Lang::Ja.strings().open_card);
    screen.click(preview);
    screen.save(&folder.join("popout.png"));
}
