//! ARDEのアプリ。
//!   arde                      画面とトレイで起動する
//!   arde --config <path>      別の設定(別の名刺)を使う
//!   arde --room <文字列>      VRChatなしで試すとき、インスタンスの代わりにする
//!   arde --partner            画面を出さず、交換の相手役をする(1人で試すとき用)

// リリース版はコンソールを出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod card;
mod config;
mod engine;
mod exchange;
mod export;
mod i18n;
mod notice;
mod photo;
mod theme;
mod ui;
mod vr;
mod vrchat;

use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use cpui_desktop::{Acquired, SingleInstance};

use crate::api::{Api, Error};
use crate::config::Config;

fn main() -> ExitCode {
    let mut path = config::default_path();
    let mut room = None;
    let mut partner = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--config") => path = args.next().map_or(path, PathBuf::from),
            Some("--room") => room = args.next().map(|value| value.to_string_lossy().into_owned()),
            Some("--partner") => partner = true,
            _ => {
                eprintln!("不明な引数です: {}", arg.to_string_lossy());
                return ExitCode::FAILURE;
            }
        }
    }
    let config = match Config::load(&path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("設定を読めません ({}): {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    if partner {
        act_as_partner(&config, room.as_deref());
    }

    // 設定ごとに1つだけ起動する(OSCのポートは1つしか使えない)
    let id = format!("dev.harukoto.arde.{}", path.to_string_lossy().replace(['\\', '/', ':'], "-"));
    let instance = match SingleInstance::acquire(&id) {
        Ok(Acquired::Held(instance)) => instance,
        Ok(Acquired::Forwarded) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("起動できません: {error}");
            return ExitCode::FAILURE;
        }
    };
    let app = ui::Arde::new(config, path, room, instance);
    match cpui::run_in_background(app.options(), app) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn act_as_partner(config: &Config, room: Option<&str>) -> ! {
    println!("相手役を開始: {} / Ctrl+Cで終了", config.card.name);
    let api = Api::new(config);
    loop {
        let Some((room, name)) = engine::room(room) else {
            println!("今いるインスタンスが分かりません");
            thread::sleep(Duration::from_secs(3));
            continue;
        };
        match api.exchange(&room, &name) {
            Ok(partner) => println!("交換成立: {} (@{})", partner.name, partner.id),
            Err(Error::Api(code)) if code == "no_partner" => continue,
            Err(error) => println!("{error}"),
        }
        thread::sleep(Duration::from_secs(3));
    }
}
