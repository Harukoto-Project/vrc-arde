use std::time::{Duration, Instant};

use cpui::accesskit::Role;
use cpui::{Align, Color, CursorIcon, FileDialog, IconName, Key, Place, Rect, Response, Side as Edge, StrokeStyle, Theme, Ui};

use super::preview::Subject;
use super::{Arde, PHOTO_DIALOG, PhotoChange, font_kind, profile};
use crate::card;
use crate::card::design::{self, Region, Slot, Tone};
use crate::config::{Card, Hours, Mode, Palette, Side};
use crate::photo::{self, Crop, Shot};

const MIN_FONT: f32 = 13.0;
const MIN_EDITOR: f32 = 200.0;
const HOURS_PANEL: f32 = 280.0;
const PAN_STEP: f32 = 0.02;
const ZOOM_STEP: f32 = 1.1;
const WHEEL_ZOOM: f32 = 240.0;
const SETTLE: Duration = Duration::from_millis(150);

#[derive(Default)]
pub struct Editor {
    pub editing: Option<Editing>,
    pub adjust: Option<Adjust>,
    pub hours: Option<(Region, Option<Hours>)>,
    pub viewport: Option<Rect>,
    pub choosing: bool,
    focus_switch: bool,
    focus: Option<Region>,
}

#[derive(Clone)]
pub struct Editing {
    pub region: Region,
    original: String,
    focus: bool,
    focused: bool,
    composing: bool,
}

pub struct Adjust {
    before: Option<PhotoChange>,
    pointer: Option<(f32, f32)>,
    sliding: bool,
    stepped: Option<Instant>,
    focus: bool,
}

impl Adjust {
    fn moving(&self) -> bool {
        self.pointer.is_some() || self.sliding || self.stepped.is_some_and(|at| at.elapsed() < SETTLE)
    }
}

fn aspect() -> f32 {
    photo::FRAME.0 as f32 / photo::FRAME.1 as f32
}

fn hours_of(card: &mut Card, region: Region) -> &mut Option<Hours> {
    if region == Region::Weekday { &mut card.weekday } else { &mut card.holiday }
}

fn placed(ui: &mut Ui<'_>, rect: Rect, content: impl FnOnce(&mut Ui<'_>)) {
    ui.column().absolute().left(rect.x).top(rect.y).w(rect.w).h(rect.h).children(content);
}

fn outline(ui: &mut Ui<'_>, width: f32, height: f32, label: &str, keys: &[Key], active: bool) -> Response {
    let canvas = ui.canvas(width, height).keys(keys).aria_role(Role::Button).aria_label(label);
    canvas.paint(|p| {
        if !active && !p.response().hovered() {
            return;
        }
        let color = p.theme().ring;
        let mut path = cpui::Path::new();
        path.rounded_rect(Rect::new(0.5, 0.5, width - 1.0, height - 1.0), 4.0);
        p.stroke_path(&path, StrokeStyle::new(if active { 2.0 } else { 1.0 }), color);
    })
}

impl Arde {
    pub(super) fn set_crop(&mut self, crop: Crop) {
        let Some(shot) = self.draft_photo() else { return };
        let crop = photo::clamped(crop, shot.source.size(), aspect());
        if crop == shot.crop {
            return;
        }
        let shot = Shot { source: shot.source.clone(), crop };
        let unchanged = !self.saving && self.photo.as_ref().is_some_and(|saved| saved.matches(&shot));
        self.photo_change = (!unchanged).then_some(PhotoChange::Set(shot));
    }

    fn choose_photo(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let dialog = FileDialog::open_file().filter(s.photo_filter, &["png", "jpg", "jpeg", "webp"]);
        ui.show_file_dialog(PHOTO_DIALOG, dialog);
        self.editor.choosing = true;
    }

    fn begin(&mut self, ui: &mut Ui<'_>, region: Region) {
        self.editor.editing = None;
        self.editor.hours = None;
        match region.text(&self.form) {
            Some(text) => {
                let original = text.to_owned();
                self.editor.adjust = None;
                self.editor.editing = Some(Editing { region, original, focus: true, focused: false, composing: false });
            }
            None if region != Region::Photo => {
                self.editor.adjust = None;
                self.editor.hours = Some((region, *hours_of(&mut self.form, region)));
                self.editor.focus_switch = true;
            }
            None if self.draft_photo().is_none() => self.choose_photo(ui),
            None => {
                let before = self.photo_change.clone();
                self.editor.adjust = Some(Adjust { before, pointer: None, sliding: false, stepped: None, focus: true });
            }
        }
        ui.request_repaint();
    }

    fn advance(&mut self, ui: &mut Ui<'_>, from: Region, slots: &[Slot]) {
        let Some(index) = slots.iter().position(|slot| slot.region == from) else { return };
        let step = if ui.input().shift { slots.len() - 1 } else { 1 };
        let next = slots[(index + step) % slots.len()].region;
        self.editor.editing = None;
        self.editor.hours = None;
        if next == Region::Photo {
            self.editor.focus = Some(next);
            ui.request_repaint();
        } else {
            self.begin(ui, next);
        }
    }

    pub(super) fn card_editor(&mut self, ui: &mut Ui<'_>, width: f32) {
        let width = width.max(1.0).floor();
        let height = (width * card::HEIGHT as f32 / card::WIDTH as f32).round();
        let scale = width / card::WIDTH as f32;
        let shown = profile::cleaned(&self.form);
        let slots = design::layout(&shown, true);
        let draft = self.editor.adjust.as_ref().is_some_and(Adjust::moving);
        if draft {
            ui.request_repaint_after(SETTLE);
        }
        let shot = self.draft_photo().cloned();
        let look = card::Look { editor: true, draft };
        let bitmap = self.renderer.bitmap(&shown, shot.as_ref(), self.lang, look);
        let scaled = |rect: Rect| Rect::new(rect.x * scale, rect.y * scale, rect.w * scale, rect.h * scale);
        ui.stack().w(width).h(height).children(|ui| {
            ui.image(&bitmap).size(width, height);
            let mut begin = None;
            for &slot in &slots {
                let area = scaled(slot.area);
                ui.key(slot.region as u8, |ui| {
                    placed(ui, area, |ui| {
                        if let Some(region) = self.region(ui, slot, area, &slots) {
                            begin = Some(region);
                        }
                    });
                });
            }
            if let Some(region) = begin {
                self.begin(ui, region);
                return;
            }
            let editing = self.editor.editing.as_ref().map(|editing| editing.region);
            if let Some(slot) = slots.iter().find(|slot| Some(slot.region) == editing) {
                let tone = design::tone(shown.palette, shown.mode);
                self.inline(ui, *slot, scaled(slot.text), (width, scale), tone, &slots);
            }
        });
    }

    fn region(&mut self, ui: &mut Ui<'_>, slot: Slot, area: Rect, slots: &[Slot]) -> Option<Region> {
        let s = self.lang.strings();
        let region = slot.region;
        let adjusting = region == Region::Photo && self.editor.adjust.is_some();
        let active = adjusting || self.editor.hours.is_some_and(|(open, _)| open == region);
        let response = outline(ui, area.w, area.h, region.label(s), &[Key::Enter, Key::Space], active);
        if response.hovered() {
            let text = region.text(&self.form).is_some();
            ui.set_cursor(if text { CursorIcon::Text } else { CursorIcon::Pointer });
        }
        if self.editor.focus == Some(region) {
            self.editor.focus = None;
            ui.focus(&response);
        }
        let pressed = ui.key_pressed_on(&response, Key::Enter) || ui.key_pressed_on(&response, Key::Space);
        if self.editor.hours.is_some_and(|(open, _)| open == region) {
            self.hours_panel(ui, response, region, slots);
        }
        if adjusting {
            self.adjust_surface(ui, response, area);
            return None;
        }
        (response.clicked() || pressed).then_some(region)
    }

    fn hours_panel(&mut self, ui: &mut Ui<'_>, trigger: Response, region: Region, slots: &[Slot]) {
        let s = self.lang.strings();
        let Some((_, original)) = self.editor.hours else { return };
        let label = region.label(s);
        let initial =
            if region == Region::Weekday { Hours { start: 21, end: 0 } } else { Hours { start: 20, end: 2 } };
        let current = *hours_of(&mut self.form, region);
        let mut on = current.is_some();
        let mut hours = current.unwrap_or(initial);
        let options: Vec<(u8, String)> = (0..24).map(|hour| (hour, format!("{hour}:00"))).collect();
        let (window_width, window_height) = ui.window_size();
        let mut outside = false;
        ui.overlay(Place::Fill).children(|ui| {
            outside = ui.canvas(window_width, window_height).paint(|_| {}).clicked();
        });
        let place = Place::Anchored { anchor: trigger.rect(), side: Edge::Bottom, align: Align::End };
        let theme = ui.theme();
        let shift = ui.input().shift;
        let font = font_kind(self.lang);
        let mut edges = None;
        let panel = ui.overlay_for(&trigger, place).font(font).w(HOURS_PANEL).p(12).gap(8);
        panel.bg_surface().border(1, theme.border_strong).rounded(6).children(|ui| {
            let switch = ui.switch(&mut on, label).response();
            if std::mem::take(&mut self.editor.focus_switch) {
                ui.focus(&switch);
            }
            let mut last = switch;
            ui.row().w_fill().gap(8).items_center().disabled(!on).children(|ui| {
                ui.select(&mut hours.start, &options).w_fill().aria_label(format_args!("{label} {}", s.hour_start));
                ui.text("–").muted();
                let end = ui.select(&mut hours.end, &options).w_fill().aria_label(format_args!("{label} {}", s.hour_end));
                if on {
                    last = end.response();
                }
            });
            edges = Some((switch, last));
        });
        let next = (on.then_some(hours) != current).then_some(on.then_some(hours));
        if let Some(value) = next {
            *hours_of(&mut self.form, region) = value;
            ui.request_repaint();
        }
        let leave = edges.is_some_and(|(first, last)| if shift { first.focused() } else { last.focused() })
            && ui.take_key(Key::Tab);
        if leave {
            self.advance(ui, region, slots);
            return;
        }
        let cancel = ui.key_pressed(Key::Escape);
        if cancel {
            *hours_of(&mut self.form, region) = original;
        }
        if cancel || outside {
            self.editor.hours = None;
            self.editor.focus = cancel.then_some(region);
            ui.request_repaint();
        }
    }

    fn inline(&mut self, ui: &mut Ui<'_>, slot: Slot, text: Rect, (width, scale): (f32, f32), tone: Tone, slots: &[Slot]) {
        let s = self.lang.strings();
        let Some(mut editing) = self.editor.editing.clone() else { return };
        let region = editing.region;
        let multiline = region == Region::Message;
        let preedit = !ui.input().preedit.is_empty();
        let composing = preedit || editing.composing;
        editing.composing = preedit;
        let mut done = false;
        let mut leave = false;
        if composing {
            ui.take_key(Key::Enter);
            ui.take_key(Key::Escape);
            ui.take_key(Key::Tab);
        } else if ui.take_key(Key::Escape) {
            if let Some(field) = region.text_mut(&mut self.form) {
                *field = editing.original.clone();
            }
            self.editor.editing = None;
            self.editor.focus = Some(region);
            ui.request_repaint();
            return;
        } else if ui.take_key(Key::Tab) {
            leave = true;
        } else if multiline && ui.take_key(Key::Enter) {
            done = true;
        }

        let size = (slot.size * scale).max(MIN_FONT);
        let line = (size * 1.3).ceil();
        let rows = (size * 3.1).ceil();
        let needed = if multiline { rows + 6.0 } else { line };
        let h = text.h.max(needed).round();
        let w = (text.w + 12.0).max(MIN_EDITOR).min(width).round();
        let x = (text.x - 6.0).min(width - w).max(0.0).round();
        let lift = if multiline { 2.0 } else { (h - text.h) / 2.0 };
        let y = (text.y - lift).max(0.0).round();
        let Some(mut value) = region.text(&self.form).map(str::to_owned) else { return };
        let ground = Color::hex(tone.ground);
        let ink = Color::hex(tone.ink);
        let theme = ui.theme();
        let overridden = Theme { font_size: size, foreground: ink, surface: ground, ..theme };
        let mut response = None;
        ui.with_theme(overridden, |ui| {
            let frame = ui.column().absolute().left(x).top(y).w(w).h(h).px(5).justify_center();
            frame.bg(ground).border(1, theme.ring).rounded(4).children(|ui| {
                ui.key(region as u8, |ui| {
                    let input = ui.text_input(&mut value).unframed().w_fill();
                    let input = input.max_length(region.max_length()).aria_label(region.label(s));
                    let input = if multiline { input.multiline(2).h(rows) } else { input };
                    response = Some(input.response());
                });
            });
        });
        let Some(response) = response else { return };
        value.retain(|c| !c.is_control());
        if let Some(field) = region.text_mut(&mut self.form)
            && *field != value
        {
            *field = value;
            ui.request_repaint();
        }
        if editing.focus {
            editing.focus = false;
            ui.focus(&response);
            ui.request_repaint();
        } else if response.focused() {
            editing.focused = true;
        } else if editing.focused {
            done = true;
        }
        if response.submitted() && !composing {
            done = true;
            self.editor.focus = Some(region);
        } else if done && multiline && response.focused() {
            self.editor.focus = Some(region);
        }
        if leave {
            self.advance(ui, region, slots);
        } else if done {
            self.editor.editing = None;
            ui.request_repaint();
        } else {
            self.editor.editing = Some(editing);
        }
    }

    fn adjust_surface(&mut self, ui: &mut Ui<'_>, anchor: Response, area: Rect) {
        let s = self.lang.strings();
        let at = anchor.rect();
        if at.w <= 0.0 {
            ui.request_repaint();
            return;
        }
        let shown = self.editor.viewport.map_or(at, |viewport| at.intersect(viewport));
        let mut surface = None;
        ui.overlay_for(&anchor, Place::At(shown.x, shown.y)).children(|ui| {
            let keys = [Key::Left, Key::Right, Key::Up, Key::Down, Key::Enter];
            let canvas = ui.canvas(shown.w.max(0.0), shown.h.max(0.0)).keys(&keys);
            surface = Some(canvas.aria_role(Role::Button).aria_label(s.photo_adjust).paint(|_| {}));
        });
        let Some(surface) = surface else { return };
        let pinch = ui.pinch_on(&surface);
        let pointer = ui.pointer();
        let Some(shot) = self.draft_photo().cloned() else {
            self.editor.adjust = None;
            return;
        };
        let Some(adjust) = &mut self.editor.adjust else { return };
        if adjust.focus {
            adjust.focus = false;
            ui.focus(&surface);
        }
        let size = shot.source.size();
        let mut crop = shot.crop;
        let held = pointer.filter(|_| surface.pressed());
        if let (Some(from), Some(to)) = (adjust.pointer, held) {
            crop = photo::pan(crop, size, aspect(), ((to.0 - from.0) / area.w, (to.1 - from.1) / area.h));
        }
        if adjust.pointer.is_some() != held.is_some() || adjust.pointer != held {
            ui.request_repaint();
        }
        adjust.pointer = held;
        if surface.hovered() || held.is_some() {
            ui.set_cursor(if held.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        let under = |(x, y): (f32, f32)| ((x - at.x) / area.w, (y - at.y) / area.h);
        let wheel = ui.input().scroll;
        if wheel != 0.0 && surface.hovered() && pointer.is_some() {
            let zoom = crop.zoom * (-wheel / WHEEL_ZOOM).exp();
            crop = photo::zoom_to(crop, size, aspect(), zoom, under(pointer.unwrap_or_default()));
        }
        if let Some(pinch) = pinch {
            let anchor = under((shown.x + pinch.center.0, shown.y + pinch.center.1));
            crop = photo::zoom_to(crop, size, aspect(), crop.zoom * pinch.factor, anchor);
        }
        let step = if ui.input().shift { PAN_STEP * 5.0 } else { PAN_STEP };
        for (key, dx, dy) in
            [(Key::Left, -step, 0.0), (Key::Right, step, 0.0), (Key::Up, 0.0, -step), (Key::Down, 0.0, step)]
        {
            if ui.key_pressed_on(&surface, key) {
                crop = photo::pan(crop, size, aspect(), (dx, dy));
            }
        }
        let typed = if surface.focused() { ui.input().text.clone() } else { String::new() };
        for typed in typed.chars() {
            let factor = match typed {
                '+' | '=' | '＋' => ZOOM_STEP,
                '-' | '－' => 1.0 / ZOOM_STEP,
                _ => continue,
            };
            crop = photo::zoom_to(crop, size, aspect(), crop.zoom * factor, (0.5, 0.5));
        }
        let keep = ui.key_pressed_on(&surface, Key::Enter);
        let cancel = !self.editor.choosing && ui.key_pressed(Key::Escape);
        if crop != shot.crop {
            if held.is_none()
                && let Some(adjust) = &mut self.editor.adjust
            {
                adjust.stepped = Some(Instant::now());
            }
            self.set_crop(crop);
            ui.request_repaint();
        }
        if cancel {
            self.cancel_adjust();
            ui.request_repaint();
        } else if keep {
            self.finish_adjust(ui);
        }
    }

    fn cancel_adjust(&mut self) {
        if let Some(adjust) = self.editor.adjust.take() {
            self.picks += 1;
            self.picking = false;
            self.photo_change = adjust.before;
            self.editor.focus = Some(Region::Photo);
        }
    }

    fn finish_adjust(&mut self, ui: &mut Ui<'_>) {
        self.editor.adjust = None;
        self.editor.focus = Some(Region::Photo);
        ui.request_repaint();
    }

    pub(super) fn card_controls(&mut self, ui: &mut Ui<'_>, width: f32) {
        ui.flow().w(width.floor()).gap(8).items_center().children(|ui| {
            if self.editor.adjust.is_some() {
                self.adjust_controls(ui);
            } else {
                self.look_controls(ui);
            }
        });
    }

    fn adjust_controls(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let Some(crop) = self.draft_photo().map(|shot| shot.crop) else {
            self.editor.adjust = None;
            return;
        };
        let mut zoom = crop.zoom;
        ui.text(s.zoom).text_sm().muted();
        let slider = ui.slider(&mut zoom, 1.0..=photo::MAX_ZOOM).step(0.01).w(160).aria_label(s.zoom).response();
        if let Some(adjust) = &mut self.editor.adjust {
            if adjust.sliding != slider.pressed() {
                ui.request_repaint();
            }
            adjust.sliding = slider.pressed();
        }
        if zoom != crop.zoom
            && let Some(shot) = self.draft_photo()
        {
            let crop = photo::zoom_to(crop, shot.source.size(), aspect(), zoom, (0.5, 0.5));
            self.set_crop(crop);
            ui.request_repaint();
        }
        if ui.button(s.photo_reset).outline().clicked() {
            self.set_crop(Crop::default());
            ui.request_repaint();
        }
        if ui.button(s.photo_change).outline().loading(self.picking).clicked() {
            self.choose_photo(ui);
        }
        if ui.button(s.photo_remove).outline().clicked() {
            self.remove_photo();
            self.finish_adjust(ui);
        }
        if ui.button(s.done).outline().icon(IconName::Check).clicked() {
            self.finish_adjust(ui);
        }
    }

    fn look_controls(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        ui.segmented(&mut self.form.palette).small().aria_label(s.palette).children(|group| {
            group.item(Palette::Sakura, "Sakura");
            group.item(Palette::Aurora, "Aurora");
            group.item(Palette::Midnight, "Midnight");
        });
        ui.segmented(&mut self.form.mode).small().aria_label(s.mode).children(|group| {
            group.item(Mode::Light, s.mode_light);
            group.item(Mode::Dark, s.mode_dark);
        });
        ui.segmented(&mut self.form.side).small().aria_label(s.side).children(|group| {
            group.item(Side::Left, s.side_left);
            group.item(Side::Right, s.side_right);
        });
        let enlarge = ui.button(s.open_card).outline().response();
        if self.return_focus == Some(Subject::Draft) {
            self.return_focus = None;
            ui.focus(&enlarge);
        }
        if enlarge.clicked() {
            self.editor.editing = None;
            self.editor.hours = None;
            self.popout = Some(Subject::Draft);
            self.popout_focus = true;
            ui.request_repaint();
        }
        let empty = self.draft_photo().is_none();
        let label = if empty { s.photo_choose } else { s.photo_adjust };
        if ui.button(label).outline().loading(self.picking).clicked() {
            self.begin(ui, Region::Photo);
        }
        self.save_button(ui, Subject::Draft);
    }
}
