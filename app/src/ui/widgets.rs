//! 複数のページで使う部品。Windows の設定アプリのように、横幅いっぱいのカードを縦に積む。

use std::process::Command;

use cpui::{Color, IconName, Ui};

use crate::i18n::Strings;

/// 本文の左右の余白
pub const GUTTER: f32 = 32.0;
/// 右側に置く入力欄の幅
pub const CONTROL_WIDTH: f32 = 260.0;

/// 名刺の大きさ(91mm × 55mm)
const CARD_WIDTH: f32 = 364.0;
const CARD_HEIGHT: f32 = 220.0;

/// ページの見出し。右側に、そのページの主な操作を置く
pub fn header(ui: &mut Ui<'_>, title: &str, actions: impl FnOnce(&mut Ui<'_>)) {
    ui.row().w_fill().px(GUTTER).pt(24).pb(16).gap(12).items_center().children(|ui| {
        ui.title(title).text_size(28.0);
        ui.spacer();
        actions(ui);
    });
}

/// 見出しの下のスクロール領域
pub fn body(ui: &mut Ui<'_>, content: impl FnOnce(&mut Ui<'_>)) {
    ui.scroll().fill().children(|ui| {
        ui.column().w_fill().px(GUTTER).pb(GUTTER).gap(4).children(content);
    });
}

pub fn section(ui: &mut Ui<'_>, title: &str) {
    ui.row().w_fill().pt(20).pb(4).children(|ui| {
        ui.text(title).font_semibold();
    });
}

/// カード。中身は縦に積む
pub fn group(ui: &mut Ui<'_>, content: impl FnOnce(&mut Ui<'_>)) {
    let t = ui.theme();
    ui.column().w_fill().bg_surface().border(1, t.border).rounded(4).children(content);
}

/// カードの中の1行: アイコン、題名と説明、右に操作
pub fn line(ui: &mut Ui<'_>, icon: IconName, title: &str, hint: &str, hint_color: Option<Color>, control: impl FnOnce(&mut Ui<'_>)) {
    let t = ui.theme();
    ui.row().w_fill().min_h(68).px(16).py(12).gap(16).items_center().children(|ui| {
        ui.icon(icon).size(20).text_color(t.foreground);
        ui.column().w_fill().gap(2).children(|ui| {
            ui.text(title).w_fill();
            if !hint.is_empty() {
                ui.text(hint).text_sm().text_color(hint_color.unwrap_or(t.muted_foreground)).w_fill();
            }
        });
        control(ui);
    });
}

/// 1行だけのカード
pub fn setting(ui: &mut Ui<'_>, icon: IconName, title: &str, hint: &str, control: impl FnOnce(&mut Ui<'_>)) {
    group(ui, |ui| line(ui, icon, title, hint, None, control));
}

/// 色の点と状態の文字
pub fn status(ui: &mut Ui<'_>, state: &str, color: Color) {
    ui.row().gap(8).items_center().children(|ui| {
        ui.column().w(8).h(8).rounded_full().bg(color).children(|_| {});
        ui.text(state).muted();
    });
}

pub struct Face<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub message: &'a str,
    pub links: &'a [String],
}

impl Face<'_> {
    pub fn name_or<'a>(&'a self, s: &'a Strings) -> &'a str {
        if self.name.trim().is_empty() { s.name_placeholder } else { self.name }
    }
}

/// 名刺そのもの。横幅いっぱいの枠の中央に、実物の比率で置く
pub fn card_preview(ui: &mut Ui<'_>, s: &Strings, face: &Face<'_>) {
    let t = ui.theme();
    let name = face.name_or(s);
    ui.column().w_fill().py(20).items_center().children(|ui| {
        let card = ui.column().w(CARD_WIDTH).h(CARD_HEIGHT).p(20).gap(8).bg(t.background).border(1, t.border).rounded(8);
        card.children(|ui| {
            ui.row().w_fill().gap(12).items_center().children(|ui| {
                ui.avatar(name);
                ui.column().w_fill().gap(2).children(|ui| {
                    ui.text(name).text_size(22.0).font_bold().truncate();
                    if !face.id.is_empty() {
                        ui.text(format_args!("@{}", face.id)).muted().truncate();
                    }
                });
            });
            if !face.message.is_empty() {
                ui.text(face.message).line_clamp(2);
            }
            ui.spacer();
            // 名刺に収まるのは3件まで
            for link in face.links.iter().filter(|link| !link.trim().is_empty()).take(3) {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.icon(IconName::Link).size(12).text_color(t.accent);
                    ui.text(link.trim_start_matches("https://")).text_sm().muted().truncate();
                });
            }
        });
    });
}

pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    }
}

/// サーバーの日時(UTC)をこのPCの時刻にする
pub fn local_time(at: &str) -> String {
    let utc = if at.ends_with('Z') { at.to_owned() } else { format!("{}Z", at.replace(' ', "T")) };
    utc.parse::<jiff::Timestamp>().map_or_else(
        |_| at.to_owned(),
        |time| time.to_zoned(jiff::tz::TimeZone::system()).strftime("%Y/%m/%d %H:%M").to_string(),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn sqlite_and_iso_times_are_read_as_utc() {
        assert_eq!(super::local_time("2026-12-24 10:00:00"), super::local_time("2026-12-24T10:00:00Z"));
    }
}
