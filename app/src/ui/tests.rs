use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use cpui::{Context, Key, Offscreen};
use cpui_desktop::Acquired;

use super::*;
use crate::api::Profile;
use crate::card::design::{self, Region};
use crate::card::tests::{PALETTES, sample};
use crate::config::{Hours, Mode, Palette, Side};
use crate::photo::Crop;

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
    dialog: Option<cpui::Id>,
}

impl Screen {
    fn new(app: Arde, (width, height): (f32, f32), base: Theme) -> Screen {
        let target = Offscreen::with_fonts(width, height, 1.0, &fonts(Lang::Ja)).unwrap();
        let mut context = Context::new(theme(base));
        context.set_locale(Lang::Ja.locale());
        let mut screen = Screen { app, context, target, dialog: None };
        screen.settle();
        screen
    }

    fn frame(&mut self) {
        let output = self.context.frame(&mut self.target, &mut self.app);
        if let Some((id, _)) = output.file_dialog {
            self.dialog = Some(id);
        }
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

    fn top(&self, label: &str) -> f32 {
        let tree = self.context.accessibility();
        let node = tree.nodes.iter().find(|(_, node)| node.label() == Some(label));
        node.and_then(|(_, node)| node.bounds()).unwrap_or_else(|| panic!("{label} がありません")).y0 as f32
    }

    fn focus(&mut self, label: &str) {
        for _ in 0..60 {
            let tree = self.context.accessibility();
            if tree.nodes.iter().any(|(id, node)| *id == tree.focus && node.label() == Some(label)) {
                return;
            }
            self.context.input.push_key(Key::Tab);
            self.frame();
            self.frame();
        }
        panic!("{label} にフォーカスできません");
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

    fn type_text(&mut self, text: &str) {
        self.context.input.text.push_str(text);
        self.frame();
        self.settle();
    }

    fn drag(&mut self, from: (f32, f32), by: (f32, f32)) {
        self.context.input.pointer = Some(from);
        self.frame();
        (self.context.input.pressed, self.context.input.down) = (true, true);
        self.frame();
        self.context.input.pointer = Some((from.0 + by.0, from.1 + by.1));
        self.frame();
        self.frame();
        (self.context.input.released, self.context.input.down) = (true, false);
        self.frame();
        self.settle();
    }

    fn wheel(&mut self, at: (f32, f32), delta: f32) {
        self.context.input.pointer = Some(at);
        self.settle();
        self.context.input.scroll = delta;
        self.frame();
        self.settle();
    }

    fn editing(&self) -> Option<Region> {
        self.app.editor.editing.as_ref().map(|editing| editing.region)
    }

    fn crop(&self) -> Crop {
        self.app.draft_photo().unwrap().crop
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

fn profile(card: Card) -> Screen {
    Screen::new(arde(card), (1360.0, 800.0), Theme::light())
}

fn full() -> Card {
    sample(Palette::Aurora, Mode::Light, Side::Left)
}

#[test]
fn プロフィールではボタンで拡大表示を開いて閉じる() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    let button = screen.find(s.open_card);

    screen.click(button);
    assert_eq!(screen.app.popout, Some(Subject::Draft));
    let pixels = &screen.target.snapshot().pixels;
    assert!([0, 1359, 799 * 1360, 800 * 1360 - 1].iter().all(|&at| pixels[at] & 0x00e0_e0e0 == 0), "背景が窓全体を覆う");
    screen.press(Key::Escape);
    assert_eq!(screen.app.popout, None);
    screen.press(Key::Enter);
    assert_eq!(screen.app.popout, Some(Subject::Draft), "閉じたらボタンにフォーカスが戻る");

    screen.click((12.0, 400.0));
    assert_eq!(screen.app.popout, None);

    screen.click(button);
    screen.click((680.0, 420.0));
    assert_eq!(screen.app.popout, Some(Subject::Draft));
    screen.click(screen.find(s.close));
    assert_eq!(screen.app.popout, None);
}

#[test]
fn プロフィールの名刺を押しても拡大しない() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    screen.click(screen.find(s.field_message));
    assert_eq!((screen.app.popout, screen.editing()), (None, Some(Region::Message)));
}

#[test]
fn ホームでは名刺を押すと拡大表示が開く() {
    let mut app = arde(full());
    app.page = Page::Home;
    let mut screen = Screen::new(app, (1360.0, 800.0), Theme::light());
    let preview = screen.find(Lang::Ja.strings().open_card);
    screen.click(preview);
    assert_eq!(screen.app.popout, Some(Subject::Saved));
    screen.press(Key::Escape);
    assert_eq!(screen.app.popout, None);
    screen.press(Key::Enter);
    assert_eq!(screen.app.popout, Some(Subject::Saved));
}

#[test]
fn 名刺の文字を押して打ってenterで決める() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    screen.click(screen.find(s.field_name));
    assert_eq!(screen.editing(), Some(Region::Name));
    screen.type_text("たろう");
    assert_eq!(screen.app.form.name, "しらたまたろう");
    screen.press(Key::Enter);
    assert_eq!((screen.editing(), screen.app.form.name.as_str()), (None, "しらたまたろう"));
}

#[test]
fn escで編集前の値に戻して他は何も起きない() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    screen.click(screen.find(s.card_env));
    screen.type_text("!");
    assert_eq!(screen.app.form.environment, "PCVR、フルトラ!");
    screen.press(Key::Escape);
    assert_eq!((screen.editing(), screen.app.form.environment.as_str()), (None, "PCVR、フルトラ"));
    assert_eq!(screen.app.popout, None);
    screen.press(Key::Enter);
    assert_eq!(screen.editing(), Some(Region::Environment), "名刺の同じ場所にフォーカスが戻る");
}

#[test]
fn tabで次と前の項目へ移り他を押すと決まる() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    screen.click(screen.find(s.card_env));
    screen.type_text("1");
    screen.press(Key::Tab);
    assert_eq!(screen.editing(), Some(Region::Voice));
    screen.type_text("2");
    screen.context.input.shift = true;
    screen.press(Key::Tab);
    screen.context.input.shift = false;
    assert_eq!(screen.editing(), Some(Region::Environment));
    screen.type_text("3");
    assert_eq!(screen.app.form.environment, "PCVR、フルトラ13");
    assert_eq!(screen.app.form.voice, "ボイスあり2");
    screen.click((230.0, 40.0));
    assert_eq!(screen.editing(), None);
    screen.type_text("x");
    assert_eq!(screen.app.form.environment, "PCVR、フルトラ13");

    screen.click(screen.find(s.card_env));
    screen.click(screen.find(s.card_likes));
    assert_eq!(screen.editing(), Some(Region::Likes));
}

#[test]
fn ひとことは改行せず上限を超えない() {
    let s = Lang::Ja.strings();
    let mut screen = profile(Card { message: String::new(), ..full() });
    screen.click(screen.find(s.field_message));
    screen.type_text(&"あ".repeat(300));
    assert_eq!(screen.app.form.message.chars().count(), 200);
    screen.press(Key::Enter);
    assert_eq!(screen.editing(), None);
    assert!(!screen.app.form.message.contains('\n'));
}

#[test]
fn 変換中のenterとescは編集を終わらせない() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    screen.click(screen.find(s.field_name));
    screen.context.input.preedit = "たろう".into();
    screen.settle();
    for key in [Key::Enter, Key::Escape, Key::Tab] {
        screen.press(key);
        assert_eq!(screen.editing(), Some(Region::Name), "{key:?}");
    }
    assert_eq!(screen.app.form.name, "しらたま");
    screen.context.input.preedit.clear();
    screen.type_text("太郎");
    screen.press(Key::Enter);
    assert_eq!((screen.editing(), screen.app.form.name.as_str()), (None, "しらたま太郎"));
}

#[test]
fn 時間帯は名刺の上の小窓で変えてescで戻す() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    screen.click(screen.find(s.card_weekday));
    screen.press(Key::Enter);
    assert!(screen.app.editor.hours.is_some());
    let start = format!("{} {}", s.card_weekday, s.hour_start);
    screen.find(&start);
    screen.press(Key::Escape);
    assert!(screen.app.editor.hours.is_none());
    assert_eq!(screen.app.form.weekday, Some(Hours { start: 22, end: 2 }));

    let mut screen = profile(Card { weekday: None, ..full() });
    screen.click(screen.find(s.card_weekday));
    screen.press(Key::Space);
    assert_eq!(screen.app.form.weekday, Some(Hours { start: 21, end: 0 }));
    screen.press(Key::Escape);
    assert_eq!(screen.app.form.weekday, None);

    screen.press(Key::Enter);
    screen.press(Key::Space);
    screen.click((230.0, 40.0));
    assert!(screen.app.editor.hours.is_none());
    assert_eq!(screen.app.form.weekday, Some(Hours { start: 21, end: 0 }));
}

#[test]
fn tabは時間帯の小窓を通って次の項目へ移る() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    screen.click(screen.find(s.card_avatar));
    screen.press(Key::Tab);
    assert_eq!(screen.app.editor.hours.map(|(region, _)| region), Some(Region::Weekday));
    for _ in 0..3 {
        screen.press(Key::Tab);
    }
    assert_eq!(screen.app.editor.hours.map(|(region, _)| region), Some(Region::Holiday));
    for _ in 0..3 {
        screen.press(Key::Tab);
    }
    assert!(screen.app.editor.hours.is_none());
    assert_eq!(screen.editing(), Some(Region::Likes));
}

#[test]
fn キーボードだけで名刺の項目を編集できる() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    for region in design::layout(&full(), true).iter().map(|slot| slot.region) {
        screen.find(region.label(s));
    }
    screen.click(screen.find(s.field_vrchat));
    screen.press(Key::Escape);
    screen.press(Key::Tab);
    screen.press(Key::Enter);
    assert_eq!(screen.editing(), Some(Region::X));
}

fn arde_with_photo() -> Arde {
    let mut app = arde(full());
    app.photo = Some(Shot::new(sample_photo()));
    app
}

fn with_photo() -> Screen {
    Screen::new(arde_with_photo(), (1360.0, 800.0), Theme::light())
}

#[test]
fn 写真をドラッグと車輪とキーで合わせる() {
    let s = Lang::Ja.strings();
    let mut screen = with_photo();
    screen.click(screen.find(s.field_photo));
    assert!(screen.app.editor.adjust.is_some());
    let at = screen.find(s.photo_adjust);

    screen.wheel(at, -240.0);
    assert!(screen.crop().zoom > 2.5, "{:?}", screen.crop());
    assert!(screen.app.photo_change.is_some());

    let before = screen.crop();
    screen.drag(at, (30.0, 20.0));
    let after = screen.crop();
    assert!(after.x < before.x && after.y < before.y, "{before:?} {after:?}");

    screen.press(Key::Right);
    assert!(screen.crop().x < after.x);
    let zoom = screen.crop().zoom;
    screen.type_text("-");
    assert!(screen.crop().zoom < zoom);
    screen.type_text("+");
    assert!((screen.crop().zoom - zoom).abs() < 0.001);

    screen.click(screen.find(s.photo_reset));
    assert_eq!(screen.crop(), Crop::default());
    assert!(screen.app.photo_change.is_none(), "元と同じなら送り直さない");
}

#[test]
fn 写真の調整中の車輪はページを動かさない() {
    let s = Lang::Ja.strings();
    let mut screen = with_photo();
    screen.click(screen.find(s.field_photo));
    let at = screen.find(s.photo_adjust);
    screen.wheel(at, 200.0);
    assert_eq!(screen.find(s.photo_adjust), at);
    screen.click(screen.find(s.done));
    let before = screen.find(s.field_photo);
    screen.wheel(before, 200.0);
    assert!(screen.find(s.field_photo).1 < before.1, "調整していないときはページが動く");
}

#[test]
fn 写真の調整はescで取り消してenterと完了で残す() {
    let s = Lang::Ja.strings();
    let mut screen = with_photo();
    screen.click(screen.find(s.field_photo));
    let at = screen.find(s.photo_adjust);
    screen.wheel(at, -120.0);
    screen.press(Key::Escape);
    assert!(screen.app.editor.adjust.is_none() && screen.app.photo_change.is_none());
    assert_eq!(screen.crop(), Crop::default());

    screen.press(Key::Enter);
    assert!(screen.app.editor.adjust.is_some(), "写真の場所にフォーカスが戻る");
    screen.wheel(at, -120.0);
    screen.press(Key::Enter);
    assert!(screen.app.editor.adjust.is_none() && screen.app.photo_change.is_some());

    let kept = screen.crop();
    screen.click(screen.find(s.photo_adjust));
    screen.wheel(at, -120.0);
    screen.click(screen.find(s.done));
    assert!(screen.crop().zoom > kept.zoom);

    screen.click(screen.find(s.btn_revert));
    assert!(screen.app.photo_change.is_none());
    assert_eq!(screen.crop(), Crop::default());
}

#[test]
fn 保存中の写真の調整は失わない() {
    let mut app = arde(full());
    app.photo = Some(Shot::new(sample_photo()));
    let crop = |zoom| Crop { zoom, ..Crop::default() };

    app.set_crop(crop(2.0));
    let sent = app.photo_change.clone().unwrap();
    app.saving = true;
    app.set_crop(crop(3.0));
    app.handle(Message::Saved(Box::new(full()), Ok(()), Some((sent, Ok(())))));
    assert_eq!(app.draft_photo().unwrap().crop.zoom, 3.0);
    assert_eq!(app.photo.as_ref().unwrap().crop.zoom, 2.0);
    assert!(app.photo_change.is_some());

    let sent = app.photo_change.clone().unwrap();
    app.saving = true;
    app.set_crop(crop(2.0));
    app.handle(Message::Saved(Box::new(full()), Ok(()), Some((sent, Ok(())))));
    assert_eq!(app.draft_photo().unwrap().crop.zoom, 2.0, "保存前の値に戻した変更も残す");
    assert!(app.photo_change.is_some());

    let sent = app.photo_change.clone().unwrap();
    app.handle(Message::Saved(Box::new(full()), Ok(()), Some((sent, Ok(())))));
    assert!(app.photo_change.is_none());
}

fn adjusting() -> Screen {
    let mut screen = with_photo();
    screen.click(screen.find(Lang::Ja.strings().field_photo));
    screen
}

#[test]
fn 写真の調整中にページを送っても見出しには写真の操作が重ならない() {
    let s = Lang::Ja.strings();
    let mut screen = Screen::new(arde_with_photo(), (960.0, 600.0), Theme::light());
    screen.click(screen.find(s.field_photo));
    let start = screen.top(s.photo_adjust);
    let x = screen.find(s.photo_adjust).0;
    screen.wheel((x, 580.0), 300.0);
    let viewport = screen.app.editor.viewport.unwrap();
    assert!(screen.app.editor.adjust.is_some() && screen.top(s.photo_adjust) >= viewport.y - 0.5);
    assert!(start - 300.0 < viewport.y, "写真が見出しの下へ隠れる位置まで送る");

    let header = (x, viewport.y - 12.0);
    screen.wheel(header, -120.0);
    screen.drag(header, (80.0, 0.0));
    assert_eq!(screen.crop(), Crop::default());
    let shown = screen.find(s.photo_adjust);
    screen.wheel(shown, -240.0);
    let zoomed = screen.crop();
    assert!(zoomed.zoom > 1.0, "見えている部分は車輪で拡大できる");
    screen.drag(shown, (80.0, 0.0));
    assert!(screen.crop().x < zoomed.x, "見えている部分はドラッグできる");
    assert_eq!(screen.find(s.photo_adjust), shown);
}

#[test]
fn ボタンのenterは写真の調整を終えない() {
    let s = Lang::Ja.strings();
    let mut screen = adjusting();
    screen.press(Key::Right);
    screen.type_text("+");
    screen.focus(s.photo_reset);
    screen.press(Key::Enter);
    assert!(screen.app.editor.adjust.is_some());
    assert_eq!(screen.crop(), Crop::default());

    screen.focus(s.photo_change);
    screen.press(Key::Enter);
    assert!(screen.app.editor.adjust.is_some() && screen.dialog.is_some());

    screen.context.input.file_dialog = screen.dialog.map(|id| (id, Vec::new()));
    screen.settle();
    screen.focus(s.photo_adjust);
    screen.type_text("+");
    screen.focus(s.btn_save);
    screen.press(Key::Enter);
    assert!(screen.app.saving && screen.app.editor.adjust.is_some());

    screen.focus(s.done);
    screen.press(Key::Enter);
    assert!(screen.app.editor.adjust.is_none());

    let mut screen = adjusting();
    screen.focus(s.photo_remove);
    screen.press(Key::Enter);
    assert!(screen.app.editor.adjust.is_none() && screen.app.draft_photo().is_none());
}

#[test]
fn ファイル選択中のescは写真の調整を取り消さない() {
    let s = Lang::Ja.strings();
    let mut screen = adjusting();
    screen.press(Key::Right);
    let moved = screen.crop();
    screen.click(screen.find(s.photo_change));
    screen.press(Key::Escape);
    assert!(screen.app.editor.adjust.is_some());
    assert_eq!(screen.crop(), moved);

    screen.context.input.file_dialog = screen.dialog.map(|id| (id, Vec::new()));
    screen.settle();
    screen.press(Key::Escape);
    assert!(screen.app.editor.adjust.is_none());
    assert_eq!(screen.crop(), Crop::default());
}

#[test]
fn 時間帯の選択肢のescは選択肢だけを閉じる() {
    let s = Lang::Ja.strings();
    let mut screen = profile(full());
    let original = screen.app.form.weekday;
    screen.click(screen.find(s.card_weekday));
    let end = format!("{} {}", s.card_weekday, s.hour_end);
    screen.focus(&end);
    screen.press(Key::Enter);
    screen.press(Key::Down);
    screen.press(Key::Enter);
    let changed = screen.app.form.weekday;
    assert_ne!(changed, original);

    screen.press(Key::Enter);
    screen.press(Key::Escape);
    assert!(screen.app.editor.hours.is_some());
    assert_eq!(screen.app.form.weekday, changed);

    screen.press(Key::Escape);
    assert!(screen.app.editor.hours.is_none());
    assert_eq!(screen.app.form.weekday, original);
}

#[test]
fn 写真の拡大の文字は写真にフォーカスがあるときだけ効く() {
    let s = Lang::Ja.strings();
    let mut app = arde_with_photo();
    app.form.links = vec!["https://a.example/".into()];
    let mut screen = Screen::new(app, (1360.0, 800.0), Theme::light());
    screen.click(screen.find(s.field_photo));
    screen.type_text("+");
    let zoom = screen.crop().zoom;
    assert!(zoom > 1.0);

    screen.focus(s.field_links);
    screen.type_text("+-+");
    assert!(screen.app.form.links[0].ends_with("+-+"));
    assert!(screen.app.editor.adjust.is_some());
    assert_eq!(screen.crop().zoom, zoom);
}

fn photo(shade: u8) -> Shot {
    Shot::new(Bitmap::from_rgba(1, 1, vec![shade, shade, shade, 255]).unwrap())
}

#[test]
fn 送れなかった写真は次の保存まで残す() {
    let card = sample(Palette::Aurora, Mode::Light, Side::Left);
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
    app.handle(Message::OwnPhoto(0, Some(photo(1).source)));
    assert!(app.photo.is_none());

    app.picks = 2;
    app.handle(Message::Picked(1, Ok(photo(1).source)));
    assert!(app.photo_change.is_none());

    app.received.insert(7, ReceivedPhoto { key: "new".into(), bitmap: None });
    app.handle(Message::ReceivedPhoto(7, "old".into(), Some(photo(1).source)));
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
    let photo = Shot::new(sample_photo());
    let plain = card::Look::default();
    for (name, palette) in ["sakura", "aurora", "midnight"].into_iter().zip(PALETTES) {
        for (mode_name, mode) in [("light", Mode::Light), ("dark", Mode::Dark)] {
            for (side_name, side) in [("left", Side::Left), ("right", Side::Right)] {
                let shown = (side == Side::Left).then_some(&photo);
                let bitmap = renderer.bitmap(&sample(palette, mode, side), shown, Lang::Ja, plain);
                export::write_png(&bitmap, &folder.join(format!("card-{name}-{mode_name}-{side_name}.png"))).unwrap();
            }
        }
    }
    let long = Card {
        name: "とてもとてもとてもとてもとてもとても長い名前のしらたま".into(),
        message: "ひとこと".repeat(50),
        vrchat: "a_very_long_vrchat_identifier_that_goes_on_and_on_0123456789".into(),
        friend: "話してから歓迎".repeat(8),
        likes: "ワールド巡り、写真、深夜の雑談、".repeat(6),
        language: String::new(),
        weekday: None,
        holiday: Some(Hours { start: 5, end: 5 }),
        ..sample(Palette::Midnight, Mode::Light, Side::Left)
    };
    export::write_png(&renderer.bitmap(&long, None, Lang::Ja, plain), &folder.join("card-long.png")).unwrap();
    let english = Card {
        name: "Shiratama Mochizuki".into(),
        message: "I wander worlds at night and take photos. Feel free to say hello any time!".into(),
        environment: "PCVR, full body".into(),
        voice: "Mic on".into(),
        language: "Japanese, English".into(),
        friend: "Ask me first".into(),
        avatar: "Manuka, Shinano".into(),
        likes: "World hopping, photography, late night chats".into(),
        dislikes: "Loud noises, photos without asking".into(),
        ..sample(Palette::Sakura, Mode::Dark, Side::Right)
    };
    export::write_png(&renderer.bitmap(&english, Some(&photo), Lang::En, plain), &folder.join("card-en.png")).unwrap();
    let empty = Card { name: "しらたま".into(), palette: Palette::Sakura, ..Card::default() };
    export::write_png(&renderer.bitmap(&empty, None, Lang::Ja, plain), &folder.join("card-empty.png")).unwrap();
    let editor = card::Look { editor: true, draft: false };
    export::write_png(&renderer.bitmap(&empty, None, Lang::Ja, editor), &folder.join("card-empty-editor.png")).unwrap();

    let card = Card { links: vec!["https://example.com/shiratama".into()], ..sample(Palette::Aurora, Mode::Light, Side::Left) };
    let open = |card: &Card, size: (f32, f32), base: Theme, page: Page| {
        let mut app = arde(card.clone());
        app.page = page;
        app.photo = Some(photo.clone());
        let received = Profile { card: card.clone(), vrc_name: "しらたま".into(), photo: None };
        app.cards = vec![Encounter { id: 1, at: "2026-12-24 10:00:00".into(), card: received }];
        app.selected = Some(1);
        Screen::new(app, size, base)
    };
    let shot = |name: &str, size: (f32, f32), base: Theme, page: Page| {
        open(&card, size, base, page).save(&folder.join(format!("{name}.png")));
    };
    let s = Lang::Ja.strings();
    shot("profile-light", (1360.0, 800.0), Theme::light(), Page::Profile);
    shot("profile-dark", (1360.0, 800.0), Theme::dark(), Page::Profile);
    shot("profile-narrow", (960.0, 600.0), Theme::light(), Page::Profile);
    shot("profile-form", (1360.0, 1400.0), Theme::light(), Page::Profile);
    shot("home-light", (1360.0, 800.0), Theme::light(), Page::Home);
    shot("home-narrow-dark", (960.0, 600.0), Theme::dark(), Page::Home);
    shot("book-light", (1360.0, 800.0), Theme::light(), Page::Book);
    shot("settings-light", (1360.0, 800.0), Theme::light(), Page::Settings);
    let edit = |name: &str, label: &str, card: &Card, size: (f32, f32)| {
        let mut screen = open(card, size, Theme::light(), Page::Profile);
        screen.click(screen.find(label));
        screen.save(&folder.join(format!("{name}.png")));
        screen
    };
    edit("edit-name", s.field_name, &card, (1360.0, 800.0));
    edit("edit-message", s.field_message, &card, (1360.0, 800.0));
    edit("edit-env", s.card_env, &card, (1360.0, 800.0));
    edit("edit-narrow", s.card_likes, &card, (960.0, 600.0));
    let dark = Card { mode: Mode::Dark, palette: Palette::Midnight, ..card.clone() };
    edit("edit-message-dark", s.field_message, &dark, (960.0, 600.0));
    edit("edit-hours", s.card_weekday, &card, (1360.0, 800.0));
    let mut adjust = edit("photo-adjust", s.field_photo, &card, (1360.0, 800.0));
    let at = adjust.find(s.photo_adjust);
    adjust.wheel(at, -120.0);
    adjust.drag(at, (20.0, -10.0));
    adjust.save(&folder.join("photo-adjust.png"));
    let narrow = edit("photo-adjust-narrow", s.field_photo, &card, (960.0, 600.0));
    narrow.save(&folder.join("photo-adjust-narrow.png"));
    let mut scrolled = edit("photo-adjust-scrolled", s.field_photo, &card, (960.0, 600.0));
    let x = scrolled.find(s.photo_adjust).0;
    scrolled.wheel((x, 580.0), 250.0);
    scrolled.save(&folder.join("photo-adjust-scrolled.png"));
    let new = Screen::new(arde(Card::default()), (960.0, 600.0), Theme::light());
    new.save(&folder.join("profile-new.png"));
    let mut screen = open(&card, (1360.0, 800.0), Theme::light(), Page::Profile);
    screen.click(screen.find(s.open_card));
    screen.save(&folder.join("popout.png"));
}
