//! ホーム: 自分の名刺、交換の操作、接続の診断、最近の出来事。

use cpui::{IconName, Ui};

use super::widgets::{self, Face};
use super::{Arde, Page};
use crate::api::Error;
use crate::exchange::{HOLD, Phase};

impl Arde {
    pub(super) fn home_page(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        widgets::header(ui, s.nav_home, |_| {});

        widgets::body(ui, |ui| {
            self.hero(ui);
            self.exchange_panel(ui);
            widgets::section(ui, s.connection);
            self.connection_panel(ui);
            widgets::section(ui, s.activity);
            self.activity_panel(ui);
        });
    }

    /// 設定アプリの「システム」の先頭と同じ、小さい絵と名前の帯
    fn hero(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let t = ui.theme();
        let card = self.config.lock().unwrap().card.clone();
        let face = Face { id: &card.id, name: &card.name, message: &card.message, links: &card.links };
        let name = face.name_or(s);
        ui.row().w_fill().pb(16).gap(16).items_center().children(|ui| {
            // 名刺の小さい絵(91:55)
            ui.row().w(106).h(64).center().bg_surface().border(1, t.border).rounded(4).children(|ui| {
                ui.avatar(name);
            });
            ui.column().w_fill().gap(2).children(|ui| {
                ui.text(name).text_size(16.0).font_semibold().truncate();
                if !card.id.is_empty() {
                    ui.text(format_args!("@{}", card.id)).text_sm().muted().truncate();
                }
                let label = if card.id.is_empty() { s.btn_create_card } else { s.btn_edit };
                if ui.button(label).link().small().clicked() {
                    self.page = Page::Profile;
                }
            });
            let count = s.book_subtitle.replace("{}", &self.cards.len().to_string());
            if ui.button(count).ghost().icon(IconName::Users).clicked() {
                self.page = Page::Book;
                self.reload(|_| Ok(()));
            }
        });
    }

    fn exchange_panel(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let has_card = !self.config.lock().unwrap().card.id.is_empty();
        let (title, hint) = match self.phase {
            Phase::Idle if !has_card => (s.exchange_idle, s.hint_no_card),
            Phase::Idle => (s.exchange_idle, s.hint_idle),
            Phase::Holding => (s.exchange_holding, s.hint_holding),
            Phase::Waiting => (s.exchange_waiting, s.hint_waiting),
            Phase::Result => (s.exchange_done, s.hint_done),
        };
        widgets::group(ui, |ui| {
            widgets::line(ui, IconName::ArrowLeftRight, title, hint, None, |ui| {
                if !has_card {
                    if ui.button(s.btn_create_card).primary().icon(IconName::Plus).clicked() {
                        self.page = Page::Profile;
                    }
                } else if self.phase == Phase::Waiting {
                    if ui.button(s.btn_cancel).outline().clicked()
                        && let Some(engine) = &self.engine
                    {
                        engine.cancel();
                    }
                } else if ui.button(s.btn_exchange).primary().disabled(self.phase == Phase::Result).clicked()
                    && let Some(engine) = &self.engine
                {
                    engine.confirm();
                }
            });
            // 高さを固定して、状態が変わっても下のカードが動かないようにする
            ui.column().w_fill().h(8).px(16).justify_center().children(|ui| match self.phase {
                Phase::Holding => {
                    let held = self.holding_since.map_or(0.0, |since| since.elapsed().as_secs_f64());
                    ui.progress((held / HOLD.as_secs_f64()).min(1.0)).w_fill();
                    ui.request_repaint();
                }
                Phase::Waiting => {
                    ui.progress(None).w_fill();
                }
                Phase::Idle | Phase::Result => {}
            });
        });
    }

    fn connection_panel(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let t = ui.theme();

        let (state, color, help) = match &self.port_error {
            Some((port, _)) => (s.state_port_busy, t.danger, s.port_busy.replace("{}", &port.to_string())),
            None => (s.state_listening, t.success, String::new()),
        };
        widgets::setting(ui, IconName::Plug, s.conn_osc, &help, |ui| widgets::status(ui, state, color));

        let (state, color, help) = if self.avatar {
            (s.state_connected, t.success, "")
        } else {
            (s.state_no_data, t.warning, s.help_avatar)
        };
        widgets::setting(ui, IconName::User, s.conn_avatar, help, |ui| widgets::status(ui, state, color));

        let (state, color, help) = match &self.server {
            None => (s.state_checking, t.muted_foreground, String::new()),
            Some(Ok(())) => (s.state_connected, t.success, String::new()),
            Some(Err(error)) => (s.state_unreachable, t.danger, s.error(&Error::Network(error.clone()))),
        };
        widgets::setting(ui, IconName::Server, s.conn_server, &help, |ui| widgets::status(ui, state, color));
    }

    fn activity_panel(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let t = ui.theme();
        widgets::group(ui, |ui| {
            if self.activity.is_empty() {
                widgets::line(ui, IconName::History, s.activity_empty, "", None, |_| {});
                return;
            }
            for (index, (time, entry)) in self.activity.iter().enumerate() {
                ui.key(index, |ui| {
                    if index > 0 {
                        ui.separator();
                    }
                    let (icon, color) =
                        if entry.is_error() { (IconName::Warning, t.danger) } else { (IconName::History, t.foreground) };
                    ui.row().w_fill().min_h(48).px(16).py(8).gap(16).items_center().children(|ui| {
                        ui.icon(icon).size(20).text_color(color);
                        ui.text(entry.text(s)).text_color(color).w_fill();
                        ui.text(time).text_sm().muted();
                    });
                });
            }
        });
    }
}
