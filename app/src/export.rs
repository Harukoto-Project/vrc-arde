use std::path::Path;

use cpui::Bitmap;
use image::{ExtendedColorType, ImageFormat};

pub fn file_name(name: &str) -> String {
    let allowed: String = name.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c)).take(64).collect();
    let trimmed = allowed.trim_matches([' ', '.']);
    let stem = trimmed.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|rest| rest.chars().count() == 1 && rest.chars().all(|c| "0123456789¹²³".contains(c)));
    let reserved = numbered || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str());
    let base = if trimmed.is_empty() || reserved { "arde-card" } else { trimmed };
    format!("{base}.png")
}

pub fn write_png(bitmap: &Bitmap, path: &Path) -> Result<(), String> {
    let (width, height) = bitmap.size();
    let rgb: Vec<u8> = bitmap.rgba().as_chunks::<4>().0.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
    image::save_buffer_with_format(path, &rgb, width, height, ExtendedColorType::Rgb8, ImageFormat::Png)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ファイル名からwindowsで使えない文字と予約名を除く() {
        assert_eq!(file_name("しら/た:ま?"), "しらたま.png");
        assert_eq!(file_name(" ..name.. "), "name.png");
        assert_eq!(file_name("a\u{7}<>\"|*\\b"), "ab.png");
        for reserved in ["CON", "nul", "Com1", "lpt9", "aux.txt", "COM¹", "", "..", "///"] {
            assert_eq!(file_name(reserved), "arde-card.png", "{reserved}");
        }
        assert_eq!(file_name("console"), "console.png");
        assert_eq!(file_name(&"あ".repeat(200)).chars().count(), 68);
    }

    #[test]
    fn pngは同じ画素で読み戻せる() {
        let rgba: Vec<u8> = (0..6u8).flat_map(|n| [n * 40, 255 - n, n, 255]).collect();
        let bitmap = Bitmap::from_rgba(3, 2, rgba).unwrap();
        let path = std::env::temp_dir().join(format!("arde-export-{}.png", std::process::id()));
        write_png(&bitmap, &path).unwrap();
        let read = image::open(&path).unwrap().into_rgba8();
        assert_eq!((read.dimensions(), read.as_raw().as_slice()), ((3, 2), bitmap.rgba()));
    }
}
