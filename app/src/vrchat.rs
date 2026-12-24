//! VRChatのログから、今いるインスタンスと自分の表示名を読む。

use std::path::PathBuf;
use std::{env, fs};

#[derive(Debug, PartialEq, Default)]
pub struct Presence {
    pub instance: Option<String>,
    pub name: String,
}

pub fn parse(log: &str) -> Presence {
    let mut presence = Presence::default();
    for line in log.lines() {
        // 行の最初の目印だけを見る。表示名に同じ文字列を入れられても影響されない
        let Some((_, event)) = line.split_once("[Behaviour] ") else { continue };
        if let Some(joined) = event.strip_prefix("Joining ") {
            if joined.starts_with("wrld_") {
                presence.instance = joined.split_whitespace().next().map(str::to_owned);
            }
        } else if event.starts_with("OnLeftRoom") {
            presence.instance = None;
        } else if let Some(rest) = event.strip_prefix("Initialized PlayerAPI \"")
            && let Some(name) = rest.trim_end().strip_suffix("\" is local")
        {
            presence.name = name.to_owned();
        }
    }
    presence
}

pub fn current() -> Presence {
    let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) else { return Presence::default() };
    let latest = fs::read_dir(home.join("AppData/LocalLow/VRChat/VRChat")).ok().and_then(|entries| {
        entries
            .flatten()
            .filter(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with("output_log_") && name.ends_with(".txt")
            })
            .max_by_key(|entry| entry.metadata().and_then(|metadata| metadata.modified()).ok())
    });
    latest
        .and_then(|entry| fs::read(entry.path()).ok())
        .map_or_else(Presence::default, |bytes| parse(&String::from_utf8_lossy(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_instance_and_local_name() {
        let log = concat!(
            "x [Behaviour] Joining or Creating Room: Home\r\n",
            "x [Behaviour] Joining wrld_a:1~region(jp)\r\n",
            "x [Behaviour] Initialized PlayerAPI \"わたし\" is local\r\n",
            "x [Behaviour] Initialized PlayerAPI \"[Behaviour] OnLeftRoom\" is remote\r\n",
        );
        let presence = parse(log);
        assert_eq!(presence.instance.as_deref(), Some("wrld_a:1~region(jp)"));
        assert_eq!(presence.name, "わたし");
        assert_eq!(parse(&format!("{log}x [Behaviour] OnLeftRoom\r\n")).instance, None);
    }
}
