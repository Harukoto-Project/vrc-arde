mod book;
mod editor;
mod home;
mod preview;
mod profile;
mod settings;
mod widgets;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use cpui::{
    App, AppControl, Bitmap, FileDialogOutcome, FontKind, FontSet, FontStack, IconName, Options, Theme, Ui, Waker, Window,
};
use cpui_desktop::{SingleInstance, Tray, TrayEvent, TrayItem, TrayMenu};

use crate::api::{Api, Block, Encounter, Error};
use crate::card;
use crate::config::{Card, Config};
use crate::engine::{self, Engine};
use crate::exchange::Phase;
use crate::export;
use crate::i18n::{Lang, Strings};
use crate::notice::{self, Kind, Notice};
use crate::photo::{self, PhotoError, Shot};
use crate::theme::{self, icon, theme};
use crate::vr;
use book::Sort;
use editor::Editor;
use preview::{SAVE_DIALOG, Subject};

const APP_ID: &str = "dev.harukoto.arde";
const SIDEBAR: f32 = 220.0;
const PHOTO_DIALOG: &str = "photo";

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
    Saved(Box<Card>, Result<(), Error>, Option<(PhotoChange, Result<(), Error>)>),
    CardDeleted(Result<(), Error>),
    OwnPhoto(u64, Option<Bitmap>),
    ReceivedPhoto(i64, String, Option<Bitmap>),
    Picked(u64, Result<Bitmap, PhotoError>),
    Exported(Result<(), String>),
}

#[derive(Clone)]
enum PhotoChange {
    Set(Shot),
    Remove,
}

impl PhotoChange {
    fn same(&self, other: &PhotoChange) -> bool {
        match (self, other) {
            (PhotoChange::Set(a), PhotoChange::Set(b)) => a.matches(b),
            (PhotoChange::Remove, PhotoChange::Remove) => true,
            _ => false,
        }
    }

    fn send(&self, api: &Api) -> Result<(), Error> {
        match self {
            PhotoChange::Set(shot) => {
                let jpeg = photo::encode(shot).map_err(|_| Error::Api("too_large".into()))?;
                api.put_photo(&jpeg)
            }
            PhotoChange::Remove => api.delete_photo(),
        }
    }
}

struct ReceivedPhoto {
    key: String,
    bitmap: Option<Bitmap>,
}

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

    renderer: card::Renderer,
    photo: Option<Shot>,
    photo_change: Option<PhotoChange>,
    photo_epoch: u64,
    picks: u64,
    picking: bool,
    received: HashMap<i64, ReceivedPhoto>,

    editor: Editor,
    popout: Option<Subject>,
    popout_focus: bool,
    return_focus: Option<Subject>,
    export: Option<Bitmap>,
}

fn toast_window() -> Window {
    Window::named("notice")
}

fn fonts(lang: Lang) -> FontSet {
    let mut fonts = FontSet::default();
    fonts.ui = lang.fonts();
    for each in Lang::ALL {
        fonts.add(FontStack::proportional(each.fonts()));
    }
    fonts.cjk_language = Some(lang.tag().to_owned());
    fonts
}

fn options(lang: Lang) -> Options {
    Options::new("ARDE")
        .app_id(APP_ID)
        .icon(icon())
        .locale(lang.locale())
        .fonts(fonts(lang))
        .themes(theme(Theme::light()), theme(Theme::dark()))
}

fn font_kind(lang: Lang) -> FontKind {
    FontKind::Custom(lang as u8)
}

fn main_window(lang: Lang) -> Options {
    options(lang).size(1360, 800).min_size(960, 600)
}

fn tray_menu(s: &Strings) -> TrayMenu {
    TrayMenu::new().item(TrayItem::new("open", s.tray_open)).separator().item(TrayItem::new("quit", s.tray_quit))
}

impl Arde {
    pub fn new(config: Config, path: PathBuf, override_room: Option<String>, instance: SingleInstance) -> Arde {
        Arde {
            lang: Lang::resolve(&config.language),
            page: if config.card.id.is_empty() { Page::Profile } else { Page::Home },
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
            renderer: card::Renderer::new(),
            photo: None,
            photo_change: None,
            photo_epoch: 0,
            picks: 0,
            picking: false,
            received: HashMap::new(),
            editor: Editor::default(),
            popout: None,
            popout_focus: false,
            return_focus: None,
            export: None,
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

    fn spawn(&self, task: impl FnOnce(Api) -> Message + Send + 'static) {
        let Some((sender, _, waker)) = &self.started else { return };
        let (sender, waker) = (sender.clone(), waker.clone());
        let api = Api::new(&self.config());
        thread::spawn(move || {
            let _ = sender.send(task(api));
            waker.wake();
        });
    }

    fn reload(&mut self, first: impl FnOnce(&Api) -> Result<(), Error> + Send + 'static) {
        self.loading = true;
        self.spawn(move |api| Message::Cards(first(&api).and_then(|()| Ok((api.encounters()?, api.blocks()?)))));
    }

    fn draft_photo(&self) -> Option<&Shot> {
        match &self.photo_change {
            Some(PhotoChange::Set(shot)) => Some(shot),
            Some(PhotoChange::Remove) => None,
            None => self.photo.as_ref(),
        }
    }

    fn fetch_own_photo(&self) {
        let epoch = self.photo_epoch;
        self.spawn(move |api| Message::OwnPhoto(epoch, api.own_photo().ok().and_then(|bytes| photo::load(&bytes).ok())));
    }

    fn fetch_received_photo(&mut self, id: i64) {
        let key = self.cards.iter().find(|encounter| encounter.id == id).and_then(|encounter| encounter.card.photo.clone());
        let Some(key) = key else {
            self.received.remove(&id);
            return;
        };
        if self.received.get(&id).is_some_and(|photo| photo.key == key && photo.bitmap.is_some()) {
            return;
        }
        self.received.insert(id, ReceivedPhoto { key: key.clone(), bitmap: None });
        self.spawn(move |api| {
            let bitmap = api.encounter_photo(id).ok().and_then(|bytes| photo::load(&bytes).ok());
            Message::ReceivedPhoto(id, key, bitmap)
        });
    }

    fn pick_photo(&mut self, path: PathBuf) {
        self.picks += 1;
        self.picking = true;
        let pick = self.picks;
        self.spawn(move |_| Message::Picked(pick, photo::prepare(&path)));
    }

    fn remove_photo(&mut self) {
        self.picks += 1;
        self.picking = false;
        self.photo_change = (self.photo.is_some() || self.saving).then_some(PhotoChange::Remove);
    }

    fn discard_photo_change(&mut self) {
        self.picks += 1;
        self.picking = false;
        self.photo_change = None;
    }

    fn save_card(&mut self, card: Card) {
        let invite = self.invite.trim().to_owned();
        let change = self.photo_change.clone();
        self.saving = true;
        self.form_error = None;
        self.spawn(move |api| {
            let result = api.put_card(&card, &invite);
            let photo = change.filter(|_| result.is_ok()).map(|change| {
                let sent = change.send(&api);
                (change, sent)
            });
            Message::Saved(Box::new(card), result, photo)
        });
    }

    fn photo_sent(&mut self, change: PhotoChange) {
        self.photo_epoch += 1;
        if self.photo_change.as_ref().is_some_and(|pending| pending.same(&change)) {
            self.photo_change = None;
        }
        self.photo = match change {
            PhotoChange::Set(shot) => Some(shot),
            PhotoChange::Remove => None,
        };
        let settled = match (&self.photo_change, &self.photo) {
            (Some(PhotoChange::Set(pending)), Some(saved)) => pending.matches(saved),
            (Some(PhotoChange::Remove), None) => true,
            _ => false,
        };
        if settled {
            self.photo_change = None;
        }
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
                        self.received.retain(|id, _| self.cards.iter().any(|encounter| encounter.id == *id));
                        if let Some(id) = self.selected {
                            self.fetch_received_photo(id);
                        }
                    }
                    Err(error) => self.cards_error = Some(error),
                }
            }
            Message::Saved(card, result, photo) => {
                let card = *card;
                self.saving = false;
                self.reached(&result);
                match result {
                    Ok(()) => {
                        if profile::cleaned(&self.form) == card {
                            self.form = card.clone();
                        }
                        self.update_config(|config| config.card = card);
                        match photo {
                            Some((_, Err(error))) => {
                                self.toasts.push(Toast::Error(s.photo_failed.replace("{}", &s.error(&error))));
                            }
                            sent => {
                                if let Some((change, _)) = sent {
                                    self.photo_sent(change);
                                }
                                self.toasts.push(Toast::Success(s.saved.to_owned()));
                            }
                        }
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
                        self.editor = Editor::default();
                        self.cards.clear();
                        self.received.clear();
                        self.discard_photo_change();
                        self.photo_epoch += 1;
                        self.photo = None;
                        self.toasts.push(Toast::Success(s.card_deleted.to_owned()));
                    }
                    Err(error) => self.form_error = Some(error),
                }
            }
            Message::OwnPhoto(epoch, bitmap) => {
                if epoch == self.photo_epoch {
                    self.photo = bitmap.map(Shot::new);
                }
            }
            Message::ReceivedPhoto(id, key, bitmap) => {
                if let Some(photo) = self.received.get_mut(&id).filter(|photo| photo.key == key) {
                    photo.bitmap = bitmap;
                }
            }
            Message::Picked(pick, result) => {
                if pick != self.picks {
                    return;
                }
                self.picking = false;
                match result {
                    Ok(source) => self.photo_change = Some(PhotoChange::Set(Shot::new(source))),
                    Err(PhotoError::Unreadable) => self.toasts.push(Toast::Error(s.photo_unreadable.to_owned())),
                    Err(PhotoError::TooLarge) => self.toasts.push(Toast::Error(s.photo_limit.to_owned())),
                }
            }
            Message::Exported(result) => self.toasts.push(match result {
                Ok(()) => Toast::Success(s.image_saved.to_owned()),
                Err(reason) => Toast::Error(s.image_failed.replace("{}", &reason)),
            }),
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
        self.reload(|_| Ok(()));
        if !self.config().card.id.is_empty() {
            self.fetch_own_photo();
        }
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
            ui.row().w_fill().px(8).pb(8).gap(8).items_center().children(|ui| {
                ui.image(&icon()).w(28).h(28);
                ui.text("ARDE").font_semibold();
            });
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
        let highlight = theme::selected(&t);
        let fill = if selected { highlight } else { highlight.alpha(0.0) };
        ui.row().w_fill().items_center().bg(fill).rounded(4).children(|ui| {
            let ink = theme::accent_ink(&t);
            let mark = if selected { ink } else { ink.alpha(0.0) };
            ui.column().w(3).h(16).rounded(2).bg(mark).children(|_| {});
            ui.with_theme(Theme { muted: highlight, ..t }, |ui| {
                let item = ui.sidebar_item(&mut self.page, page, label).icon(icon);
                if page == Page::Book && !self.cards.is_empty() {
                    item.badge(self.cards.len());
                }
            });
        });
    }

    fn file_dialogs(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let photo = ui.file_dialog_outcome(PHOTO_DIALOG);
        if photo.is_some() {
            self.editor.choosing = false;
        }
        match photo {
            Some(FileDialogOutcome::Chosen([path, ..])) => {
                let path = path.clone();
                self.pick_photo(path);
            }
            Some(FileDialogOutcome::Unavailable) => {
                self.toasts.push(Toast::Error(s.photo_unreadable.to_owned()));
                ui.request_repaint();
            }
            _ => {}
        }
        match ui.file_dialog_outcome(SAVE_DIALOG) {
            Some(FileDialogOutcome::Chosen([path, ..])) => {
                let mut path = path.clone();
                if path.extension().is_none() {
                    path.set_extension("png");
                }
                if let Some(bitmap) = self.export.take() {
                    self.spawn(move |_| Message::Exported(export::write_png(&bitmap, &path)));
                }
            }
            Some(FileDialogOutcome::Unavailable) => {
                self.export = None;
                self.toasts.push(Toast::Error(s.image_failed.replace("{}", "")));
                ui.request_repaint();
            }
            Some(_) => self.export = None,
            None => {}
        }
    }

    fn main_view(&mut self, ui: &mut Ui<'_>) {
        self.file_dialogs(ui);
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
        if self.page != Page::Profile {
            self.editor = Editor::default();
        }
        let covered = self.popout.is_some();
        ui.row().fill().font(font_kind(self.lang)).disabled(covered).children(|ui| {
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
        self.popout(ui);
    }

    fn notice_window(&mut self, ui: &mut Ui<'_>) {
        let Some(notice) = self.notice.clone().filter(|notice| !notice.remaining().is_zero()) else {
            self.notice = None;
            ui.close_window();
            return;
        };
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
        if self.tray.is_none() && !app.windows().contains(&Window::MAIN) {
            self.quit(app);
        }
    }
}
