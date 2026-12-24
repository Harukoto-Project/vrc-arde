//! 通知の中身。デスクトップの通知ウィンドウと VR のオーバーレイで同じものを描く。

use std::time::{Duration, Instant};

use cpui::{IconName, Theme, Ui};

use crate::exchange::HOLD;
use crate::theme;

pub const WIDTH: f32 = 380.0;
pub const HEIGHT: f32 = 104.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Charging,
    Waiting,
    Success,
    Error,
}

#[derive(Clone)]
pub struct Notice {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub since: Instant,
}

impl Notice {
    pub fn new(kind: Kind, title: impl Into<String>, detail: impl Into<String>) -> Notice {
        Notice { kind, title: title.into(), detail: detail.into(), since: Instant::now() }
    }

    /// 表示を終えるまでの残り。次の知らせが来なくても消えるように上限を持つ
    pub fn remaining(&self) -> Duration {
        let limit = match self.kind {
            Kind::Charging => HOLD + Duration::from_secs(1),
            Kind::Waiting => Duration::from_secs(20),
            Kind::Success => Duration::from_secs(6),
            Kind::Error => Duration::from_secs(4),
        };
        limit.saturating_sub(self.since.elapsed())
    }

    /// 手を重ねている時間の割合
    pub fn progress(&self) -> f32 {
        (self.since.elapsed().as_secs_f32() / HOLD.as_secs_f32()).min(1.0)
    }
}

pub fn view(ui: &mut Ui<'_>, notice: &Notice) {
    let t = ui.theme();
    let card = ui.row().fill().px(20).gap(16).items_center().rounded(8).bg_surface().bordered();
    card.children(|ui| {
        match notice.kind {
            Kind::Success => {
                ui.icon(IconName::Check).text_color(t.success);
            }
            Kind::Error => {
                ui.icon(IconName::Close).text_color(t.danger);
            }
            Kind::Charging | Kind::Waiting => {
                ui.with_theme(Theme { accent: theme::accent_ink(&t), ..t }, |ui| {
                    ui.spinner();
                });
            }
        }
        ui.column().w_fill().gap(6).children(|ui| {
            ui.heading(&notice.title).truncate();
            if !notice.detail.is_empty() {
                ui.text(&notice.detail).muted().truncate();
            }
            if notice.kind == Kind::Charging {
                ui.progress(f64::from(notice.progress())).w_fill();
            }
        });
    });
}
