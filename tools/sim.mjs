// アプリのテスト用。アバターの代わりに OSC を送り、相手役として API に申し込む。
//
//   node tools/sim.mjs [操作] [--room 文字列] [--config パス] [--fx]
//
//   touch    手を2秒重ねて、相手役と交換する (省略時)
//   menu     Expression Menu の「交換」で、相手役と交換する
//   alone    相手役なしで手を重ねる (約12秒後に「相手が見つかりません」)
//   release  1秒で手を離す (何も起きないのが正しい)
//   cancel   申し込んでから「取り消し」
//   busy     相手役2人が同時に申し込む (3人以上の失敗)
//   cleanup  相手役の名刺を消す (アプリの名刺帳からも消える)
//
//   --room   アプリに --room を付けて起動したときは、同じ文字列を指定する。
//            省略すると、アプリと同じく VRChat のログから今のインスタンスを読む
//   --fx     アプリがアバターに送る値を表示する。VRChat への値を横取りするので、VRChat を使わないときだけ
import { createHash, randomBytes } from "node:crypto";
import dgram from "node:dgram";
import { mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { parseArgs } from "node:util";
import { signedHeaders } from "../app/lib/sign.mjs";

const PREFIX = "/avatar/parameters/ARDE/";
const FX = ["消灯", "チャージ中", "成功", "失敗", "相手を待っている"];

const { values: options, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    config: { type: "string", default: join(process.env.APPDATA ?? homedir(), "ARDE", "config.json") },
    room: { type: "string" },
    fx: { type: "boolean", default: false },
  },
});
const action = positionals[0] ?? "touch";

function readJson(path) {
  try {
    return JSON.parse(readFileSync(path, "utf8"));
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
}

// 接続先と署名鍵は、アプリのビルドと同じ環境変数で指定する(省略時は手元の wrangler dev)
const config = { osc_in: 9001, osc_out: 9000, ...readJson(options.config), api: process.env.ARDE_API_URL ?? "http://127.0.0.1:8787" };
const partnersPath = join(dirname(options.config), "sim-partners.json");

function log(message) {
  console.log(`${new Date().toLocaleTimeString("ja-JP")} ${message}`);
}

// ---- アプリへの OSC ----

const socket = dgram.createSocket("udp4");

function padded(text) {
  const bytes = Buffer.from(text, "utf8");
  return Buffer.concat([bytes, Buffer.alloc(4 - (bytes.length % 4))]);
}

function send(name, value) {
  const parts = [padded(PREFIX + name)];
  if (typeof value === "boolean") parts.push(padded(value ? ",T" : ",F"));
  else {
    const argument = Buffer.alloc(4);
    argument.writeInt32BE(value);
    parts.push(padded(",i"), argument);
  }
  return new Promise((done, fail) =>
    socket.send(Buffer.concat(parts), config.osc_in, "127.0.0.1", (error) => (error ? fail(error) : done())),
  );
}

async function hold(ms) {
  log("手を重ねる");
  await send("Touch", true);
  await sleep(ms);
  log("手を離す");
  await send("Touch", false);
}

/** Expression Menu のボタンは、押している間だけ値が入る */
async function press(value, label) {
  log(`メニュー「${label}」`);
  await send("Menu", value);
  await sleep(100);
  await send("Menu", 0);
}

/** 自分で bind できたら、アプリは待ち受けていない */
function appIsListening() {
  return new Promise((done) => {
    const probe = dgram.createSocket("udp4");
    probe.once("error", () => done(true));
    probe.bind(config.osc_in, "127.0.0.1", () => probe.close(() => done(false)));
  });
}

function watchFx() {
  const receiver = dgram.createSocket("udp4");
  receiver.on("message", (message) => {
    if (!message.toString("utf8").startsWith(`${PREFIX}Fx\0`)) return;
    const value = message.readInt32BE(message.length - 4);
    log(`  アプリ → アバター: Fx=${value} (${FX[value] ?? "?"})`);
  });
  receiver.on("error", (error) => log(`Fx を受け取れません: ${error.message}`));
  receiver.bind(config.osc_out, "127.0.0.1");
  return receiver;
}

// ---- 相手役 ----

/** アプリと同じ方法で、今いるインスタンスを決める */
function room() {
  let instance = options.room ?? null;
  if (instance === null) {
    const dir = join(process.env.USERPROFILE ?? homedir(), "AppData", "LocalLow", "VRChat", "VRChat");
    let files = [];
    try {
      files = readdirSync(dir).filter((file) => /^output_log_.*\.txt$/.test(file));
    } catch {}
    const latest = files.sort((a, b) => statSync(join(dir, b)).mtimeMs - statSync(join(dir, a)).mtimeMs)[0];
    if (latest) {
      for (const line of readFileSync(join(dir, latest), "utf8").split("\n")) {
        const event = line.split("[Behaviour] ")[1];
        if (event?.startsWith("Joining wrld_")) instance = event.split(/\s+/)[1];
        else if (event?.startsWith("OnLeftRoom")) instance = null;
      }
    }
  }
  if (instance === null) {
    throw new Error("今いるインスタンスが分かりません。VRChat を使わないなら、アプリとこのスクリプトの両方に --room test を付けてください");
  }
  return createHash("sha256").update(instance).digest("hex");
}

async function call(key, method, path, body) {
  const payload = body ? JSON.stringify(body) : undefined;
  const response = await fetch(config.api + path, {
    method,
    headers: { ...signedHeaders(key, method, path, payload), "content-type": "application/json" },
    body: payload,
    signal: AbortSignal.timeout(20_000),
  }).catch((error) => {
    throw new Error(`API に接続できません (${config.api}): ${error.cause?.code ?? error.message}`);
  });
  const text = await response.text();
  return { ok: response.ok, status: response.status, body: text ? JSON.parse(text) : {} };
}

/** 相手役の鍵は使い回す(名刺帳に毎回別人が増えないように) */
async function partners(count) {
  const keys = readJson(partnersPath) ?? [];
  while (keys.length < count) keys.push(randomBytes(32).toString("hex"));
  mkdirSync(dirname(partnersPath), { recursive: true });
  writeFileSync(partnersPath, JSON.stringify(keys));

  return Promise.all(
    keys.slice(0, count).map(async (key, index) => {
      const card = {
        id: `sim-${createHash("sha256").update(key).digest("hex").slice(0, 8)}`,
        name: index === 0 ? "テスト相手" : `テスト相手${index + 1}`,
        message: "sim.mjs の相手役です",
        links: ["https://example.com"],
      };
      const saved = await call(key, "PUT", "/v1/card", card);
      if (!saved.ok) throw new Error(`相手役の名刺を登録できません: ${saved.body.error ?? saved.status}`);
      return { name: card.name, exchange: (hash) => call(key, "POST", "/v1/exchange", { room: hash, vrcName: card.name }) };
    }),
  );
}

/** アプリ側の操作をしながら、相手役を delay ミリ秒後に申し込ませる */
async function withPartners(count, operate, delay = 0) {
  const hash = room();
  const list = await partners(count);
  const request = async (partner) => ({ partner, result: await partner.exchange(hash) });
  const [results] = await Promise.all([sleep(delay).then(() => Promise.all(list.map(request))), operate()]);
  for (const { partner, result } of results) {
    if (result.ok) log(`${partner.name}: 交換成立。受け取った名刺 → ${result.body.partner.name} (@${result.body.partner.id})`);
    else if (result.body.error === "no_partner") {
      log(`${partner.name}: アプリからの申し込みが届きませんでした(名刺の登録と、--room の指定を確認してください)`);
    } else log(`${partner.name}: ${result.body.error === "busy" ? "3人以上いたので失敗 (busy)" : (result.body.error ?? result.status)}`);
  }
}

// ---- 操作 ----

const actions = {
  touch: () => withPartners(1, () => hold(2500)),
  menu: () => withPartners(1, () => press(1, "交換")),
  // 相手役どうしで組にならないように、アプリが申し込んだ後(2秒後)に入る
  busy: () => withPartners(2, () => hold(3000), 2300),
  async alone() {
    await hold(2500);
    log("約10秒後に、アプリに「相手が見つかりませんでした」が出ます");
    if (options.fx) await sleep(12_000);
  },
  async release() {
    await hold(1000);
    await sleep(500);
  },
  async cancel() {
    await press(1, "交換");
    await sleep(1500);
    await press(2, "取り消し");
    await sleep(500);
  },
  async cleanup() {
    for (const key of readJson(partnersPath) ?? []) await call(key, "DELETE", "/v1/card");
    rmSync(partnersPath, { force: true });
    log("相手役の名刺を消しました");
  },
};

let receiver;
try {
  if (!Object.hasOwn(actions, action)) throw new Error(`不明な操作です: ${action} (${Object.keys(actions).join(" / ")})`);
  if (action !== "cleanup" && !(await appIsListening())) {
    throw new Error(`アプリがポート ${config.osc_in} で待ち受けていません。先にアプリを起動してください`);
  }
  if (options.fx) receiver = watchFx();
  await actions[action]();
  if (options.fx) await sleep(2000); // 結果の演出が消えるまで
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
} finally {
  socket.close();
  receiver?.close();
}
