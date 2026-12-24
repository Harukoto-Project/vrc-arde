<p align="center">
  <img src="assets/logo.svg" alt="ARDE のロゴ" width="180">
</p>

<h1 align="center">ARDE</h1>

<p align="center">VRChat の名刺交換アプリ</p>

同じインスタンスにいる相手と手を重ねると、自己紹介カード(名刺)を交換できます。デスクトップアプリ(Rust)、API(Cloudflare Workers + D1)、アバター用ギミック(Unity)で構成されています。

## 主な機能

- **自己紹介カード**: 名前、ひとこと、リンク、VRChat 名、X、環境、活動時間帯、好き・苦手などを登録。配色(4色)、明暗、写真の左右を選べます
- **名刺交換**: 手を2秒重ねるか、アプリや Expression Menu のボタンで申し込みます。結果はデスクトップと SteamVR に通知します
- **名刺帳**: 受け取った名刺の検索、並べ替え、削除
- **ブロック**: ブロックした相手とは組にならず、お互いの受け取った名刺も消えます
- **画像保存**: 名刺を拡大表示して PNG で保存
- **写真**: API で WebP に圧縮し、AES-GCM で暗号化して SeaweedFS に保存
- **VRChat / OSC 連携**: VRChat のログから今いるインスタンスを読み、OSC でアバターと通信します(既定は受信 9001、送信 9000)
- **トレイ常駐**: ウィンドウを閉じても待ち受けを続けます
- **多言語**: 日本語、English、한국어、繁體中文、简体中文
- **スパム対策**: アプリの署名の検証、レート制限、1日の新規登録数の上限、招待コード(任意)

## ディレクトリ構成

```
app/        デスクトップアプリ(Rust / CPUI)
  src/      画面、交換の処理、OSC、VRChat ログ、SteamVR 通知
  arde.mjs  コマンドライン版のアプリ(Node.js)
  lib/      arde.mjs と tools/ が使うモジュール
  test.mjs  lib/ のテスト
api/        API(Cloudflare Workers + Hono)
  src/      ルーティング、交換の組み合わせ(Durable Object)、写真の処理
  migrations/  D1 のマイグレーション
  test/     Vitest のテスト
unity/ARDE/ アバター用プレハブとアニメーター、生成用のエディタースクリプト
tools/      sim.mjs(アバターの代わりに OSC を送るテスト用スクリプト)
assets/     ロゴとアイコン
```

## ローカルで動かす

必要なもの: Node.js、Rust(edition 2024 対応版)、写真を使う場合は [SeaweedFS](https://github.com/seaweedfs/seaweedfs)

### 1. API

```sh
cd api
npm ci
cp .dev.vars.example .dev.vars
npm run setup   # ローカルの D1 にマイグレーションを適用
npm run dev     # http://127.0.0.1:8787
```

写真を使う場合は、`.dev.vars` の `PHOTO_ENCRYPTION_KEY` に `openssl rand -base64 32` の値を設定し、別のターミナルで SeaweedFS を起動してバケットを作ります。

```sh
weed server -s3
echo 's3.bucket.create -name arde' | weed shell
```

| 環境変数 | 内容 |
| --- | --- |
| `APP_KEY` | アプリの署名鍵。アプリの `ARDE_APP_KEY` と同じ値 |
| `INVITE_CODE` | 設定すると、新規登録に招待コードが必要 |
| `REGISTRATIONS_PER_DAY` | 回線ごとの1日の新規登録数(既定 5) |
| `PHOTO_ENCRYPTION_KEY` | 写真の暗号鍵(32バイトを Base64 で指定) |
| `SEAWEEDFS_ENDPOINT` | S3 API の URL(ローカル以外は `https://`) |
| `SEAWEEDFS_BUCKET` | バケット名 |
| `SEAWEEDFS_PREFIX` | 保存先の接頭辞(既定 `photos`) |
| `SEAWEEDFS_REGION` | リージョン(既定 `us-east-1`) |
| `SEAWEEDFS_ACCESS_KEY` / `SEAWEEDFS_SECRET_KEY` | S3 の認証情報(認証なしなら両方とも空) |

### 2. アプリ

```sh
cd app
cargo run
```

開発ビルドは、指定がなければ `http://127.0.0.1:8787` と署名鍵 `dev-app-key` を使います。

VRChat なしで試すときは `cargo run -- --room test` で起動し、リポジトリ直下で相手役を動かします。

```sh
node tools/sim.mjs --room test
```

ほかの操作は `tools/sim.mjs` の冒頭を参照してください。

### 3. アバター

VRChat Avatars SDK と Modular Avatar を入れた Unity プロジェクトに `unity/ARDE` をコピーし、`ARDE.prefab` をアバターの直下に置いてアップロードします。VRChat 側では OSC を有効にしてください。

## テスト

```sh
(cd api && npm run check && npm test)
(cd app && cargo test && cargo clippy --all-targets -- -D warnings)
node --test app/test.mjs
```

## デプロイ

### API

```sh
cd api
npx wrangler d1 create arde
```

表示された `database_id` を `wrangler.jsonc` の `d1_databases` に追加してから、続けて実行します。

```sh
npx wrangler d1 migrations apply arde --remote
npx wrangler deploy
npx wrangler secret put APP_KEY
```

写真を使う場合は、`PHOTO_ENCRYPTION_KEY` と `SEAWEEDFS_*` も `npx wrangler secret put` で設定します。必要に応じて `INVITE_CODE` と `REGISTRATIONS_PER_DAY` も設定してください。`PHOTO_ENCRYPTION_KEY` を変えたり失ったりすると、保存済みの写真は読めなくなります。

### アプリ(Windows)

リリースビルドには `ARDE_API_URL`(`https://` 必須)と `ARDE_APP_KEY`(API の `APP_KEY` と同じ値)が必要です。

PowerShell(Windows 上):

```powershell
cd app
$env:ARDE_API_URL = "https://arde-api.example.workers.dev"
$env:ARDE_APP_KEY = "<APP_KEY>"
cargo build --release
```

Linux からのクロスビルド(MinGW-w64 が必要):

```sh
rustup target add x86_64-pc-windows-gnu
cd app
ARDE_API_URL=https://arde-api.example.workers.dev ARDE_APP_KEY='<APP_KEY>' \
  cargo build --release --target x86_64-pc-windows-gnu
```

実行ファイルは `app/target/release/arde.exe`(クロスビルドは `app/target/x86_64-pc-windows-gnu/release/arde.exe`)です。`assets/icon.ico` はビルド時に埋め込まれます。

設定と鍵は `%APPDATA%\ARDE\config.json` に保存されます。鍵を失うと名刺を更新できなくなります。
