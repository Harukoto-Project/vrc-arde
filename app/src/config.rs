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
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub api: String,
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
            api: "http://127.0.0.1:8787".into(),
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
