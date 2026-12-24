//! 複数のページで使う部品。Windows の設定アプリのように、横幅いっぱいのカードを縦に積む。

use std::process::Command;

use cpui::{Color, IconName, Response, Ui};

/// 本文の左右の余白
pub const GUTTER: f32 = 32.0;
/// 右側に置く入力欄の幅
pub const CONTROL_WIDTH: f32 = 260.0;

/// ページの見出し。右側に、そのページの主な操作を置く
pub fn header(ui: &mut Ui<'_>, title: &str, actions: impl FnOnce(&mut Ui<'_>)) {
    ui.row().w_fill().px(GUTTER).pt(24).pb(16).gap(12).items_center().children(|ui| {
        ui.title(title).text_size(28.0);
        ui.spacer();
        actions(ui);
    });
}

/// 見出しの下のスクロール領域
pub fn body(ui: &mut Ui<'_>, content: impl FnOnce(&mut Ui<'_>)) -> Response {
    let (_, area) = ui.scroll().fill().children_with_response(|ui| {
        ui.column().w_fill().px(GUTTER).pb(GUTTER).gap(4).children(content);
    });
    area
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
