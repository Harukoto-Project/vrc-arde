
use cpui::{FileDialog, IconName, Ui};

use super::preview::Subject;
use super::widgets::{self, GUTTER};
use super::{Arde, Message, PHOTO_DIALOG, SIDEBAR};
use crate::config::{Card, Hours, Mode, Palette, Side};

pub const MAX_LINKS: usize = 5;
const FORM_WIDTH: f32 = 340.0;
const WIDE: f32 = 820.0;

/// 空のリンク欄や前後の空白を除いた、保存する形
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

/// サーバー(api/src/index.ts の parseCard)と同じ条件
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
            if dirty && registered {
                ui.text(s.unsaved).text_sm().muted();
                if ui.button(s.btn_revert).ghost().clicked() {
                    self.form = saved.clone();
                    self.form_error = None;
                    self.discard_photo_change();
                }
            }
            let save = ui.button(s.btn_save).primary().icon(IconName::Save).loading(self.saving);
            if save.disabled(!dirty || !valid || self.picking).clicked() {
                self.save_card(card);
            }
        });
        if let Some(error) = &self.form_error {
            ui.column().w_fill().px(GUTTER).pb(8).children(|ui| {
                ui.alert(s.error(error)).danger();
            });
        }

        let content = ui.window_size().0 - SIDEBAR;
        if content < WIDE {
            widgets::body(ui, |ui| {
                self.stage(ui, content - GUTTER * 2.0);
                ui.column().w_fill().pt(20).gap(24).children(|ui| self.profile_form(ui, registered));
            });
            return;
        }
        const GAP: f32 = 24.0;
        const SCROLLBAR: f32 = 12.0;
        let width = content - GUTTER * 2.0 - GAP - FORM_WIDTH - SCROLLBAR;
        ui.row().fill().pl(GUTTER).pr(GUTTER).gap(GAP).children(|ui| {
            ui.scroll().w(width).h_fill().children(|ui| {
                ui.column().w(width).pb(GUTTER).children(|ui| self.stage(ui, width));
            });
            ui.scroll().w(FORM_WIDTH + SCROLLBAR).h_fill().children(|ui| {
                let form = ui.column().w_fill().pl(2).pr(SCROLLBAR).pb(GUTTER).gap(24);
                form.children(|ui| self.profile_form(ui, registered));
            });
        });
    }

    fn stage(&mut self, ui: &mut Ui<'_>, width: f32) {
        let s = self.lang.strings();
        ui.column().w_fill().gap(12).children(|ui| {
            self.preview(ui, Subject::Draft, width);
            ui.flow().w(width.floor()).gap(12).items_center().children(|ui| {
                ui.segmented(&mut self.form.palette).small().aria_label(s.palette).children(|group| {
                    group.item(Palette::Cyan, s.palette_cyan);
                    group.item(Palette::Coral, s.palette_coral);
                    group.item(Palette::Mint, s.palette_mint);
                    group.item(Palette::Lilac, s.palette_lilac);
                });
                ui.segmented(&mut self.form.mode).small().aria_label(s.mode).children(|group| {
                    group.item(Mode::Light, s.mode_light);
                    group.item(Mode::Dark, s.mode_dark);
                });
                ui.segmented(&mut self.form.side).small().aria_label(s.side).children(|group| {
                    group.item(Side::Left, s.side_left);
                    group.item(Side::Right, s.side_right);
                });
                self.save_button(ui, Subject::Draft);
            });
        });
    }

    fn profile_form(&mut self, ui: &mut Ui<'_>, registered: bool) {
        let s = self.lang.strings();
        group(ui, |ui| self.photo_field(ui));
        self.name_fields(ui);
        group(ui, |ui| field(ui, s.field_message, &mut self.form.message, 200));
        group(ui, |ui| {
            field(ui, s.card_env, &mut self.form.environment, 64);
            field(ui, s.card_voice, &mut self.form.voice, 64);
            field(ui, s.card_language, &mut self.form.language, 64);
            field(ui, s.card_friend, &mut self.form.friend, 64);
            field(ui, s.card_avatar, &mut self.form.avatar, 64);
        });
        group(ui, |ui| {
            self.hours_field(ui, s.card_weekday, |card| &mut card.weekday, Hours { start: 21, end: 0 });
            self.hours_field(ui, s.card_holiday, |card| &mut card.holiday, Hours { start: 20, end: 2 });
        });
        group(ui, |ui| {
            field(ui, s.card_likes, &mut self.form.likes, 120);
            field(ui, s.card_dislikes, &mut self.form.dislikes, 120);
        });
        self.link_fields(ui);
        if registered {
            self.danger_zone(ui);
        } else {
            group(ui, |ui| {
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text(s.field_invite).text_sm().muted();
                    ui.text_input(&mut self.invite).w_fill().aria_label(s.field_invite);
                    ui.text(s.help_invite).text_sm().muted().w_fill();
                });
            });
        }
    }

    fn photo_field(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        ui.row().w_fill().gap(8).items_center().children(|ui| {
            if ui.button(s.photo_choose).outline().icon(IconName::User).loading(self.picking).clicked() {
                let dialog = FileDialog::open_file().filter(s.photo_filter, &["png", "jpg", "jpeg", "webp"]);
                ui.show_file_dialog(PHOTO_DIALOG, dialog);
            }
            let empty = self.draft_photo().is_none() && !self.picking;
            if ui.button(s.photo_remove).ghost().disabled(empty).clicked() {
                self.remove_photo();
            }
        });
    }

    fn name_fields(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let danger = ui.theme().danger;
        let id_error = !self.form.id.is_empty() && !valid_id(self.form.id.trim());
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
            ui.column().w_fill().gap(4).children(|ui| {
                ui.text(format_args!("{} *", s.field_name)).text_sm().muted();
                ui.text_input(&mut self.form.name).max_length(64).w_fill().aria_label(s.field_name);
            });
            field(ui, s.field_vrchat, &mut self.form.vrchat, 64);
            field(ui, s.field_x, &mut self.form.x, 64);
        });
    }

    fn hours_field(&mut self, ui: &mut Ui<'_>, label: &str, value: fn(&mut Card) -> &mut Option<Hours>, initial: Hours) {
        let s = self.lang.strings();
        let current = *value(&mut self.form);
        let mut on = current.is_some();
        let mut hours = current.unwrap_or(initial);
        let options: Vec<(u8, String)> = (0..24).map(|hour| (hour, format!("{hour}:00"))).collect();
        ui.key(label, |ui| {
            ui.column().w_fill().gap(4).children(|ui| {
                ui.switch(&mut on, label);
                ui.row().w_fill().gap(8).items_center().disabled(!on).children(|ui| {
                    ui.select(&mut hours.start, &options).w_fill().aria_label(format_args!("{label} {}", s.hour_start));
                    ui.text("–").muted();
                    ui.select(&mut hours.end, &options).w_fill().aria_label(format_args!("{label} {}", s.hour_end));
                });
            });
        });
        *value(&mut self.form) = on.then_some(hours);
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
