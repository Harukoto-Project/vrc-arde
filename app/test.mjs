import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { createExchange, FX } from "./lib/exchange.mjs";
import { encodeInt, parseOsc } from "./lib/osc.mjs";
import { parseLog } from "./lib/vrchat.mjs";

function setup(result = true) {
  mock.timers.enable({ apis: ["setTimeout"] });
  const fx = [];
  const calls = { request: 0, cancel: 0 };
  const session = createExchange({
    setFx: (value) => fx.push(value),
    request: async () => (calls.request++, result),
    cancel: () => calls.cancel++,
  });
  const tick = async (ms) => {
    mock.timers.tick(ms);
    await new Promise((done) => setImmediate(done));
  };
  return { session, fx, calls, tick };
}

test("2秒重ねると交換し、手を離すまで次は始まらない", async (t) => {
  t.after(() => mock.timers.reset());
  const { session, fx, calls, tick } = setup();
  session.touch(true);
  await tick(2000);
  assert.deepEqual(fx, [FX.charging, FX.waiting, FX.success]);
  await tick(1500);
  session.touch(true);
  await tick(3000);
  assert.equal(calls.request, 1);
  session.touch(false);
  await tick(200);
  session.touch(true);
  await tick(2000);
  assert.equal(calls.request, 2);
});

test("途中で離すと最初から。一瞬の途切れは無視する", async (t) => {
  t.after(() => mock.timers.reset());
  const { session, fx, calls, tick } = setup();
  session.touch(true);
  await tick(1000);
  session.touch(false);
  await tick(200);
  assert.equal(fx.at(-1), FX.off);

  session.touch(true);
  await tick(1000);
  session.touch(false);
  await tick(100);
  session.touch(true);
  await tick(900);
  assert.equal(calls.request, 1);
});

test("メニューで申し込み、取り消すと返事を無視する", async (t) => {
  t.after(() => mock.timers.reset());
  const { session, fx, calls, tick } = setup(false);
  session.confirm();
  session.reset();
  await tick(5000);
  assert.deepEqual(fx, [FX.waiting, FX.off]);
  assert.deepEqual(calls, { request: 1, cancel: 1 });
});

test("OSCの整数を読み書きできる", () => {
  const [packet] = parseOsc(encodeInt("/avatar/parameters/ARDE/Fx", 4));
  assert.deepEqual(packet, { address: "/avatar/parameters/ARDE/Fx", value: 4 });
});

test("ログから今のインスタンスと自分の名前を読む", () => {
  const log = [
    "[Behaviour] Joining or Creating Room: Home",
    "[Behaviour] Joining wrld_a:1~region(jp)",
    '[Behaviour] Initialized PlayerAPI "わたし" is local',
    '[Behaviour] Initialized PlayerAPI "あいて" is remote',
  ].join("\n");
  assert.deepEqual(parseLog(log), { instance: "wrld_a:1~region(jp)", name: "わたし" });
  assert.equal(parseLog(log + "\n[Behaviour] OnLeftRoom").instance, null);
});
