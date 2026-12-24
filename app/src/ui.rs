//! 画面とトレイ。通信は別スレッドで行い、結果を Message で受け取る。
//! 各ページは ui/ の下にある。

mod book;
mod home;
mod profile;
mod settings;
mod widgets;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use cpui::{
    App, AppControl, Bitmap, Color, FontKind, FontSet, FontStack, IconName, Options, Theme, Ui, Waker, Window,
};
use cpui_desktop::{SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu};

use crate::api::{Api, Block, Encounter, Error};
use crate::config::{Card, Config};
use crate::engine::{self, Engine};
use crate::exchange::Phase;
use crate::i18n::{Lang, Strings};
use crate::notice::{self, Kind, Notice};
use crate::vr;
use book::Sort;

const APP_ID: &str = "dev.harukoto.arde";
const SIDEBAR: f32 = 260.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Home,
    Profile,
    Book,
    Settings,
}

enum Message {
    Engine(engine::Event),
    Vr(String),
    Cards(Result<(Vec<Encounter>, Vec<Block>), Error>),
    Saved(Card, Result<(), Error>),
    CardDeleted(Result<(), Error>),
}

/// 出来事は文章ではなく中身を残し、表示するときの言語で文章にする
enum Activity {
    Matched(String),
    Failed(Error),
    PortBusy(u16),
    GimmickNewer,
    Vr(String),
    SaveFailed(String),
}

impl Activity {
    fn text(&self, s: &Strings) -> String {
        match self {
            Activity::Matched(name) => s.matched.replace("{}", name),
            Activity::Failed(error) => s.error(error),
            Activity::PortBusy(port) => s.port_busy.replace("{}", &port.to_string()),
            Activity::GimmickNewer => s.gimmick_newer.to_owned(),
            Activity::Vr(reason) => s.vr_error.replace("{}", reason),
            Activity::SaveFailed(reason) => s.save_config_failed.replace("{}", reason),
        }
    }

    fn is_error(&self) -> bool {
        !matches!(self, Activity::Matched(_) | Activity::GimmickNewer)
    }
}

/// 次の描画で出すお知らせ
enum Toast {
    Success(String),
    Error(String),
}

pub struct Arde {
    config: Arc<Mutex<Config>>,
    path: PathBuf,
    override_room: Option<String>,
    instance: SingleInstance,
    started: Option<(Sender<Message>, Receiver<Message>, Waker)>,
    engine: Option<Engine>,
    tray: Option<Tray>,
    vr: Option<Sender<Option<Notice>>>,

    lang: Lang,
    page: Page,
    phase: Phase,
    holding_since: Option<Instant>,
    avatar: bool,
    port_error: Option<(u16, String)>,
    /// 最後の通信でサーバーに届いたか。Err は接続できなかった理由
    server: Option<Result<(), String>>,
    activity: Vec<(String, Activity)>,
    notice: Option<Notice>,
    toasts: Vec<Toast>,

    cards: Vec<Encounter>,
    blocks: Vec<Block>,
    cards_error: Option<Error>,
    loading: bool,
    search: String,
    sort: Sort,
    selected: Option<i64>,

    form: Card,
    invite: String,
    saving: bool,
    form_error: Option<Error>,
    api_url: String,
}

fn toast_window() -> Window {
    Window::named("notice")
}

fn icon() -> Bitmap {
    // 青い角丸の中に白い丸
    let mut pixels = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32i32 {
        for x in 0..32i32 {
            let (dx, dy) = (x * 2 - 31, y * 2 - 31);
            let corner = (dx.abs() - 17).max(0).pow(2) + (dy.abs() - 17).max(0).pow(2) <= 14 * 14;
            let dot = dx * dx + dy * dy <= 13 * 13;
            pixels.extend(if dot { [255, 255, 255, 255] } else if corner { [0, 120, 212, 255] } else { [0; 4] });
        }
    }
    Bitmap::from_rgba(32, 32, pixels).expect("32×32")
}

/// Windows 11 (Fluent) の配色と寸法
fn theme(base: Theme) -> Theme {
    let hex = Color::hex;
    let sized = Theme {
        radius_sm: 4.0,
        radius: 4.0,
        radius_lg: 8.0,
        row_height: 36.0,
        // 影は使わない。面の区別は色と枠線だけ
        shadow: hex(0x000000).alpha(0.0),
        ..base
    };
    if base.is_dark() {
        Theme {
            background: hex(0x202020),
            surface: hex(0x2b2b2b),
            muted: hex(0x353535),
            foreground: hex(0xffffff),
            muted_foreground: hex(0xb4b4b4),
            border: hex(0x1d1d1d),
            border_strong: hex(0x505050),
            secondary: hex(0x373737),
            secondary_foreground: hex(0xffffff),
            ..sized.with_accent(hex(0x60cdff))
        }
    } else {
        let light = Theme {
            background: hex(0xf3f3f3),
            surface: hex(0xffffff),
            muted: hex(0xeaeaea),
            foreground: hex(0x1b1b1b),
            muted_foreground: hex(0x5d5d5d),
            border: hex(0xe5e5e5),
            border_strong: hex(0xc7c7c7),
            secondary: hex(0xfbfbfb),
            secondary_foreground: hex(0x1b1b1b),
            ..sized
        };
        // 自動判定は黒になるが、Windows はライトの青の上に白を使う
        Theme { accent_foreground: hex(0xffffff), ..light.with_accent(hex(0x0078d4)) }
    }
}

/// 言語ごとのフォントは FontKind::Custom として全部読み込んでおき、切り替えは描画側で行う
fn options(lang: Lang) -> Options {
    let mut fonts = FontSet::default();
    fonts.ui = lang.fonts();
    for each in Lang::ALL {
        fonts.add(FontStack::proportional(each.fonts()));
    }
    fonts.cjk_language = Some(lang.tag().to_owned());
    Options::new("ARDE")
        .app_id(APP_ID)
        .icon(icon())
        .locale(lang.locale())
        .fonts(fonts)
        .themes(theme(Theme::light()), theme(Theme::dark()))
}

fn font_kind(lang: Lang) -> FontKind {
    FontKind::Custom(lang as u8)
}

fn main_window(lang: Lang) -> Options {
    options(lang).size(1100, 680).min_size(880, 560)
}

fn tray_menu(s: &Strings) -> TrayMenu {
    TrayMenu::new().item(TrayItem::new("open", s.tray_open)).separator().item(TrayItem::new("quit", s.tray_quit))
}

impl Arde {
    pub fn new(config: Config, path: PathBuf, override_room: Option<String>, instance: SingleInstance) -> Arde {
        Arde {
            lang: Lang::resolve(&config.language),
            page: if config.card.id.is_empty() { Page::Profile } else { Page::Home },
            api_url: config.api.clone(),
            form: config.card.clone(),
            config: Arc::new(Mutex::new(config)),
            path,
            override_room,
            instance,
            started: None,
            engine: None,
            tray: None,
            vr: None,
            phase: Phase::Idle,
            holding_since: None,
            avatar: false,
            port_error: None,
            server: None,
            activity: Vec::new(),
            notice: None,
            toasts: Vec::new(),
            cards: Vec::new(),
            blocks: Vec::new(),
            cards_error: None,
            loading: false,
            search: String::new(),
            sort: Sort::Newest,
            selected: None,
            invite: String::new(),
            saving: false,
            form_error: None,
        }
    }

    pub fn options(&self) -> Options {
        options(self.lang)
    }

    fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    fn update_config(&mut self, change: impl FnOnce(&mut Config)) {
        let mut config = self.config.lock().unwrap();
        change(&mut config);
        if let Err(error) = config.save(&self.path) {
            drop(config);
            self.log(Activity::SaveFailed(error.to_string()));
        }
    }

    fn set_lang(&mut self, ui: &mut Ui<'_>, lang: Lang) {
        self.lang = lang;
        ui.set_locale(lang.locale());
        if let Some(tray) = &self.tray {
            tray.set_menu(&tray_menu(lang.strings()));
        }
        self.update_config(|config| config.language = lang.tag().to_owned());
    }

    fn log(&mut self, entry: Activity) {
        let time = jiff::Zoned::now().strftime("%H:%M").to_string();
        self.activity.insert(0, (time, entry));
        self.activity.truncate(6);
    }

    /// 通信を別スレッドで行い、結果を受け取る
    fn spawn(&self, task: impl FnOnce(Api) -> Message + Send + 'static) {
        let Some((sender, _, waker)) = &self.started else { return };
        let (sender, waker) = (sender.clone(), waker.clone());
        let api = Api::new(&self.config());
        thread::spawn(move || {
            let _ = sender.send(task(api));
            waker.wake();
        });
    }

    /// 名刺帳とブロックの一覧を読み直す。削除などは first で先に行う
    fn reload(&mut self, first: impl FnOnce(&Api) -> Result<(), Error> + Send + 'static) {
        self.loading = true;
        self.spawn(move |api| Message::Cards(first(&api).and_then(|()| Ok((api.encounters()?, api.blocks()?)))));
    }

    fn notify(&mut self, notice: Option<Notice>) {
        let config = self.config();
        if let Some(vr) = &self.vr {
            let _ = vr.send(notice.clone().filter(|_| config.vr_notice));
        }
        self.notice = notice.filter(|_| config.desktop_notice);
    }

    fn reached<T>(&mut self, result: &Result<T, Error>) {
        self.server = Some(match result {
            Err(Error::Network(reason)) => Err(reason.clone()),
            _ => Ok(()),
        });
    }

    fn handle(&mut self, message: Message) {
        let s = self.lang.strings();
        match message {
            Message::Engine(event) => self.handle_engine(event),
            Message::Vr(reason) => self.log(Activity::Vr(reason)),
            Message::Cards(result) => {
                self.loading = false;
                self.reached(&result);
                match result {
                    Ok((cards, blocks)) => {
                        self.cards = cards;
                        self.blocks = blocks;
                        self.cards_error = None;
                    }
                    Err(error) => self.cards_error = Some(error),
                }
            }
            Message::Saved(card, result) => {
                self.saving = false;
                self.reached(&result);
                match result {
                    Ok(()) => {
                        self.form = card.clone();
                        self.update_config(|config| config.card = card);
                        self.toasts.push(Toast::Success(s.saved.to_owned()));
                    }
                    Err(error) => {
                        self.toasts.push(Toast::Error(s.error(&error)));
                        self.form_error = Some(error);
                    }
                }
            }
            Message::CardDeleted(result) => {
                self.saving = false;
                self.reached(&result);
                match result {
                    Ok(()) => {
                        self.update_config(|config| config.card = Card::default());
                        self.form = Card::default();
                        self.cards.clear();
                        self.toasts.push(Toast::Success(s.card_deleted.to_owned()));
                    }
                    Err(error) => self.form_error = Some(error),
                }
            }
        }
    }

    fn handle_engine(&mut self, event: engine::Event) {
        let s = self.lang.strings();
        match event {
            engine::Event::Phase(phase) => {
                self.phase = phase;
                self.holding_since = (phase == Phase::Holding).then(Instant::now);
                match phase {
                    Phase::Holding => {
                        self.notify(Some(Notice::new(Kind::Charging, s.notice_holding, s.notice_holding_detail)));
                    }
                    Phase::Waiting => self.notify(Some(Notice::new(Kind::Waiting, s.exchange_waiting, ""))),
                    Phase::Idle => {
                        if self.notice.as_ref().is_none_or(|n| matches!(n.kind, Kind::Charging | Kind::Waiting)) {
                            self.notify(None);
                        }
                    }
                    Phase::Result => {}
                }
            }
            engine::Event::Matched(partner) => {
                self.log(Activity::Matched(partner.name.clone()));
                let detail = if partner.message.is_empty() { &partner.vrc_name } else { &partner.message };
                let title = s.matched.replace("{}", &partner.name);
                self.notify(Some(Notice::new(Kind::Success, title, detail.clone())));
                self.server = Some(Ok(()));
                self.reload(|_| Ok(()));
            }
            engine::Event::Failed(error) => {
                self.notify(Some(Notice::new(Kind::Error, s.exchange_failed, s.error(&error))));
                if let Error::Network(reason) = &error {
                    self.server = Some(Err(reason.clone()));
                }
                self.log(Activity::Failed(error));
            }
            engine::Event::Avatar => self.avatar = true,
            engine::Event::PortBusy(port, reason) => {
                self.port_error = Some((port, reason));
                self.log(Activity::PortBusy(port));
            }
            engine::Event::GimmickNewer => self.log(Activity::GimmickNewer),
        }
    }

    fn start(&mut self, app: &mut AppControl<'_>) {
        let (sender, receiver) = channel();
        let waker = app.waker();
        self.started = Some((sender.clone(), receiver, waker.clone()));
        self.instance.wake_with(waker.clone());

        let emit = {
            let (sender, waker) = (sender.clone(), waker.clone());
            move |event| {
                let _ = sender.send(Message::Engine(event));
                waker.wake();
            }
        };
        self.engine = Some(Engine::start(self.config.clone(), self.override_room.clone(), emit));
        self.vr = Some(vr::start({
            let waker = waker.clone();
            move |reason| {
                let _ = sender.send(Message::Vr(reason));
                waker.wake();
            }
        }));

        if let Ok(tray) = Tray::new(APP_ID, &icon()) {
            tray.wake_with(waker);
            tray.set_tooltip("ARDE");
            tray.set_menu(&tray_menu(self.lang.strings()));
            self.tray = Some(tray);
        }
        // 件数の表示と、サーバーに届くかの確認を兼ねる
        self.reload(|_| Ok(()));
        app.open_window(Window::MAIN, main_window(self.lang));
    }

    fn quit(&self, app: &mut AppControl<'_>) {
        if let Some(engine) = &self.engine {
            engine.lights_out();
        }
        app.quit();
    }

    fn sidebar(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let before = self.page;
        ui.column().w(SIDEBAR).h_fill().px(8).py(12).gap(4).children(|ui| {
            self.account(ui);
            self.nav(ui, Page::Home, s.nav_home, IconName::Home);
            self.nav(ui, Page::Profile, s.nav_profile, IconName::User);
            self.nav(ui, Page::Book, s.nav_book, IconName::Users);
            self.nav(ui, Page::Settings, s.nav_settings, IconName::Gear);
        });
        if self.page != before && matches!(self.page, Page::Book | Page::Settings) {
            self.reload(|_| Ok(()));
        }
    }

    /// サイドバー先頭の自分の欄。押すとプロフィールを開く
    fn account(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let t = ui.theme();
        let card = self.config().card;
        let name = if card.name.is_empty() { s.name_placeholder } else { &card.name };
        let row = ui.row().w_fill().px(8).py(8).mb(8).gap(12).items_center().rounded(4);
        let (_, response) = row.hover(|style| style.bg(t.muted)).children_with_response(|ui| {
            ui.avatar(name).large();
            ui.column().w_fill().gap(2).children(|ui| {
                ui.text(name).font_semibold().truncate();
                if !card.id.is_empty() {
                    ui.text(format_args!("@{}", card.id)).text_sm().muted().truncate();
                }
            });
        });
        if response.clicked() {
            self.page = Page::Profile;
        }
    }

    fn nav(&mut self, ui: &mut Ui<'_>, page: Page, label: &str, icon: IconName) {
        let t = ui.theme();
        let selected = self.page == page;
        let fill = if selected { t.muted } else { t.muted.alpha(0.0) };
        ui.row().w_fill().items_center().bg(fill).rounded(4).children(|ui| {
            // 選択中の印(設定アプリと同じ左の短い線)
            let mark = if selected { t.accent } else { t.accent.alpha(0.0) };
            ui.column().w(3).h(16).rounded(2).bg(mark).children(|_| {});
            let item = ui.sidebar_item(&mut self.page, page, label).icon(icon);
            if page == Page::Book && !self.cards.is_empty() {
                item.badge(self.cards.len());
            }
        });
    }
    fn main_view(&mut self, ui: &mut Ui<'_>) {
        for toast in self.toasts.drain(..) {
            match toast {
                Toast::Success(text) => {
                    ui.toast(text).success();
                }
                Toast::Error(text) => {
                    ui.toast(text).danger();
                }
            }
        }
        ui.row().fill().font(font_kind(self.lang)).children(|ui| {
            self.sidebar(ui);
            ui.key(self.page as u8, |ui| {
                ui.column().fill().children(|ui| match self.page {
                    Page::Home => self.home_page(ui),
                    Page::Profile => self.profile_page(ui),
                    Page::Book => self.book_page(ui),
                    Page::Settings => self.settings_page(ui),
                });
            });
        });
    }

    fn notice_window(&mut self, ui: &mut Ui<'_>) {
        let Some(notice) = self.notice.clone().filter(|notice| !notice.remaining().is_zero()) else {
            self.notice = None;
            ui.close_window();
            return;
        };
        // 主画面の右上に出す
        if let Some(area) = ui.monitors().iter().find(|monitor| monitor.primary).map(|monitor| monitor.work_area) {
            let target = (area.x + area.w - notice::WIDTH - 16.0, area.y + 16.0);
            if ui.window_position() != Some(target) {
                ui.set_window_position(target.0, target.1);
            }
        }
        ui.column().fill().font(font_kind(self.lang)).children(|ui| notice::view(ui, &notice));
        if notice.kind == Kind::Charging {
            ui.request_repaint();
        } else {
            ui.request_repaint_after(notice.remaining());
        }
    }
}

impl App for Arde {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.window() == toast_window() {
            return self.notice_window(ui);
        }
        self.main_view(ui);
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        if self.started.is_none() {
            self.start(app);
            return;
        }
        if self.instance.activations().count() > 0 {
            app.open_window(Window::MAIN, main_window(self.lang));
        }
        let messages: Vec<Message> = self.started.iter().flat_map(|(_, receiver, _)| receiver.try_iter()).collect();
        for message in messages {
            self.handle(message);
        }

        if self.notice.is_some() && !app.windows().contains(&toast_window()) {
            let options = options(self.lang)
                .size(notice::WIDTH, notice::HEIGHT)
                .resizable(false)
                .decorations(false)
                .transparent(true)
                .click_through(true)
                .always_on_top(true)
                .focused(false)
                .skip_taskbar(true);
            app.open_window(toast_window(), options);
        }

        let events: Vec<TrayEvent> = self.tray.iter().flat_map(Tray::events).collect();
        for event in events {
            match event {
                TrayEvent::Menu(id) if id == "quit" => return self.quit(app),
                _ => app.open_window(Window::MAIN, main_window(self.lang)),
            }
        }
        // トレイが使えないときは、ウィンドウを閉じたら終了する
        if self.tray.is_none() && !app.windows().contains(&Window::MAIN) {
            self.quit(app);
        }
    }
}
