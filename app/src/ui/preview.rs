use cpui::accesskit::Role;
use cpui::{Bitmap, Color, CursorIcon, FileDialog, IconName, Key, Place, Rect, StrokeStyle, Theme, Ui};

use super::{Arde, font_kind, profile};
use crate::card;
use crate::export;
use crate::photo::Shot;
use crate::theme::theme;

pub const SAVE_DIALOG: &str = "save-image";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Subject {
    Draft,
    Saved,
    Received(i64),
}

impl Arde {
    pub(super) fn card_image(&mut self, subject: Subject) -> Option<(Bitmap, String)> {
        let (card, photo) = match subject {
            Subject::Draft => (profile::cleaned(&self.form), self.draft_photo().cloned()),
            Subject::Saved => (self.config.lock().unwrap().card.clone(), self.photo.clone()),
            Subject::Received(id) => {
                let card = self.cards.iter().find(|encounter| encounter.id == id)?.card.card.clone();
                let photo = self.received.get(&id).and_then(|photo| photo.bitmap.clone());
                (card, photo.map(Shot::new))
            }
        };
        let bitmap = self.renderer.bitmap(&card, photo.as_ref(), self.lang, card::Look::default());
        Some((bitmap, card.name))
    }

    pub(super) fn preview(&mut self, ui: &mut Ui<'_>, subject: Subject, width: f32) {
        let s = self.lang.strings();
        let Some((bitmap, _)) = self.card_image(subject) else { return };
        let width = width.max(1.0).floor();
        let height = (width * card::HEIGHT as f32 / card::WIDTH as f32).round();
        ui.stack().w(width).h(height).children(|ui| {
            ui.image(&bitmap).size(width, height);
            let area = ui.canvas(width, height).keys(&[Key::Enter, Key::Space]).aria_role(Role::Button).aria_label(s.open_card);
            let response = area.paint(|p| {
                let color = p.theme().border;
                let mut outline = cpui::Path::new();
                outline.rounded_rect(Rect::new(0.5, 0.5, width - 1.0, height - 1.0), 0.0);
                p.stroke_path(&outline, StrokeStyle::new(1.0), color);
            });
            if response.hovered() {
                ui.set_cursor(CursorIcon::Pointer);
            }
            if self.return_focus == Some(subject) {
                self.return_focus = None;
                ui.focus(&response);
            }
            let pressed = ui.key_pressed_on(&response, Key::Enter) || ui.key_pressed_on(&response, Key::Space);
            if response.clicked() || pressed {
                self.popout = Some(subject);
                self.popout_focus = true;
                ui.request_repaint();
            }
        });
    }

    pub(super) fn save_button(&mut self, ui: &mut Ui<'_>, subject: Subject) {
        let s = self.lang.strings();
        if ui.button(s.save_image).outline().icon(IconName::Save).clicked()
            && let Some((bitmap, name)) = self.card_image(subject)
        {
            self.export = Some(bitmap);
            let dialog = FileDialog::save_file().file_name(export::file_name(&name)).filter("PNG", &["png"]);
            ui.show_file_dialog(SAVE_DIALOG, dialog);
        }
    }

    fn close_popout(&mut self, ui: &mut Ui<'_>) {
        self.return_focus = self.popout.take();
        ui.request_repaint();
    }

    pub(super) fn popout(&mut self, ui: &mut Ui<'_>) {
        const MARGIN: f32 = 32.0;
        const TOOLBAR: f32 = 48.0;
        let Some(subject) = self.popout else { return };
        let s = self.lang.strings();
        let Some((bitmap, _)) = self.card_image(subject).filter(|_| !ui.key_pressed(Key::Escape)) else {
            self.close_popout(ui);
            return;
        };
        let (window_width, window_height) = ui.window_size();
        let width = (window_width - MARGIN * 2.0)
            .min((window_height - MARGIN * 2.0 - TOOLBAR) * card::WIDTH as f32 / card::HEIGHT as f32)
            .min(card::WIDTH as f32 / ui.scale_factor())
            .max(1.0)
            .floor();
        let height = (width * card::HEIGHT as f32 / card::WIDTH as f32).round();
        let overlay = ui.overlay(Place::Fill).font(font_kind(self.lang));
        overlay.children(|ui| {
            ui.with_theme(theme(Theme::dark()), |ui| {
                ui.stack().w(window_width).h(window_height).children(|ui| {
                    let backdrop = ui.canvas(window_width, window_height).paint(|p| {
                        let full = Rect::new(0.0, 0.0, window_width, window_height);
                        p.rect(full, Color::hex(0x050507).alpha(0.92));
                    });
                    if backdrop.clicked() {
                        self.close_popout(ui);
                    }
                    ui.column().w(window_width).h(window_height).p(MARGIN).gap(8).items_center().justify_center().children(|ui| {
                        ui.row().w(width).h(TOOLBAR - 8.0).gap(8).items_center().justify_end().children(|ui| {
                            self.save_button(ui, subject);
                            let button = ui.button("").ghost().icon(IconName::Close);
                            let close = button.aria_label(s.close).tooltip(s.close).response();
                            if self.popout_focus {
                                self.popout_focus = false;
                                ui.focus(&close);
                            }
                            if close.clicked() {
                                self.close_popout(ui);
                            }
                        });
                        ui.stack().w(width).h(height).children(|ui| {
                            ui.image(&bitmap).size(width, height).alt(s.open_card);
                            ui.canvas(width, height).paint(|_| {});
                        });
                    });
                });
            });
        });
    }
}
