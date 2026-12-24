//! 設定と鍵。鍵を失うと名刺を更新できなくなるので、読めないファイルは上書きしない。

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
#[serde(rename_all = "lowercase")]
pub enum Palette {
    #[default]
    Cyan,
    Coral,
    Mint,
    Lilac,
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
    /// 画面の言語("ja" など)。空ならOSの言語に合わせる
    pub language: String,
    /// 自分の左手を相手の手とみなす(1人で試すとき用)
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
        assert_eq!((config.card.palette, config.card.mode, config.card.side), (Palette::Cyan, Mode::Light, Side::Left));
    }

    #[test]
    fn 名刺はapiの形でやり取りする() {
        let card = Card {
            weekday: Some(Hours { start: 22, end: 2 }),
            palette: Palette::Lilac,
            mode: Mode::Dark,
            side: Side::Right,
            ..Card::default()
        };
        let value = serde_json::to_value(&card).unwrap();
        assert_eq!(value["weekday"], json!({ "start": 22, "end": 2 }));
        assert_eq!(value["holiday"], json!(null));
        assert_eq!([&value["palette"], &value["mode"], &value["side"]], ["lilac", "dark", "right"]);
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
