import { DurableObject } from "cloudflare:workers";

const WAIT_MS = 10_000; // 相手を待つ時間
const SETTLE_MS = 1_500; // 2人そろってから、3人目がいないか確かめる時間

export interface Profile {
  id: string;
  name: string;
  message: string;
  links: string[];
  vrcName: string;
}

export type Outcome = { partner: Profile } | { error: "no_partner" | "busy" | "cancelled" };

interface Waiting {
  profile: Profile;
  done: (outcome: Outcome) => void;
}

/**
 * インスタンス1つにつき1つ。同じタイミングで交換を申し込んだ2人を組にする。
 * 待っている間はリクエストが開いたままなので、状態はメモリだけに持つ。
 */
export class Room extends DurableObject<Env> {
  private waiting = new Map<string, Waiting>();
  private timer: number | null = null;

  join(profile: Profile): Promise<Outcome> {
    return new Promise((done) => {
      this.leave(profile.id);
      this.waiting.set(profile.id, { profile, done });
      if (this.waiting.size === 1) this.schedule(WAIT_MS);
      if (this.waiting.size === 2) this.schedule(SETTLE_MS);
    });
  }

  leave(id: string): void {
    this.waiting.get(id)?.done({ error: "cancelled" });
    this.waiting.delete(id);
    if (this.waiting.size === 0) clearTimeout(this.timer);
  }

  private schedule(ms: number) {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.settle(), ms);
  }

  private settle() {
    const entries = [...this.waiting.values()];
    this.waiting.clear();
    const [a, b] = entries;
    if (entries.length === 2 && a && b) {
      a.done({ partner: b.profile });
      b.done({ partner: a.profile });
      return;
    }
    // 3人以上だと誰と誰の交換か決められないので、全員やり直し
    const error = entries.length > 2 ? "busy" : "no_partner";
    for (const entry of entries) entry.done({ error });
  }
}
