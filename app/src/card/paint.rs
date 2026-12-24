use std::borrow::Cow;

use cpui::{Color, FillRule, Font, Frame, GradientShape, Path, Rect, StrokeStyle};

use super::design::*;
use crate::config::{Card, Hours, Side};
use crate::i18n::Strings;

pub fn paint(frame: &mut Frame<'_>, card: &Card, photo: Option<&[u8]>, s: &Strings) {
    let tone = tone(card.palette, card.mode);
    let full = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
    frame.rect(full, Color::hex(tone.ground));
    decor(frame, &tone, card.side);
    match photo {
        Some(rgba) => {
            let x = if card.side == Side::Left { 0.0 } else { (WIDTH - PHOTO_WIDTH) as f32 };
            frame.pixels((x, 0.0), PHOTO_WIDTH, HEIGHT, rgba, full);
        }
        None => placeholder(frame, &tone, card.side),
    }
    band(frame, &tone, card.side);
    info(frame, &tone, card, s);
}

fn mirrored(side: Side) -> impl Fn(f32) -> f32 {
    move |x| if side == Side::Left { x } else { WIDTH as f32 - x }
}

fn fill(frame: &mut Frame<'_>, path: &Path, color: Color) {
    let clip = frame.bounds();
    frame.fill_path(path, FillRule::NonZero, color, clip);
}

fn decor(frame: &mut Frame<'_>, tone: &Tone, side: Side) {
    let dx = if side == Side::Left { 0.0 } else { -(PHOTO_WIDTH as f32) };
    for decor in &DECOR {
        let color = Color::hex(if decor.accent { tone.accent } else { tone.primary }).alpha(decor.opacity);
        match decor.shape {
            Shape::Polygon(points) => {
                let points: Vec<_> = points.iter().map(|&(x, y)| (x + dx, y)).collect();
                fill(frame, &polygon(&points), color);
            }
            Shape::Ring { center, radius, width } => {
                let clip = frame.bounds();
                frame.stroke_path(&circle((center.0 + dx, center.1), radius), StrokeStyle::new(width), color, clip);
            }
            Shape::Dots { first, cols, rows, pitch, radius } => {
                for row in 0..rows {
                    for col in 0..cols {
                        let center = (first.0 + dx + col as f32 * pitch, first.1 + row as f32 * pitch);
                        fill(frame, &circle(center, radius), color);
                    }
                }
            }
        }
    }
}

fn placeholder(frame: &mut Frame<'_>, tone: &Tone, side: Side) {
    let x = mirrored(side);
    let (width, height) = (PHOTO_WIDTH as f32, HEIGHT as f32);
    let area = polygon(&[(x(0.0), 0.0), (x(width), 0.0), (x(PHOTO_BOTTOM), height), (x(0.0), height)]);
    fill(frame, &area, Color::hex(tone.ground));
    fill(frame, &area, Color::hex(tone.primary).alpha(0.26));
    fill(frame, &circle((x(360.0), 470.0), 300.0), Color::hex(tone.accent).alpha(0.36));
    fill(frame, &silhouette(|px| x(px - 24.0)), Color::hex(tone.primary).alpha(0.5));
}

fn silhouette(x: impl Fn(f32) -> f32) -> Path {
    type Curve = [(f32, f32); 3];
    let mut path = Path::new();
    let curve = |path: &mut Path, [a, b, c]: Curve| {
        path.cubic_to(x(a.0), a.1, x(b.0), b.1, x(c.0), c.1);
    };
    path.move_to(x(384.0), 200.0);
    curve(&mut path, [(262.0, 200.0), (196.0, 290.0), (196.0, 420.0)]);
    curve(&mut path, [(196.0, 560.0), (184.0, 660.0), (152.0, 770.0)]);
    curve(&mut path, [(206.0, 784.0), (262.0, 776.0), (306.0, 752.0)]);
    path.line_to(x(306.0), 786.0);
    curve(&mut path, [(196.0, 818.0), (112.0, 880.0), (88.0, 1080.0)]);
    path.line_to(x(680.0), 1080.0);
    curve(&mut path, [(656.0, 880.0), (572.0, 818.0), (462.0, 786.0)]);
    path.line_to(x(462.0), 752.0);
    curve(&mut path, [(506.0, 776.0), (562.0, 784.0), (616.0, 770.0)]);
    curve(&mut path, [(584.0, 660.0), (572.0, 560.0), (572.0, 420.0)]);
    curve(&mut path, [(572.0, 290.0), (506.0, 200.0), (384.0, 200.0)]);
    path.close();
    path
}

fn band(frame: &mut Frame<'_>, tone: &Tone, side: Side) {
    let x = mirrored(side);
    let (top, bottom, height) = (PHOTO_WIDTH as f32, PHOTO_BOTTOM, HEIGHT as f32);
    let points = [(x(top - BAND_WIDTH), 0.0), (x(top), 0.0), (x(bottom), height), (x(bottom - BAND_WIDTH), height)];
    let left = x(bottom - BAND_WIDTH).min(x(top));
    let area = Rect::new(left, 0.0, top - bottom + BAND_WIDTH, height);
    let clip = frame.bounds();
    let colors = stops(tone.primary, tone.secondary);
    frame.fill_path_gradient(&polygon(&points), FillRule::NonZero, GradientShape::Linear(180.0), &colors, area, clip);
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
    Cow::Owned(format!("{}…", &text[..ends[fitting.saturating_sub(1)]]))
}

fn baseline(frame: &Frame<'_>, font: Font, y: f32, height: f32) -> f32 {
    let metrics = frame.metrics(font);
    (y + (height + metrics.ascent - metrics.descent) / 2.0).round()
}

fn line(frame: &mut Frame<'_>, area: Rect, font: Font, text: &str, color: u32) -> f32 {
    let text = single_line(text);
    let text = ellipsize(frame, font, &text, area.w);
    let at = (area.x, baseline(frame, font, area.y, area.h));
    let clip = frame.bounds();
    frame.text(font, at, &text, Color::hex(color), clip) - area.x
}

fn gradient_text(frame: &mut Frame<'_>, area: Rect, font: Font, text: &str, tone: &Tone) {
    const STRIP: i32 = 4;
    let text = single_line(text);
    let text = ellipsize(frame, font, &text, area.w);
    let width = frame.measure(font, &text);
    let at = (area.x, baseline(frame, font, area.y, area.h));
    let strips = (width / STRIP as f32).ceil() as i32;
    for index in -2..strips + 2 {
        let offset = (index * STRIP) as f32;
        let t = ((offset + STRIP as f32 / 2.0) / width.max(1.0)).clamp(0.0, 1.0);
        let color = Color::hex(mix(tone.primary, tone.secondary, t));
        frame.text(font, at, &text, color, Rect::new(area.x + offset, area.y, STRIP as f32, area.h));
    }
}

fn info(frame: &mut Frame<'_>, tone: &Tone, card: &Card, s: &Strings) {
    let left = if card.side == Side::Left { PHOTO_WIDTH as f32 } else { 0.0 } + MARGIN;
    let value_x = left + LABEL_WIDTH;
    let name = Rect::new(left, NAME_Y, CONTENT_WIDTH, NAME_HEIGHT);
    if !card.name.trim().is_empty() {
        gradient_text(frame, name, Font::ui(name_size(&card.name)).bold(), &card.name, tone);
    }
    ids(frame, tone, card, left);
    let bio = Rect::new(left, BIO_Y, CONTENT_WIDTH, BIO_HEIGHT);
    line(frame, bio, Font::ui(BODY), &card.message, tone.ink);

    let specs = [
        (s.card_env, &card.environment, SPEC_Y),
        (s.card_voice, &card.voice, SPEC_Y + ROW_HEIGHT),
        (s.card_language, &card.language, SPEC_Y + ROW_HEIGHT * 2.0),
        (s.card_avatar, &card.avatar, SPEC_Y + ROW_HEIGHT * 4.0),
        (s.card_likes, &card.likes, TASTE_Y),
        (s.card_dislikes, &card.dislikes, TASTE_Y + ROW_HEIGHT),
    ];
    for (title, value, y) in specs {
        if !value.trim().is_empty() {
            label(frame, tone, title, left, y);
            line(frame, Rect::new(value_x, y, VALUE_WIDTH, ROW_HEIGHT), Font::ui(BODY), value, tone.ink);
        }
    }
    if !card.friend.trim().is_empty() {
        let y = SPEC_Y + ROW_HEIGHT * 3.0;
        label(frame, tone, s.card_friend, left, y);
        badge(frame, tone, &card.friend, (value_x - 20.0, y + 2.0));
    }
    let rows = [(s.card_weekday, card.weekday, HOURS_Y), (s.card_holiday, card.holiday, HOURS_Y + ROW_HEIGHT)];
    for (title, hours, y) in rows {
        if let Some(hours) = hours {
            label(frame, tone, title, left, y);
            hours_row(frame, tone, hours, s, (value_x, y));
        }
    }
    if card.weekday.is_some() || card.holiday.is_some() {
        axis(frame, tone, value_x);
    }
}

fn label(frame: &mut Frame<'_>, tone: &Tone, text: &str, x: f32, y: f32) {
    line(frame, Rect::new(x, y, LABEL_WIDTH, ROW_HEIGHT), Font::ui(QUIET).bold(), text, tone.primary);
}

fn ids(frame: &mut Frame<'_>, tone: &Tone, card: &Card, left: f32) {
    let mut x = left;
    for (service, id) in [("VRChat", &card.vrchat), ("X", &card.x)] {
        let room = left + CONTENT_WIDTH - x;
        if !id.trim().is_empty() && room > 0.0 {
            let area = Rect::new(x, ID_Y, room, ID_HEIGHT);
            x += line(frame, area, Font::ui(QUIET), &format!("{service} {}", id.trim()), tone.quiet) + ID_GAP;
        }
    }
}

fn badge(frame: &mut Frame<'_>, tone: &Tone, text: &str, (x, y): (f32, f32)) {
    const HEIGHT: f32 = 52.0;
    const SLANT: f32 = 10.0;
    let font = Font::ui(BODY).bold();
    let text = single_line(text);
    let text = ellipsize(frame, font, &text, VALUE_WIDTH + 20.0 - 44.0);
    let width = (frame.measure(font, &text) + 44.0).ceil();
    let shape = polygon(&[(x + SLANT, y), (x + width, y), (x + width - SLANT, y + HEIGHT), (x, y + HEIGHT)]);
    let area = Rect::new(x, y, width, HEIGHT);
    let clip = frame.bounds();
    let colors = stops(tone.primary, tone.secondary);
    frame.fill_path_gradient(&shape, FillRule::NonZero, GradientShape::Linear(90.0), &colors, area, clip);
    let at = (x + 20.0, baseline(frame, font, y, HEIGHT));
    frame.text(font, at, &text, Color::hex(tone.on_accent), clip);
}

fn hours_row(frame: &mut Frame<'_>, tone: &Tone, hours: Hours, s: &Strings, (x, y): (f32, f32)) {
    let top = y + (ROW_HEIGHT - BAR_HEIGHT) / 2.0;
    let clip = frame.bounds();
    frame.rect(Rect::new(x, top, BAR_WIDTH, BAR_HEIGHT), Color::hex(tone.primary).alpha(TRACK_OPACITY));
    for (from, length) in segments(hours) {
        let bar = Rect::new(x + from as f32 * HOUR_WIDTH, top, length as f32 * HOUR_WIDTH, BAR_HEIGHT);
        frame.fill_gradient(bar, 0.0, GradientShape::Linear(90.0), &stops(tone.primary, tone.secondary), clip);
    }
    let area = Rect::new(x + HOUR_TEXT_X, y, VALUE_WIDTH - HOUR_TEXT_X, ROW_HEIGHT);
    line(frame, area, Font::ui(QUIET).tabular_nums(), &hours_label(hours, s), tone.ink);
}

fn axis(frame: &mut Frame<'_>, tone: &Tone, x: f32) {
    let font = Font::ui(QUIET);
    for (text, at, anchor) in [("12", 0.0, 0.0), ("18", 108.0, 0.5), ("0", 216.0, 0.5), ("6", 324.0, 0.5), ("12", 432.0, 1.0)] {
        let width = frame.measure(font, text);
        let area = Rect::new((x + at - width * anchor).round(), AXIS_Y, width.ceil(), AXIS_HEIGHT);
        line(frame, area, font, text, tone.quiet);
    }
}
