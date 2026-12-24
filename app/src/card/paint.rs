use std::borrow::Cow;

use cpui::{Color, FillRule, Font, Frame, GradientShape, LineCap, Path, Rect, StrokeStyle};

use super::art::{Art, Deco, Icon, Raster};
use super::design::*;
use crate::config::{Card, Hours};
use crate::i18n::Strings;

pub struct Sheet {
    pub card: Card,
    pub strings: &'static Strings,
    pub editor: bool,
    pub photo: bool,
}

struct Pen<'a, 'f, 'g> {
    frame: &'a mut Frame<'f>,
    art: &'g mut Art,
    tone: Tone,
    sheet: &'a Sheet,
}

pub fn paint(frame: &mut Frame<'_>, art: &mut Art, sheet: &Sheet) {
    let tone = tone(sheet.card.palette, sheet.card.mode);
    let mut pen = Pen { frame, art, tone, sheet };
    let ground = pen.art.ground(sheet.card.palette, &tone);
    pen.raster(&ground, (0.0, 0.0));
    pen.header();
    let slots = layout(&sheet.card, sheet.editor);
    pen.hours(&slots);
    for slot in &slots {
        pen.slot(slot);
    }
}

fn single_line(text: &str) -> String {
    text.trim().replace(char::is_control, " ")
}

fn ellipsize<'a>(frame: &mut Frame<'_>, font: Font, text: &'a str, max: f32) -> Cow<'a, str> {
    if frame.measure(font, text) <= max {
        return Cow::Borrowed(text);
    }
    let ends: Vec<usize> = text.char_indices().map(|(index, _)| index).collect();
    let fitting = ends.partition_point(|&end| frame.measure(font, &format!("{}…", &text[..end])) <= max);
    Cow::Owned(format!("{}…", text[..ends[fitting.saturating_sub(1)]].trim_end()))
}

fn wrap(frame: &mut Frame<'_>, font: Font, text: &str, max: f32) -> Vec<String> {
    if frame.measure(font, text) <= max {
        return vec![text.to_owned()];
    }
    let ends: Vec<usize> = text.char_indices().map(|(index, _)| index).collect();
    let fitting = ends.partition_point(|&end| frame.measure(font, &text[..end]) <= max);
    let mut split = ends[fitting.saturating_sub(1).max(1).min(ends.len() - 1)];
    let inside_word = |at: usize| {
        let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '\'' | '-' | '_');
        text[..at].chars().next_back().is_some_and(word) && text[at..].chars().next().is_some_and(word)
    };
    if inside_word(split)
        && let Some(space) = text[..split].rfind(' ')
    {
        split = space;
    }
    let rest = ellipsize(frame, font, text[split..].trim_start(), max).into_owned();
    vec![text[..split].trim_end().to_owned(), rest]
}

fn baseline(frame: &Frame<'_>, font: Font, area: Rect) -> f32 {
    let metrics = frame.metrics(font);
    (area.y + (area.h + metrics.ascent - metrics.descent) / 2.0).round()
}

impl Pen<'_, '_, '_> {
    fn raster(&mut self, raster: &Raster, at: (f32, f32)) {
        let clip = self.frame.bounds();
        self.frame.pixels(at, raster.width, raster.height, &raster.rgba, clip);
    }

    fn icon(&mut self, icon: Icon, x: f32, y: f32, size: f32) {
        let raster = self.art.icon(icon, &self.tone, size as u32);
        self.raster(&raster, (x, y));
    }

    fn deco(&mut self, deco: Deco, at: (f32, f32), width: u32) {
        let raster = self.art.deco(deco, &self.tone, width);
        self.raster(&raster, at);
    }

    fn text(&mut self, area: Rect, font: Font, text: &str, color: u32) {
        let text = single_line(text);
        let text = ellipsize(self.frame, font, &text, area.w);
        let at = (area.x, baseline(self.frame, font, area));
        let clip = self.frame.bounds();
        self.frame.text(font, at, &text, Color::hex(color), clip);
    }

    fn aligned(&mut self, area: Rect, font: Font, text: &str, color: u32, anchor: f32) {
        let text = single_line(text);
        let width = self.frame.measure(font, &text).min(area.w).ceil();
        let x = (area.x + (area.w - width) * anchor).round();
        self.text(Rect::new(x, area.y, width, area.h), font, &text, color);
    }

    fn placeholder(&self, label: &str) -> String {
        self.sheet.strings.card_add.replace("{}", label)
    }

    fn value(&mut self, slot: &Slot, font: Font, color: u32) {
        let Some(value) = slot.region.text(&self.sheet.card) else { return };
        if value.trim().is_empty() {
            if self.sheet.editor {
                let text = self.placeholder(slot.region.label(self.sheet.strings));
                self.text(slot.text, font, &text, self.tone.placeholder);
            }
        } else {
            self.text(slot.text, font, value, color);
        }
    }

    fn header(&mut self) {
        let font = Font::ui(40.0).letter_spacing(6.0);
        self.text(Rect::new(LEFT, 148.0, 640.0, 52.0), font, "VRCHAT / PROFILE", self.tone.secondary);
        self.deco(Deco::Sparkles, (660.0, 124.0), 72);
        self.deco(Deco::Dots, (874.0, 984.0), 168);
    }

    fn label(&mut self, text: &str, x: f32, y: f32, width: f32) {
        self.text(Rect::new(x, y, width, 30.0), Font::ui(LABEL_SIZE).bold(), text, self.tone.secondary);
    }

    fn slot(&mut self, slot: &Slot) {
        let (area, text) = (slot.area, slot.text);
        let font = Font::ui(slot.size);
        let tone = self.tone;
        let card = &self.sheet.card;
        let title = slot.region.label(self.sheet.strings);
        match slot.region {
            Region::Name => self.value(slot, font.bold(), tone.ink),
            Region::Vrchat | Region::X => {
                let prefix = if slot.region == Region::X { "X" } else { "VRChat" };
                match slot.region.text(card).map(str::trim) {
                    Some(id) if !id.is_empty() => {
                        self.text(text, font, &format!("{prefix}  {id}"), tone.secondary);
                    }
                    _ => self.value(slot, font, tone.secondary),
                }
            }
            Region::Friend => self.friend(slot),
            Region::Message => self.message(slot),
            Region::Environment | Region::Voice | Region::Language | Region::Avatar => {
                let icon = match slot.region {
                    Region::Environment => Icon::Headset,
                    Region::Voice => Icon::Chat,
                    Region::Language => Icon::Globe,
                    _ => Icon::Person,
                };
                self.icon(icon, area.x, area.y + (area.h - ICON) / 2.0, ICON);
                self.label(title, text.x, area.y, text.w);
                self.value(slot, font, tone.ink);
            }
            Region::Weekday | Region::Holiday => {}
            Region::Likes | Region::Dislikes => {
                let icon = if slot.region == Region::Likes { Icon::Heart } else { Icon::Dislike };
                self.icon(icon, area.x, area.y + (area.h - ICON) / 2.0, ICON);
                self.label(title, text.x, area.y, text.w);
                self.value(slot, font, tone.ink);
            }
            Region::Photo => self.photo(area),
        }
    }

    fn friend(&mut self, slot: &Slot) {
        let (area, text) = (slot.area, slot.text);
        let value = self.sheet.card.friend.trim();
        let badge = Rect::new(area.x, text.y, area.w, text.h);
        let caption = Rect::new(area.x, area.y, area.w - 8.0, 30.0);
        if value.is_empty() {
            let inner = Rect::new(badge.x + 4.0, badge.y + 8.0, badge.w - 8.0, badge.h - 16.0);
            self.dashed(inner, 16.0);
            let label = self.placeholder(self.sheet.strings.card_friend);
            self.aligned(text, Font::ui(LABEL_SIZE + 4.0), &label, self.tone.placeholder, 0.5);
            return;
        }
        let font = Font::ui(LABEL_SIZE).bold();
        self.aligned(caption, font, self.sheet.strings.card_friend, self.tone.secondary, 1.0);
        let raster = self.art.label(self.sheet.card.palette, badge.w as u32);
        self.raster(&raster, (badge.x, badge.y));
        self.aligned(text, Font::ui(slot.size).bold(), value, self.tone.badge_ink, 0.5);
    }

    fn message(&mut self, slot: &Slot) {
        let (area, text) = (slot.area, slot.text);
        self.icon(Icon::Star, area.x + 2.0, area.y + 1.0, 48.0);
        let font = Font::ui(slot.size);
        let line = Rect::new(text.x, text.y, text.w, MESSAGE_LINE);
        let message = single_line(&self.sheet.card.message);
        if message.is_empty() {
            if self.sheet.editor {
                let label = self.placeholder(self.sheet.strings.field_message);
                self.text(line, font, &label, self.tone.placeholder);
            }
            return;
        }
        for (index, part) in wrap(self.frame, font, &message, text.w).iter().enumerate() {
            let area = Rect::new(line.x, line.y + index as f32 * MESSAGE_LINE, line.w, line.h);
            self.text(area, font, part, self.tone.ink);
        }
    }

    fn hours(&mut self, slots: &[Slot]) {
        let rows: Vec<&Slot> =
            slots.iter().filter(|slot| matches!(slot.region, Region::Weekday | Region::Holiday)).collect();
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else { return };
        let (weekday, holiday, tone) = (self.sheet.card.weekday, self.sheet.card.holiday, self.tone);
        let value = |region| if region == Region::Weekday { weekday } else { holiday };
        let height = last.area.bottom() + AXIS_HEIGHT - first.area.y;
        self.icon(Icon::Gamepad, first.area.x, first.area.y + ((height - ICON) / 2.0).round(), ICON);
        for row in &rows {
            let area = row.area;
            let label = Rect::new(area.x + INDENT, area.y, HOUR_LABEL_WIDTH, area.h);
            let title = row.region.label(self.sheet.strings);
            self.text(label, Font::ui(LABEL_SIZE).bold(), title, tone.secondary);
            match value(row.region) {
                Some(hours) => self.bar(row, hours),
                None if self.sheet.editor => {
                    let text = self.placeholder(title);
                    let area = Rect::new(area.x + BAR_X, area.y, area.w - BAR_X, area.h);
                    self.text(area, Font::ui(HOUR_TEXT_SIZE), &text, tone.placeholder);
                }
                None => {}
            }
        }
        if rows.iter().any(|row| value(row.region).is_some()) {
            self.axis(first.area.x + BAR_X, last.area.bottom());
        }
    }

    fn bar(&mut self, row: &Slot, hours: Hours) {
        let x = row.area.x + BAR_X;
        let top = row.area.y + (row.area.h - BAR_HEIGHT) / 2.0;
        let clip = self.frame.bounds();
        self.frame.rect(Rect::new(x, top, BAR_WIDTH, BAR_HEIGHT), Color::hex(self.tone.secondary).alpha(TRACK_OPACITY));
        let spans = if hours.start == hours.end { vec![(0, 24)] } else { segments(hours) };
        for (from, length) in spans {
            let bar = Rect::new(x + from as f32 * HOUR_WIDTH, top, length as f32 * HOUR_WIDTH, BAR_HEIGHT);
            let (bright, deep) = (self.tone.bright, self.tone.deep);
            let colors: [_; 9] = std::array::from_fn(|index| {
                let t = index as f32 / 8.0;
                cpui::ColorStop::new(Color::hex(mix(bright, deep, t)), t)
            });
            self.frame.fill_gradient(bar, 0.0, GradientShape::Linear(90.0), &colors, clip);
        }
        let font = Font::ui(HOUR_TEXT_SIZE).tabular_nums();
        let label = hours_label(hours, self.sheet.strings);
        self.text(row.text, font, &label, self.tone.ink);
    }

    fn axis(&mut self, x: f32, y: f32) {
        let font = Font::ui(20.0);
        for (index, text) in ["12", "18", "0", "6", "12"].into_iter().enumerate() {
            let at = index as f32 * 6.0 * HOUR_WIDTH;
            let anchor = [0.0, 0.5, 0.5, 0.5, 1.0][index];
            let area = Rect::new(x + at - 40.0 * anchor, y, 40.0, AXIS_HEIGHT);
            self.aligned(area, font, text, self.tone.secondary, anchor);
        }
    }

    fn dashed(&mut self, area: Rect, radius: f32) {
        let mut path = Path::new();
        path.rounded_rect(area, radius);
        let dashes = [14.0, 11.0];
        let style = StrokeStyle::new(PHOTO_BORDER).cap(LineCap::Butt).dash(&dashes, 0.0);
        let clip = self.frame.bounds();
        self.frame.stroke_path(&path, style, Color::hex(self.tone.border), clip);
    }

    fn photo(&mut self, area: Rect) {
        if self.sheet.photo {
            return;
        }
        let mut path = Path::new();
        path.rounded_rect(area, PHOTO_RADIUS);
        let clip = self.frame.bounds();
        self.frame.fill_path(&path, FillRule::NonZero, Color::hex(self.tone.empty), clip);
        self.dashed(area, PHOTO_RADIUS);
        const CAMERA: f32 = 144.0;
        let x = area.x + (area.w - CAMERA) / 2.0;
        let y = area.y + (area.h - CAMERA) / 2.0 - if self.sheet.editor { 28.0 } else { 0.0 };
        self.icon(Icon::Camera, x, y, CAMERA);
        if self.sheet.editor {
            let text = self.placeholder(self.sheet.strings.field_photo);
            let line = Rect::new(area.x + 24.0, y + CAMERA + 8.0, area.w - 48.0, 44.0);
            self.aligned(line, Font::ui(VALUE_SIZE), &text, self.tone.secondary, 0.5);
        }
    }
}
