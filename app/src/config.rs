use std::path::{Path, PathBuf};
use std::{env, fs, io};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub message: String,
    pub links: Vec<String>,
    pub vrchat: String,
    pub x: String,
    pub environment: String,
    pub voice: String,
    pub language: String,
    pub friend: String,
    pub avatar: String,
    pub likes: String,
    pub dislikes: String,
    pub weekday: Option<Hours>,
    pub holiday: Option<Hours>,
    pub palette: Palette,
    pub mode: Mode,
    pub side: Side,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Hours {
    pub start: u8,
    pub end: u8,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase", from = "String")]
pub enum Palette {
    Sakura,
    #[default]
    Aurora,
    Midnight,
}

impl From<String> for Palette {
    fn from(name: String) -> Self {
        match name.as_str() {
            "sakura" | "coral" => Palette::Sakura,
            "midnight" | "lilac" => Palette::Midnight,
            _ => Palette::Aurora,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Light,
    Dark,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Left,
    Right,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub key: String,
    pub card: Card,
    pub language: String,
    pub solo: bool,
    pub desktop_notice: bool,
    pub vr_notice: bool,
    pub osc_in: u16,
    pub osc_out: u16,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            key: String::new(),
            card: Card::default(),
            language: String::new(),
            solo: false,
            desktop_notice: true,
            vr_notice: true,
            osc_in: 9001,
            osc_out: 9000,
        }
    }
}

pub fn default_path() -> PathBuf {
    let base = env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
    base.join("ARDE").join("config.json")
}

impl Config {
    pub fn load(path: &Path) -> io::Result<Config> {
        let mut config: Config = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Config::default(),
            Err(error) => return Err(error),
        };
        if config.key.is_empty() {
            let mut key = [0u8; 32];
            getrandom::fill(&mut key).map_err(|error| io::Error::other(error.to_string()))?;
            config.key = hex(&key);
            config.save(path)?;
        }
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, path)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn 古い設定の名刺は新しい項目が既定値になる() {
        let old = json!({ "key": "k", "card": { "id": "abc", "name": "n", "message": "m", "links": [] } });
        let config: Config = serde_json::from_value(old).unwrap();
        assert_eq!(config.card.name, "n");
        assert_eq!(config.card.vrchat, "");
        assert_eq!(config.card.weekday, None);
        assert_eq!((config.card.palette, config.card.mode, config.card.side), (Palette::Aurora, Mode::Light, Side::Left));
    }

    #[test]
    fn 古い配色と知らない配色は読み替える() {
        let read = |name: &str| serde_json::from_value::<Card>(json!({ "name": "n", "palette": name })).unwrap().palette;
        for (name, palette) in [
            ("cyan", Palette::Aurora),
            ("mint", Palette::Aurora),
            ("coral", Palette::Sakura),
            ("lilac", Palette::Midnight),
            ("red", Palette::Aurora),
            ("", Palette::Aurora),
        ] {
            assert_eq!(read(name), palette, "{name}");
        }
    }

    #[test]
    fn 配色の名前はapiと同じ() {
        let api = include_str!("../../api/src/card.ts");
        let names = [Palette::Sakura, Palette::Aurora, Palette::Midnight].map(|palette| {
            let name = serde_json::to_value(palette).unwrap().as_str().unwrap().to_owned();
            assert_eq!(serde_json::from_value::<Palette>(json!(name)).unwrap(), palette);
            name
        });
        let listed = format!("palette: [\"{}\", \"{}\", \"{}\"]", names[1], names[0], names[2]);
        assert!(api.contains(&listed), "{listed}");
        for old in ["cyan", "mint", "coral", "lilac"] {
            let renamed = serde_json::to_value(Palette::from(old.to_owned())).unwrap();
            assert!(api.contains(&format!("{old}: {renamed}")), "{old}");
        }
    }

    #[test]
    fn 名刺はapiの形でやり取りする() {
        let card = Card {
            weekday: Some(Hours { start: 22, end: 2 }),
            palette: Palette::Midnight,
            mode: Mode::Dark,
            side: Side::Right,
            ..Card::default()
        };
        let value = serde_json::to_value(&card).unwrap();
        assert_eq!(value["weekday"], json!({ "start": 22, "end": 2 }));
        assert_eq!(value["holiday"], json!(null));
        assert_eq!([&value["palette"], &value["mode"], &value["side"]], ["midnight", "dark", "right"]);
        let mut keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut expected = [
            "id", "name", "message", "links", "vrchat", "x", "environment", "voice", "language", "friend", "avatar", "likes",
            "dislikes", "weekday", "holiday", "palette", "mode", "side",
        ];
        expected.sort_unstable();
        assert_eq!(keys, expected);
    }
}
