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

export interface Participant {
  keyHash: string;
  profile: Profile;
  /** この人がブロックした、またはこの人をブロックした相手の keyHash */
  blocked: string[];
}

export type Outcome = { partner: Participant } | { error: "no_partner" | "busy" | "cancelled" };

interface Waiting {
  participant: Participant;
  done: (outcome: Outcome) => void;
}

/**
 * インスタンス1つにつき1つ。同じタイミングで交換を申し込んだ2人を組にする。
 * 待っている間はリクエストが開いたままなので、状態はメモリだけに持つ。
 */
export class Room extends DurableObject<Env> {
  private waiting = new Map<string, Waiting>();
  private timer: number | null = null;

  join(participant: Participant): Promise<Outcome> {
    return new Promise((done) => {
      this.leave(participant.keyHash);
      this.waiting.set(participant.keyHash, { participant, done });
      if (this.waiting.size === 1) this.schedule(WAIT_MS);
      if (this.waiting.size === 2) this.schedule(SETTLE_MS);
    });
  }

  leave(keyHash: string): void {
    this.waiting.get(keyHash)?.done({ error: "cancelled" });
    this.waiting.delete(keyHash);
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
    if (entries.length === 2 && a && b && !a.participant.blocked.includes(b.participant.keyHash)) {
      a.done({ partner: b.participant });
      b.done({ partner: a.participant });
      return;
    }
    // 3人以上だと誰と誰の交換か決められないので、全員やり直し。
    // ブロックしている相手同士は、相手がいないのと同じ扱いにする
    const error = entries.length > 2 ? "busy" : "no_partner";
    for (const entry of entries) entry.done({ error });
  }
}
