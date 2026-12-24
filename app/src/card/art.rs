use std::collections::HashMap;
use std::sync::Arc;

use resvg::{tiny_skia, usvg};

use super::design::{HEIGHT, LABEL_HEIGHT, SCALE, Tone, WIDTH};
use crate::config::Palette;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Camera,
    Chat,
    Gamepad,
    Globe,
    Heart,
    Dislike,
    Person,
    Star,
    Headset,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Deco {
    Dots,
    Sparkles,
}

#[derive(Clone)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Ground(u32, u32),
    Icon(Icon, u32, u32, u32, u32),
    Deco(Deco, u32, u32),
    Label(u8, u32),
}

#[derive(Default)]
pub struct Art {
    rasters: HashMap<Key, Raster>,
}

fn frame_svg(palette: Palette) -> &'static str {
    match palette {
        Palette::Sakura => include_str!("../../assets/card/sakura_frame.svg"),
        Palette::Aurora => include_str!("../../assets/card/aurora_frame.svg"),
        Palette::Midnight => include_str!("../../assets/card/midnight_frame.svg"),
    }
}

fn label_svg(palette: Palette) -> &'static str {
    match palette {
        Palette::Sakura => include_str!("../../assets/card/sakura_label.svg"),
        Palette::Aurora => include_str!("../../assets/card/aurora_label.svg"),
        Palette::Midnight => include_str!("../../assets/card/midnight_label.svg"),
    }
}

fn icon_svg(icon: Icon) -> &'static str {
    match icon {
        Icon::Camera => include_str!("../../assets/card/icon_camera.svg"),
        Icon::Chat => include_str!("../../assets/card/icon_chat.svg"),
        Icon::Gamepad => include_str!("../../assets/card/icon_gamepad.svg"),
        Icon::Globe => include_str!("../../assets/card/icon_globe.svg"),
        Icon::Heart | Icon::Dislike => include_str!("../../assets/card/icon_heart.svg"),
        Icon::Person => include_str!("../../assets/card/icon_person.svg"),
        Icon::Star => include_str!("../../assets/card/icon_star.svg"),
        Icon::Headset => include_str!("../../assets/card/icon_vr_headset.svg"),
    }
}

fn css(color: u32) -> String {
    format!("#{color:06x}")
}

fn parse(svg: &str) -> usvg::Tree {
    usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default()).expect("同梱のSVG")
}

fn render(svg: &str, width: u32, height: u32, scale: f32, pixmap: Option<tiny_skia::Pixmap>) -> Raster {
    let mut pixmap = pixmap.unwrap_or_else(|| tiny_skia::Pixmap::new(width, height).expect("大きさは0でない"));
    resvg::render(&parse(svg), tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let rgba: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    Raster { width, height, rgba: rgba.into() }
}

fn paint_of(color: u32) -> tiny_skia::Paint<'static> {
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, 255);
    paint.anti_alias = true;
    paint
}

fn ground(palette: Palette, tone: &Tone) -> Raster {
    let mut pixmap = tiny_skia::Pixmap::new(WIDTH, HEIGHT).expect("1920×1080");
    let outer = tone.frame_dark;
    pixmap.fill(tiny_skia::Color::from_rgba8((outer >> 16) as u8, (outer >> 8) as u8, outer as u8, 255));
    let mut path = tiny_skia::PathBuilder::new();
    let points = [(42, 8), (1558, 8), (1592, 42), (1592, 858), (1558, 892), (42, 892), (8, 858), (8, 42)];
    for (index, (x, y)) in points.into_iter().enumerate() {
        let (x, y) = (x as f32 * SCALE, y as f32 * SCALE);
        if index == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.close();
    let path = path.finish().expect("8点の輪郭");
    let identity = tiny_skia::Transform::identity();
    pixmap.fill_path(&path, &paint_of(tone.ground), tiny_skia::FillRule::Winding, identity, None);
    render(frame_svg(palette), WIDTH, HEIGHT, SCALE, Some(pixmap))
}

pub fn icon_source(icon: Icon, tone: &Tone) -> String {
    let svg = icon_svg(icon)
        .replace("#f4eaff", &css(tone.icon_fill))
        .replace("#614a99", &css(tone.icon_line));
    if icon != Icon::Dislike {
        return svg;
    }
    let slash = format!(
        r#"<path d="M22 24 L106 108" stroke="{}" stroke-width="17"/><path d="M22 24 L106 108" stroke-width="7"/></g></svg>"#,
        css(tone.ground)
    );
    svg.replace("</g></svg>", &slash)
}

fn deco_source(deco: Deco, tone: &Tone) -> String {
    let (svg, color) = match deco {
        Deco::Dots => (include_str!("../../assets/card/deco_dots.svg"), "#a78bdf"),
        Deco::Sparkles => (include_str!("../../assets/card/deco_sparkles.svg"), "#bd8df4"),
    };
    match tone.deco {
        Some(replacement) => svg.replace(color, &css(replacement)),
        None => svg.to_owned(),
    }
}

fn stretched(cap: u32, base: &Raster, width: u32) -> Raster {
    let middle = base.width - cap * 2;
    let target = width - cap * 2;
    let columns: Vec<u32> = (0..width)
        .map(|x| {
            if x < cap {
                x
            } else if x >= width - cap {
                base.width - (width - x)
            } else {
                cap + ((u64::from(x - cap) * u64::from(middle)) / u64::from(target.max(1))) as u32
            }
        })
        .collect();
    let rgba: Vec<u8> = base
        .rgba
        .chunks_exact(base.width as usize * 4)
        .flat_map(|row| columns.iter().flat_map(|&x| row[x as usize * 4..][..4].iter().copied()))
        .collect();
    Raster { width, height: base.height, rgba: rgba.into() }
}

impl Art {
    fn cached(&mut self, key: Key, make: impl FnOnce() -> Raster) -> Raster {
        self.rasters.entry(key).or_insert_with(make).clone()
    }

    pub fn ground(&mut self, palette: Palette, tone: &Tone) -> Raster {
        self.cached(Key::Ground(palette as u32, tone.ground), || ground(palette, tone))
    }

    pub fn icon(&mut self, icon: Icon, tone: &Tone, size: u32) -> Raster {
        let key = Key::Icon(icon, tone.icon_line, tone.icon_fill, tone.ground, size);
        self.cached(key, || render(&icon_source(icon, tone), size, size, size as f32 / 128.0, None))
    }

    pub fn deco(&mut self, deco: Deco, tone: &Tone, width: u32) -> Raster {
        let key = Key::Deco(deco, tone.deco.unwrap_or_default(), width);
        let (w, h) = match deco {
            Deco::Dots => (240.0, 80.0),
            Deco::Sparkles => (160.0, 160.0),
        };
        let scale = width as f32 / w;
        self.cached(key, || render(&deco_source(deco, tone), width, (h * scale).ceil() as u32, scale, None))
    }

    pub fn label(&mut self, palette: Palette, width: u32) -> Raster {
        let cap = (40.0 * SCALE) as u32;
        let base_width = (240.0 * SCALE) as u32;
        let base = self.cached(Key::Label(palette as u8, base_width), || {
            render(label_svg(palette), base_width, LABEL_HEIGHT as u32, SCALE, None)
        });
        let width = width.max(base_width);
        self.cached(Key::Label(palette as u8, width), || stretched(cap, &base, width))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::design::tone;
    use crate::config::Mode;

    #[test]
    fn sakuraの明るい配色ではアイコンの色を変えない() {
        let tone_of = |mode| tone(Palette::Sakura, mode);
        assert_eq!(icon_source(Icon::Star, &tone_of(Mode::Light)), icon_svg(Icon::Star));
        assert_ne!(icon_source(Icon::Star, &tone_of(Mode::Dark)), icon_svg(Icon::Star));
    }

    #[test]
    fn 札は端を伸ばさずに幅を広げる() {
        let mut art = Art::default();
        let narrow = art.label(Palette::Sakura, 288);
        let wide = art.label(Palette::Sakura, 600);
        assert_eq!((wide.width, wide.height), (600, narrow.height));
        let row = |raster: &Raster, from: u32, to: u32| {
            let start = (20 * raster.width + from) as usize * 4;
            raster.rgba[start..start + (to - from) as usize * 4].to_vec()
        };
        assert_eq!(row(&wide, 0, 48), row(&narrow, 0, 48));
        assert_eq!(row(&wide, 552, 600), row(&narrow, 240, 288));
    }
}
