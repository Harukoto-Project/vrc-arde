//! プロフィール: 上の名刺で結果を確かめながら、下のカードで入力する。

use cpui::{IconName, Ui};

use super::widgets::{self, CONTROL_WIDTH, Face};
use super::{Arde, Message};
use crate::config::Card;

pub const MAX_LINKS: usize = 5;

/// 空のリンク欄や前後の空白を除いた、保存する形
pub fn cleaned(card: &Card) -> Card {
    Card {
        id: card.id.trim().to_owned(),
        name: card.name.trim().to_owned(),
        message: card.message.trim().to_owned(),
        links: card.links.iter().map(|link| link.trim().to_owned()).filter(|link| !link.is_empty()).collect(),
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

impl Arde {
    pub(super) fn profile_page(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let saved = self.config.lock().unwrap().card.clone();
        let registered = !saved.id.is_empty();
        let card = cleaned(&self.form);
        let dirty = card != cleaned(&saved);
        let valid = valid_id(&card.id) && !card.name.is_empty() && self.form.links.iter().all(|link| valid_link(link));

        widgets::header(ui, s.nav_profile, |ui| {
            if dirty && registered {
                ui.text(s.unsaved).text_sm().muted();
                if ui.button(s.btn_revert).ghost().clicked() {
                    self.form = saved.clone();
                    self.form_error = None;
                }
            }
            if ui.button(s.btn_save).primary().icon(IconName::Save).loading(self.saving).disabled(!dirty || !valid).clicked() {
                let card = card.clone();
                let invite = self.invite.trim().to_owned();
                self.saving = true;
                self.form_error = None;
                self.spawn(move |api| {
                    let result = api.put_card(&card, &invite);
                    Message::Saved(card, result)
                });
            }
        });

        widgets::body(ui, |ui| {
            if let Some(error) = &self.form_error {
                ui.alert(s.error(error)).danger();
            }
            widgets::group(ui, |ui| {
                let face = Face {
                    id: &self.form.id,
                    name: &self.form.name,
                    message: &self.form.message,
                    links: &self.form.links,
                };
                widgets::card_preview(ui, s, &face);
            });
            self.profile_fields(ui);
            self.link_fields(ui);
            if registered {
                widgets::section(ui, s.delete_card);
                self.danger_zone(ui);
            } else {
                widgets::setting(ui, IconName::Key, s.field_invite, s.help_invite, |ui| {
                    ui.text_input(&mut self.invite).w(CONTROL_WIDTH).aria_label(s.field_invite);
                });
            }
        });
    }

    fn profile_fields(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let danger = ui.theme().danger;
        let id_error = !self.form.id.is_empty() && !valid_id(self.form.id.trim());
        let (hint, color) = if id_error { (s.err_id, Some(danger)) } else { (s.help_id, None) };
        widgets::group(ui, |ui| {
            widgets::line(ui, IconName::AtSign, &format!("{} *", s.field_id), hint, color, |ui| {
                ui.text_input(&mut self.form.id).max_length(32).w(CONTROL_WIDTH).aria_label(s.field_id);
            });
        });
        widgets::setting(ui, IconName::User, &format!("{} *", s.field_name), "", |ui| {
            ui.text_input(&mut self.form.name).max_length(64).w(CONTROL_WIDTH).aria_label(s.field_name);
        });
        widgets::setting(ui, IconName::MessageCircle, s.field_message, "", |ui| {
            ui.text_input(&mut self.form.message).max_length(200).w(CONTROL_WIDTH).aria_label(s.field_message);
        });
    }

    /// 設定アプリの展開カードのように、見出しの下へリンクの行を足していく
    fn link_fields(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let danger = ui.theme().danger;
        let link_error = self.form.links.iter().any(|link| !valid_link(link));
        let (hint, color) = if link_error { (s.err_link, Some(danger)) } else { (s.help_links, None) };
        widgets::group(ui, |ui| {
            widgets::line(ui, IconName::Link, s.field_links, hint, color, |ui| {
                let full = self.form.links.len() >= MAX_LINKS;
                if ui.button(s.add_link).outline().icon(IconName::Plus).disabled(full).clicked() {
                    self.form.links.push(String::new());
                }
            });
            let mut remove = None;
            for (index, link) in self.form.links.iter_mut().enumerate() {
                ui.key(index, |ui| {
                    ui.separator();
                    ui.row().w_fill().pl(52).pr(16).py(8).gap(8).items_center().children(|ui| {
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
        });
    }

    fn danger_zone(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        widgets::setting(ui, IconName::Trash, s.delete_card, s.delete_card_hint, |ui| {
            if ui.button(s.btn_delete).danger().clicked() {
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
