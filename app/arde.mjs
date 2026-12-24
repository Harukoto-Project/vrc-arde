// ARDEのアプリ。IDと名刺はここで設定し、アバターの接触を受けて交換する。
//   node arde.mjs card --id harukoto --name はること [--message ひとこと] [--link https://...]
//   node arde.mjs            交換を待ち受ける
//   node arde.mjs partner    1人で試すとき用の相手役(--config で別の名刺を指定する)
import { createHash, randomBytes } from "node:crypto";
import dgram from "node:dgram";
import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { createExchange } from "./lib/exchange.mjs";
import { encodeInt, parseOsc } from "./lib/osc.mjs";
import { signedHeaders } from "./lib/sign.mjs";
import { currentRoom } from "./lib/vrchat.mjs";

const GIMMICK_VERSION = 1;
const PREFIX = "/avatar/parameters/ARDE/";
const ERRORS = {
  no_partner: "相手が見つかりませんでした(相手のアプリは起動していますか)",
  busy: "同時に3人以上が申し込みました。もう一度お試しください",
  no_card: "名刺が未登録です。先に card コマンドで登録してください",
  id_taken: "そのIDは使われています",
  invite_required: "招待コードが必要です(--invite で指定してください)",
  invalid_card: "名刺の内容が正しくありません。IDは英小文字・数字・_- の3〜32文字、リンクは https:// で5件までです",
  rate_limited: "短時間に試しすぎです。少し待ってください",
};

const { values: options, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    config: { type: "string", default: fileURLToPath(new URL("config.json", import.meta.url)) },
    api: { type: "string" },
    id: { type: "string" },
    name: { type: "string" },
    message: { type: "string" },
    link: { type: "string", multiple: true },
    invite: { type: "string" },
    room: { type: "string" }, // VRChatなしで試すとき、インスタンスの代わりにする文字列
    solo: { type: "boolean", default: false }, // 自分の左手を相手の手とみなす
    in: { type: "string", default: "9001" },
    out: { type: "string", default: "9000" },
  },
});
const command = positionals[0] ?? "run";
const configPath = resolve(options.config);
const historyPath = configPath.replace(/\.json$/, "") + ".history.jsonl";

const config = existsSync(configPath)
  ? JSON.parse(readFileSync(configPath, "utf8"))
  : { api: "http://127.0.0.1:8787", key: randomBytes(32).toString("hex"), card: {} };
if (options.api) config.api = options.api;

function log(message) {
  console.log(`${new Date().toLocaleTimeString("ja-JP")} ${message}`);
}

function call(method, path, body, headers = {}) {
  const payload = JSON.stringify(body);
  return fetch(config.api + path, {
    method,
    headers: { ...signedHeaders(config.key, method, path, payload), "content-type": "application/json", ...headers },
    body: payload,
    signal: AbortSignal.timeout(20_000),
  });
}

async function explain(response) {
  const { error } = await response.json().catch(() => ({}));
  return ERRORS[error] ?? `APIエラー: ${response.status}`;
}

async function saveCard() {
  const card = { ...config.card };
  for (const field of ["id", "name", "message"]) if (options[field] !== undefined) card[field] = options[field];
  if (options.link) card.links = options.link.filter(Boolean);
  if (!card.id || !card.name) throw new Error("--id と --name を指定してください");

  const response = await call("PUT", "/v1/card", card, options.invite ? { "x-invite-code": options.invite } : {});
  if (!response.ok) throw new Error(await explain(response));
  writeFileSync(configPath, JSON.stringify({ ...config, card }, null, 2) + "\n");
  log(`名刺を登録しました: ${card.id} (${card.name})`);
  log(`設定と鍵は ${configPath} に保存しました。鍵は他の人に渡さないでください`);
}

let room; // 申し込み中のインスタンス(取り消しに使う)

/** 相手と交換する。戻り値は API のエラー名か null(成立) */
async function exchange() {
  const { instance, name } = options.room ? { instance: options.room, name: "" } : await currentRoom();
  if (!instance) {
    log("今いるインスタンスが分かりません(VRChatのログを確認してください)");
    return "no_room";
  }
  room = createHash("sha256").update(instance).digest("hex");

  const response = await call("POST", "/v1/exchange", { room, vrcName: name });
  if (!response.ok) {
    const { error } = await response.json().catch(() => ({}));
    return error ?? String(response.status);
  }

  const { partner } = await response.json();
  appendFileSync(historyPath, JSON.stringify({ at: new Date().toISOString(), ...partner }) + "\n");
  log(`★ 交換成立: ${partner.name} (ID: ${partner.id})`);
  if (partner.vrcName) log(`  VRChat名: ${partner.vrcName}`);
  if (partner.message) log(`  ひとこと: ${partner.message}`);
  for (const link of partner.links) log(`  リンク: ${link}`);
  return null;
}

function run() {
  const socket = dgram.createSocket("udp4");
  const send = (name, value) => socket.send(encodeInt(PREFIX + name, value), Number(options.out), "127.0.0.1");

  const session = createExchange({
    setFx: (value) => send("Fx", value),
    async request() {
      log("相手を待っています…");
      try {
        const error = await exchange();
        if (error && error !== "cancelled" && error !== "no_room") log(ERRORS[error] ?? `APIエラー: ${error}`);
        return !error;
      } catch (error) {
        log(`APIに接続できません (${config.api}): ${error.message}`);
        return false;
      }
    },
    cancel() {
      log("取り消しました");
      call("DELETE", "/v1/exchange", { room }).catch(() => {});
    },
  });

  const contact = { Touch: false, Self: false };
  function handle({ address, value }) {
    if (address === "/avatar/change") return session.reset();
    if (!address.startsWith(PREFIX)) return;
    const name = address.slice(PREFIX.length);

    if (name === "Touch" || (name === "Self" && options.solo)) {
      contact[name] = value;
      session.touch(contact.Touch || contact.Self);
    } else if (name === "Menu" && value === 1) session.confirm();
    else if (name === "Menu" && value === 2) session.reset();
    else if (name === "Version" && value > GIMMICK_VERSION) log("アバターのギミックが新しい版です。アプリを更新してください");
  }

  socket.on("message", (message) => {
    for (const packet of parseOsc(message)) handle(packet);
  });
  socket.on("error", (error) => {
    console.error(
      error.code === "EADDRINUSE"
        ? `ポート ${options.in} は他のOSCアプリが使用中です。そのアプリを終了してください。`
        : error.message,
    );
    process.exit(1);
  });
  socket.bind(Number(options.in), "127.0.0.1", () => {
    log(`待ち受け開始: ${config.card.id} (${config.card.name}) / Ctrl+Cで終了`);
    if (options.solo) log("ソロモード: 自分の左手を重ねても始まります");
  });
  process.on("SIGINT", () => {
    socket.send(encodeInt(PREFIX + "Fx", 0), Number(options.out), "127.0.0.1", () => process.exit(0));
  });
}

async function actAsPartner() {
  log(`相手役を開始: ${config.card.name} / Ctrl+Cで終了`);
  for (;;) {
    const error = await exchange();
    if (error && error !== "no_partner") log(ERRORS[error] ?? `エラー: ${error}`);
    if (error !== "no_partner") await new Promise((done) => setTimeout(done, 3000));
  }
}

try {
  if (command === "card") await saveCard();
  else if (!config.card.id) throw new Error(ERRORS.no_card);
  else if (command === "run") run();
  else if (command === "partner") await actAsPartner();
  else throw new Error(`不明なコマンドです: ${command}`);
} catch (error) {
  console.error(error.cause?.code === "ECONNREFUSED" ? `APIに接続できません (${config.api})` : error.message);
  process.exitCode = 1;
}
