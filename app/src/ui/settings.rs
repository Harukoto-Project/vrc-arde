//! 設定: 1項目を1枚のカードにする。

use cpui::{IconName, Ui};

use super::Arde;
use super::widgets::{self, CONTROL_WIDTH, section, setting};
use crate::i18n::Lang;
use crate::notice::{Kind, Notice};

impl Arde {
    pub(super) fn settings_page(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        widgets::header(ui, s.nav_settings, |_| {});
        widgets::body(ui, |ui| self.settings_rows(ui));
    }

    fn settings_rows(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let mut config = self.config();
        let mut changed = false;

        section(ui, s.sec_general);
        let mut lang = self.lang;
        setting(ui, IconName::Globe, s.language, s.language_hint, |ui| {
            let options = Lang::ALL.map(|lang| (lang, lang.name()));
            ui.select(&mut lang, &options).w(CONTROL_WIDTH);
        });

        section(ui, s.sec_notifications);
        setting(ui, IconName::Monitor, s.desktop_notice, s.desktop_notice_hint, |ui| {
            changed |= ui.switch(&mut config.desktop_notice, "").aria_label(s.desktop_notice).changed();
        });
        setting(ui, IconName::Headphones, s.vr_notice, s.vr_notice_hint, |ui| {
            changed |= ui.switch(&mut config.vr_notice, "").aria_label(s.vr_notice).changed();
        });
        setting(ui, IconName::Bell, s.test_notice, s.test_notice_hint, |ui| {
            if ui.button(s.btn_test).outline().icon(IconName::Send).clicked() {
                self.notify(Some(Notice::new(Kind::Success, s.test_title, s.test_detail)));
            }
        });

        section(ui, s.sec_exchange);
        setting(ui, IconName::Flask, s.solo, s.solo_hint, |ui| {
            changed |= ui.switch(&mut config.solo, "").aria_label(s.solo).changed();
        });

        section(ui, s.sec_connection);
        setting(ui, IconName::Server, s.api_url, s.api_url_hint, |ui| {
            let input = ui.text_input(&mut self.api_url).w(CONTROL_WIDTH).aria_label(s.api_url);
            if input.lost_focus() {
                let url = self.api_url.trim().to_owned();
                if url != config.api {
                    self.update_config(|saved| saved.api = url);
                    self.server = None;
                    self.reload(|_| Ok(()));
                }
            }
        });

        section(ui, s.sec_blocked);
        let mut unblock = None;
        if self.blocks.is_empty() {
            setting(ui, IconName::Ban, s.blocked_empty, "", |_| {});
        }
        for block in &self.blocks {
            ui.key(block.id, |ui| {
                setting(ui, IconName::Ban, &block.name, "", |ui| {
                    if ui.button(s.unblock).outline().small().clicked() {
                        unblock = Some(block.id);
                    }
                });
            });
        }
        if let Some(id) = unblock {
            self.reload(move |api| api.unblock(id));
        }

        if changed {
            self.update_config(|saved| {
                saved.desktop_notice = config.desktop_notice;
                saved.vr_notice = config.vr_notice;
                saved.solo = config.solo;
            });
        }
        if lang != self.lang {
            self.set_lang(ui, lang);
        }
    }
}
