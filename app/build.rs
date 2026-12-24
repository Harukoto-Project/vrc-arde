//! 接続先とアプリの署名鍵はビルド時に環境変数で指定する。鍵はリポジトリに置かない。
//!   ARDE_API_URL  APIのURL
//!   ARDE_APP_KEY  サーバーの APP_KEY と同じ値

use std::env;

fn main() {
    let release = env::var("PROFILE").is_ok_and(|profile| profile == "release");
    // 開発ビルドは、手元の wrangler dev(api/.dev.vars)につなぐ
    for (name, development) in [("ARDE_API_URL", "http://127.0.0.1:8787"), ("ARDE_APP_KEY", "dev-app-key")] {
        println!("cargo:rerun-if-env-changed={name}");
        let value = env::var(name).unwrap_or_default();
        assert!(!release || !value.is_empty(), "リリースビルドには {name} が必要です");
        let value = if value.is_empty() { development.to_owned() } else { value };
        assert!(!release || name != "ARDE_API_URL" || value.starts_with("https://"), "{name} は https:// で指定してください");
        println!("cargo:rustc-env={name}={value}");
    }

    println!("cargo:rerun-if-changed=../assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows")
        && let Err(error) = winresource::WindowsResource::new().set_icon("../assets/icon.ico").compile()
    {
        assert!(!release, "実行ファイルにアイコンを埋め込めません: {error}");
        println!("cargo:warning=実行ファイルにアイコンを埋め込めません: {error}");
    }
}
