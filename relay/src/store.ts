import type { Box, RateLimiter, Store } from "./types.ts";

export class MemoryStore implements Store {
  boxes = new Map<string, Box>();
  keys = new Map<string, string>();
  nonces = new Map<string, number>();
  private now: () => number;
  constructor(now: () => number) {
    this.now = now;
  }

  async getBox(id: string) {
    const b = this.boxes.get(id);
    return b ? structuredClone(b) : null;
  }
  async putBox(box: Box) {
    this.boxes.set(box.id, structuredClone(box));
    this.keys.set(box.pk, box.id);
  }
  async deleteBox(id: string) {
    const b = this.boxes.get(id);
    if (b) this.keys.delete(b.pk);
    this.boxes.delete(id);
  }
  async idByKey(pk: string) {
    return this.keys.get(pk) ?? null;
  }
  async nonceSeen(id: string, nonce: string, ttl: number) {
    const now = this.now();
    for (const [k, exp] of this.nonces) if (exp <= now) this.nonces.delete(k);
    const key = `${id}:${nonce}`;
    if (this.nonces.has(key)) return true;
    this.nonces.set(key, now + ttl);
    return false;
  }
  async withChallenges() {
    return [...this.boxes.values()].filter((b) => b.txts.length > 0).map((b) => b.id);
  }
}

export class MemoryLimiter implements RateLimiter {
  private hits = new Map<string, { n: number; end: number }>();
  private now: () => number;
  constructor(now: () => number) {
    this.now = now;
  }
  async allow(key: string, limit: number, windowSeconds: number) {
    const now = this.now();
    const h = this.hits.get(key);
    if (!h || h.end <= now) {
      this.hits.set(key, { n: 1, end: now + windowSeconds });
      return limit >= 1;
    }
    if (h.n >= limit) return false;
    h.n++;
    return true;
  }
}

/** The subset of Cloudflare KV that the relay uses. */
export interface KvLike {
  get(key: string): Promise<string | null>;
  put(key: string, value: string, opts?: { expirationTtl?: number }): Promise<void>;
  delete(key: string): Promise<void>;
  list(opts: { prefix: string }): Promise<{ keys: { name: string }[] }>;
}

/** KV is eventually consistent and has no atomic increment: the limits and the nonce check are best effort across data centres (see README,
 * threat model). A Durable Object can replace this class behind the same two interfaces. */
export class KvStore implements Store, RateLimiter {
  private kv: KvLike;
  constructor(kv: KvLike, _now: () => number) {
    this.kv = kv;
  }

  async getBox(id: string) {
    const v = await this.kv.get(`box:${id}`);
    return v ? (JSON.parse(v) as Box) : null;
  }
  async putBox(box: Box) {
    await this.kv.put(`box:${box.id}`, JSON.stringify(box));
    await this.kv.put(`pk:${box.pk}`, box.id);
    if (box.txts.length > 0) await this.kv.put(`ch:${box.id}`, "1");
    else await this.kv.delete(`ch:${box.id}`);
  }
  async deleteBox(id: string) {
    const b = await this.getBox(id);
    if (b) await this.kv.delete(`pk:${b.pk}`);
    await this.kv.delete(`box:${id}`);
    await this.kv.delete(`ch:${id}`);
  }
  async idByKey(pk: string) {
    return this.kv.get(`pk:${pk}`);
  }
  async nonceSeen(id: string, nonce: string, ttl: number) {
    const key = `n:${id}:${nonce}`;
    if ((await this.kv.get(key)) !== null) return true;
    await this.kv.put(key, "1", { expirationTtl: Math.max(60, ttl) });
    return false;
  }
  async withChallenges() {
    return (await this.kv.list({ prefix: "ch:" })).keys.map((k) => k.name.slice(3));
  }
  async allow(key: string, limit: number, windowSeconds: number) {
    const k = `rl:${key}`;
    const raw = await this.kv.get(k);
    const n = raw ? Number(raw) : 0;
    if (n >= limit) return false;
    await this.kv.put(k, String(n + 1), { expirationTtl: Math.max(60, windowSeconds) });
    return true;
  }
}
