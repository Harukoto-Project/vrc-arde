//! 名刺帳: 一覧の行を押すと、その下に中身が開く。

use cpui::{IconName, Ui};

use super::preview::Subject;
use super::widgets::{self, GUTTER};
use super::{Arde, SIDEBAR, Toast};
use crate::api::Encounter;

#[derive(Clone, Copy, PartialEq)]
pub enum Sort {
    Newest,
    Name,
}

/// 検索と並べ替えをかけた一覧
pub fn visible<'a>(cards: &'a [Encounter], query: &str, sort: Sort) -> Vec<&'a Encounter> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<&Encounter> = cards
        .iter()
        .filter(|encounter| {
            let card = &encounter.card;
            query.is_empty()
                || [&card.name, &card.id, &card.message, &card.vrc_name].iter().any(|text| text.to_lowercase().contains(&query))
        })
        .collect();
    match sort {
        Sort::Newest => found.sort_by_key(|encounter| std::cmp::Reverse(encounter.id)),
        Sort::Name => found.sort_by_cached_key(|encounter| encounter.card.name.to_lowercase()),
    }
    found
}

impl Arde {
    pub(super) fn book_page(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        widgets::header(ui, s.nav_book, |ui| {
            if ui.button(s.reload).outline().icon(IconName::Refresh).loading(self.loading).clicked() {
                self.reload(|_| Ok(()));
            }
        });
        if !self.cards.is_empty() {
            ui.column().w_fill().px(GUTTER).pb(8).gap(8).children(|ui| {
                ui.text_input(&mut self.search).placeholder(s.search).icon(IconName::Search).clearable().w_fill();
                ui.segmented(&mut self.sort).small().w_fill().children(|group| {
                    group.item(Sort::Newest, s.sort_new);
                    group.item(Sort::Name, s.sort_name);
                });
            });
        }
        widgets::body(ui, |ui| {
            if let Some(error) = &self.cards_error {
                ui.alert(s.error(error)).danger();
            }
            if self.cards.is_empty() {
                widgets::group(ui, |ui| {
                    ui.column().w_fill().py(48).items_center().children(|ui| {
                        ui.empty(s.book_empty).icon(IconName::Inbox).description(s.book_empty_hint);
                    });
                });
            } else {
                self.card_list(ui);
            }
        });
    }

    /// 設定アプリの展開カードのように、押した行の下に中身を開く
    fn card_list(&mut self, ui: &mut Ui<'_>) {
        let s = self.lang.strings();
        let t = ui.theme();
        let found: Vec<Encounter> = visible(&self.cards, &self.search, self.sort).into_iter().cloned().collect();
        if found.is_empty() {
            widgets::setting(ui, IconName::Search, s.no_results, "", |_| {});
            return;
        }
        for encounter in found {
            let card = &encounter.card;
            let open = self.selected == Some(encounter.id);
            ui.key(encounter.id, |ui| {
                widgets::group(ui, |ui| {
                    let row = ui.row().w_fill().min_h(68).px(16).py(12).gap(16).items_center().rounded(4);
                    let (_, response) = row.hover(|style| style.bg(t.muted)).children_with_response(|ui| {
                        ui.avatar(&card.name);
                        ui.column().w_fill().gap(2).children(|ui| {
                            ui.text(&card.name).truncate();
                            let date = widgets::local_time(&encounter.at);
                            ui.text(format_args!("@{}  {date}", card.id)).text_sm().muted().truncate();
                        });
                        let chevron = if open { IconName::ChevronUp } else { IconName::ChevronDown };
                        ui.icon(chevron).size(16).text_color(t.foreground);
                    });
                    if response.clicked() {
                        self.selected = (!open).then_some(encounter.id);
                        if !open {
                            self.fetch_received_photo(encounter.id);
                        }
                    }
                    if open {
                        self.card_detail(ui, &encounter);
                    }
                });
            });
        }
    }

    fn card_detail(&mut self, ui: &mut Ui<'_>, encounter: &Encounter) {
        let s = self.lang.strings();
        let card = &encounter.card;
        let mut copied = false;

        ui.separator();
        let (window_width, window_height) = ui.window_size();
        let width = (window_width - SIDEBAR - GUTTER * 2.0 - 34.0).min((window_height - 280.0) * 16.0 / 9.0);
        ui.column().w_fill().py(16).gap(8).items_center().children(|ui| {
            self.preview(ui, Subject::Received(encounter.id), width);
            self.save_button(ui, Subject::Received(encounter.id));
        });

        ui.separator();
        detail(ui, s.field_id, &format!("@{}", card.id), |ui| {
            if ui.button("").ghost().icon(IconName::Copy).aria_label(s.copy_id).tooltip(s.copy_id).clicked() {
                ui.copy_text(&card.id);
                copied = true;
            }
        });
        if !card.vrc_name.is_empty() {
            ui.separator();
            detail(ui, s.vrc_name, &card.vrc_name, |_| {});
        }
        ui.separator();
        detail(ui, s.received_at, &widgets::local_time(&encounter.at), |_| {});
        if !card.message.is_empty() {
            ui.separator();
            detail(ui, s.field_message, &card.message, |_| {});
        }
        for (index, link) in card.links.iter().enumerate() {
            ui.key(index, |ui| {
                ui.separator();
                detail(ui, s.field_links, link, |ui| {
                    let open = ui.button("").ghost().icon(IconName::ExternalLink);
                    if open.aria_label(s.open_link).tooltip(s.open_link).clicked() {
                        widgets::open_url(link);
                    }
                    if ui.button("").ghost().icon(IconName::Copy).aria_label(s.copy).tooltip(s.copy).clicked() {
                        ui.copy_text(link);
                        copied = true;
                    }
                });
            });
        }

        ui.separator();
        ui.row().w_fill().px(16).py(12).gap(8).justify_end().children(|ui| {
            if ui.button(s.btn_delete).outline().icon(IconName::Trash).clicked() {
                ui.open_dialog("delete");
            }
            if ui.button(s.btn_block).outline().icon(IconName::Ban).clicked() {
                ui.open_dialog("block");
            }
        });
        let id = encounter.id;
        if ui.alert_dialog("delete", s.delete_question).confirm(s.btn_delete).danger().confirmed() {
            self.reload(move |api| api.delete_encounter(id));
        }
        let question = s.block_question.replace("{}", &card.name);
        let dialog = ui.alert_dialog("block", question).description(s.block_detail);
        if dialog.confirm(s.btn_block).danger().confirmed() {
            self.reload(move |api| api.block(id));
        }
        if copied {
            self.toasts.push(Toast::Success(s.copied.to_owned()));
        }
    }
}

/// 展開した中の1行: 見出しと値、右に操作
fn detail(ui: &mut Ui<'_>, label: &str, value: &str, control: impl FnOnce(&mut Ui<'_>)) {
    ui.row().w_fill().min_h(56).px(16).py(8).gap(8).items_center().children(|ui| {
        ui.column().w_fill().gap(2).children(|ui| {
            ui.text(label).text_sm().muted();
            ui.text(value).selectable().w_fill();
        });
        control(ui);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Profile;
    use crate::config::Card;

    fn encounter(id: i64, name: &str) -> Encounter {
        let card = Card { name: name.into(), ..Card::default() };
        Encounter { id, at: String::new(), card: Profile { card, ..Profile::default() } }
    }

    #[test]
    fn filters_and_sorts() {
        let cards = [encounter(1, "Mika"), encounter(2, "aoi")];
        let ids = |query, sort| visible(&cards, query, sort).iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids("", Sort::Newest), [2, 1]);
        assert_eq!(ids("", Sort::Name), [2, 1]);
        assert_eq!(ids("mik", Sort::Newest), [1]);
    }
}
