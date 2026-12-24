use cpui::{IconName, Ui};

use super::editor::Editor;
use super::widgets::{self, GUTTER};
use super::{Arde, Message, SIDEBAR};
use crate::config::Card;

pub const MAX_LINKS: usize = 5;
const FIELD_WIDTH: f32 = 340.0;
const CHROME_HEIGHT: f32 = 150.0;
const WIDE: f32 = 704.0;

pub fn cleaned(card: &Card) -> Card {
    Card {
        id: card.id.trim().to_owned(),
        name: card.name.trim().to_owned(),
        message: card.message.trim().to_owned(),
        links: card.links.iter().map(|link| link.trim().to_owned()).filter(|link| !link.is_empty()).collect(),
        vrchat: card.vrchat.trim().to_owned(),
        x: card.x.trim().to_owned(),
        environment: card.environment.trim().to_owned(),
        voice: card.voice.trim().to_owned(),
        language: card.language.trim().to_owned(),
        friend: card.friend.trim().to_owned(),
        avatar: card.avatar.trim().to_owned(),
        likes: card.likes.trim().to_owned(),
        dislikes: card.dislikes.trim().to_owned(),
        weekday: card.weekday,
        holiday: card.holiday,
        palette: card.palette,
        mode: card.mode,
        side: card.side,
    }
}

fn valid_id(id: &str) -> bool {
    (3..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn valid_link(link: &str) -> bool {
    let link = link.trim();
    link.is_empty() || (link.starts_with("https://") && link.len() <= 200)
}

fn field(ui: &mut Ui<'_>, label: &str, value: &mut String, max: usize) {
    ui.column().w_fill().gap(4).children(|ui| {
        ui.text(label).text_sm().muted();
        ui.text_input(value).max_length(max).w_fill().aria_label(label);
    });
}

fn group(ui: &mut Ui<'_>, content: impl FnOnce(&mut Ui<'_>)) {
    ui.column().w_fill().gap(12).children(content);
}

impl Arde {
    pub(super) fn profile_page(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let saved = self.config.lock().unwrap().card.clone();
        let registered = !saved.id.is_empty();
        let card = cleaned(&self.form);
        let dirty = card != cleaned(&saved) || self.photo_change.is_some();
        let valid = valid_id(&card.id) && !card.name.is_empty() && self.form.links.iter().all(|link| valid_link(link));

        widgets::header(ui, s.nav_profile, |ui| {
            if card.name.is_empty() && (registered || dirty) {
                ui.text(s.err_name).text_sm().muted();
            } else if dirty && registered {
                ui.text(s.unsaved).text_sm().muted();
            }
            if dirty && registered && ui.button(s.btn_revert).ghost().clicked() {
                self.form = saved.clone();
                self.form_error = None;
                self.editor = Editor::default();
                self.discard_photo_change();
            }
            let save = ui.button(s.btn_save).primary().icon(IconName::Save).loading(self.saving);
            if save.disabled(!dirty || !valid || self.picking).clicked() {
                self.editor.editing = None;
                self.editor.hours = None;
                self.save_card(card);
            }
        });
        if let Some(error) = &self.form_error {
            ui.column().w_fill().px(GUTTER).pb(8).children(|ui| {
                ui.alert(s.error(error)).danger();
            });
        }

        let (window_width, window_height) = ui.window_size();
        let content = window_width - SIDEBAR - GUTTER * 2.0;
        let width = content.min((window_height - CHROME_HEIGHT) * 16.0 / 9.0);
        let body = widgets::body(ui, |ui| {
            if !registered {
                ui.column().w(FIELD_WIDTH).pb(16).children(|ui| self.identity_fields(ui));
            }
            ui.column().w_fill().gap(12).children(|ui| {
                self.card_editor(ui, width);
                self.card_controls(ui, width);
            });
            if content < WIDE {
                ui.column().w_fill().pt(24).gap(24).children(|ui| {
                    if registered {
                        self.identity_fields(ui);
                    }
                    self.link_fields(ui);
                });
            } else {
                ui.row().w_fill().pt(24).gap(24).children(|ui| {
                    if registered {
                        ui.column().w(FIELD_WIDTH).children(|ui| self.identity_fields(ui));
                    }
                    ui.column().w(FIELD_WIDTH).children(|ui| self.link_fields(ui));
                });
            }
            if registered {
                ui.column().w_fill().pt(24).children(|ui| self.danger_zone(ui));
            }
        });
        self.editor.viewport = ui.scroll_viewport(&body);
    }

    fn identity_fields(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let danger = ui.theme().danger;
        let id_error = !self.form.id.is_empty() && !valid_id(self.form.id.trim());
        let registered = !self.config.lock().unwrap().card.id.is_empty();
        group(ui, |ui| {
            ui.column().w_fill().gap(4).children(|ui| {
                let label = format!("{} *", s.field_id);
                ui.text(&label).text_sm().muted();
                ui.text_input(&mut self.form.id).max_length(32).w_fill().aria_label(s.field_id);
                let hint = ui.text(if id_error { s.err_id } else { s.help_id }).text_sm().w_fill();
                if id_error {
                    hint.text_color(danger);
                } else {
                    hint.muted();
                }
            });
            if !registered {
                field(ui, s.field_invite, &mut self.invite, 200);
                ui.text(s.help_invite).text_sm().muted().w_fill();
            }
        });
    }

    fn link_fields(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let danger = ui.theme().danger;
        let link_error = self.form.links.iter().any(|link| !valid_link(link));
        group(ui, |ui| {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text(s.field_links).text_sm().muted().w_fill();
                let full = self.form.links.len() >= MAX_LINKS;
                if ui.button(s.add_link).outline().small().icon(IconName::Plus).disabled(full).clicked() {
                    self.form.links.push(String::new());
                }
            });
            let mut remove = None;
            for (index, link) in self.form.links.iter_mut().enumerate() {
                ui.key(index, |ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.text_input(link).placeholder("https://").aria_label(s.field_links).w_fill();
                        let button = ui.button("").ghost().icon(IconName::Close);
                        if button.aria_label(s.remove_link).tooltip(s.remove_link).clicked() {
                            remove = Some(index);
                        }
                    });
                });
            }
            if let Some(index) = remove {
                self.form.links.remove(index);
            }
            let hint = ui.text(if link_error { s.err_link } else { s.help_links }).text_sm().w_fill();
            if link_error {
                hint.text_color(danger);
            } else {
                hint.muted();
            }
        });
    }

    fn danger_zone(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        group(ui, |ui| {
            ui.text(s.delete_card_hint).text_sm().muted().w_fill();
            if ui.button(s.delete_card).outline().icon(IconName::Trash).clicked() {
                ui.open_dialog("delete-card");
            }
        });
        let dialog = ui.alert_dialog("delete-card", s.delete_card_question).description(s.delete_card_detail);
        if dialog.confirm(s.btn_delete).danger().confirmed() {
            self.saving = true;
            self.spawn(|api| Message::CardDeleted(api.delete_card()));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_matches_server_rules() {
        assert!(valid_id("abc_-9"));
        assert!(!valid_id("ab"));
        assert!(!valid_id("Abc"));
        assert!(valid_link(""));
        assert!(!valid_link("http://example.com"));
    }

    #[test]
    fn empty_link_rows_are_not_saved() {
        let card = Card { links: vec![" ".into(), " https://a.example ".into()], ..Card::default() };
        assert_eq!(cleaned(&card).links, ["https://a.example"]);
    }
}
