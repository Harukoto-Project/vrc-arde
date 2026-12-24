// 交換の進め方。アバターは接触を伝えて光るだけなので、時間や条件はここで変えられる。

// ARDE/Fx の値。unity/ARDE/Editor/ArdeExchangeFx.cs の Names の順と合わせる
export const FX = { off: 0, charging: 1, success: 2, error: 3, waiting: 4 };

const DEFAULTS = {
  holdMs: 2000, // 手を重ね続ける時間
  graceMs: 200, // これより短い離れは無視する(接触は一瞬途切れることがある)
  resultMs: 1500, // 成功・失敗の演出を出す時間
};

/**
 * @param {object} io
 * @param {(value: number) => void} io.setFx
 * @param {() => Promise<boolean>} io.request 相手と交換する。成立したら true
 * @param {() => void} io.cancel 待っている申し込みを取り消す
 */
export function createExchange({ setFx, request, cancel, ...options }) {
  const { holdMs, graceMs, resultMs } = { ...DEFAULTS, ...options };
  let state = "idle"; // idle → holding → waiting → result → idle
  let touching = false;
  let released = true; // 交換のあと、手を離すまで次を始めない
  let attempt = 0; // 取り消した申し込みの返事を無視するための番号
  let holdTimer, graceTimer, resultTimer;

  function enter(next, fx) {
    clearTimeout(holdTimer);
    clearTimeout(graceTimer);
    clearTimeout(resultTimer);
    state = next;
    setFx(fx);
  }

  async function start() {
    enter("waiting", FX.waiting);
    released = false;
    const current = ++attempt;
    const ok = await request().catch(() => false);
    if (current !== attempt) return;
    enter("result", ok ? FX.success : FX.error);
    resultTimer = setTimeout(() => {
      enter("idle", FX.off);
      released = !touching;
    }, resultMs);
  }

  return {
    touch(value) {
      touching = value;
      clearTimeout(graceTimer);
      if (value) {
        if (state !== "idle" || !released) return;
        enter("holding", FX.charging);
        holdTimer = setTimeout(start, holdMs);
        return;
      }
      graceTimer = setTimeout(() => {
        released = true;
        if (state === "holding") enter("idle", FX.off);
      }, graceMs);
    },

    /** Expression Menu の「交換」。手を重ねずに申し込む */
    confirm() {
      if (state === "idle" || state === "holding") start();
    },

    /** Expression Menu の「取り消し」やアバター変更 */
    reset() {
      if (state === "waiting") {
        attempt++;
        cancel();
      }
      released = !touching;
      enter("idle", FX.off);
    },
  };
}
