import { BoxDns } from "./box-dns.ts";
import type { Limits } from "./config.ts";
import { checkPrivateAddress } from "./ip.ts";
import { isId } from "./names.ts";
import { canonicalString, importPublicKey, verifySignature } from "./sign.ts";
import type { Box, DnsProvider, RateLimiter, Store } from "./types.ts";
import { b64uDecode, randomBase32, sha256Hex, sourceKey } from "./util.ts";

export interface Deps {
  zone: string;
  dns: DnsProvider;
  store: Store;
  limiter: RateLimiter;
  limits: Limits;
  /** Unix seconds. */
  now: () => number;
  random: (n: number) => Uint8Array;
}

const HEADERS = {
  "content-type": "application/json",
  "cache-control": "no-store",
  "x-content-type-options": "nosniff",
};

class Fail extends Error {
  status: number;
  code: string;
  constructor(status: number, code: string) {
    super(code);
    this.status = status;
    this.code = code;
  }
}

function reply(status: number, body: unknown, extra: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), { status, headers: { ...HEADERS, ...extra } });
}

/** A signed call updates the box's last-seen time at most this often, and an unchanged address is published again after this long. */
const SEEN_EVERY = 86400;
const REPUBLISH_EVERY = 86400;

const TXT_RE = /^[A-Za-z0-9_-]{43}$/;
const NONCE_RE = /^[A-Za-z0-9_-]{22,43}$/;
const TS_RE = /^[0-9]{1,12}$/;

/** Reads the body with a hard size limit and no more than `max` bytes ever held. */
async function readBody(req: Request, max: number): Promise<Uint8Array> {
  const len = req.headers.get("content-length");
  if (len !== null && (!/^[0-9]+$/.test(len) || Number(len) > max)) throw new Fail(413, "too_large");
  if (!req.body) return new Uint8Array(0);
  const reader = req.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    total += value.length;
    if (total > max) {
      await reader.cancel();
      throw new Fail(413, "too_large");
    }
    chunks.push(value);
  }
  const out = new Uint8Array(total);
  let o = 0;
  for (const c of chunks) {
    out.set(c, o);
    o += c.length;
  }
  return out;
}

/** A JSON object with exactly the allowed string keys, nothing else. */
function parseObject(body: Uint8Array, keys: string[]): Record<string, string> {
  let v: unknown;
  try {
    v = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(body));
  } catch {
    throw new Fail(400, "bad_json");
  }
  if (typeof v !== "object" || v === null || Array.isArray(v)) throw new Fail(400, "bad_json");
  const o = v as Record<string, unknown>;
  const have = Object.keys(o);
  if (have.length !== keys.length || !keys.every((k) => typeof o[k] === "string")) throw new Fail(400, "bad_request");
  return o as Record<string, string>;
}

export function createHandler(d: Deps): (req: Request) => Promise<Response> {
  const bdns = new BoxDns(d.dns, d.zone);
  const L = d.limits;

  /** Checks the headers, the clock, the signature and the nonce. Returns the body bytes and the signed id. */
  async function authenticate(req: Request, url: URL, pkFor: (id: string, body: Uint8Array) => Promise<string>): Promise<{ id: string; body: Uint8Array; pk: string }> {
    if (url.search !== "" || url.hash !== "") throw new Fail(400, "bad_request");
    const ct = req.headers.get("content-type");
    const hasBody = req.method !== "DELETE";
    if (hasBody && ct !== "application/json") throw new Fail(415, "bad_content_type");
    const body = await readBody(req, L.maxBody);
    const id = req.headers.get("x-skyctl-id") ?? "";
    const ts = req.headers.get("x-skyctl-timestamp") ?? "";
    const nonce = req.headers.get("x-skyctl-nonce") ?? "";
    const sig = req.headers.get("x-skyctl-signature") ?? "";
    if (!(id === "-" || isId(id)) || !TS_RE.test(ts) || !NONCE_RE.test(nonce) || sig.length !== 86) throw new Fail(401, "unauthorized");
    if (!b64uDecode(nonce)) throw new Fail(401, "unauthorized");
    if (Math.abs(d.now() - Number(ts)) > L.skewSeconds) throw new Fail(401, "clock_skew");
    const pk = await pkFor(id, body); // throws unauthorized for an unknown id
    const canonical = await canonicalString({ method: req.method, path: url.pathname, timestamp: ts, nonce, id, body });
    if (!(await verifySignature(pk, sig, canonical))) throw new Fail(401, "unauthorized");
    // only a valid signature may fill the nonce cache
    if (await d.store.nonceSeen(id, nonce, L.nonceTtl)) throw new Fail(401, "replay");
    return { id, body, pk };
  }

  /** A call that changes nothing else writes the box at most once a day, to keep its last-seen time (`dirty`); the rest write when they change. */
  async function signedBox(req: Request, url: URL): Promise<{ box: Box; body: Uint8Array; hadChallenges: boolean; dirty: boolean }> {
    let found: Box | null = null;
    const a = await authenticate(req, url, async (id) => {
      if (id === "-") throw new Fail(401, "unauthorized");
      found = await d.store.getBox(id);
      if (!found) throw new Fail(401, "unauthorized");
      return found.pk;
    });
    const box = found as Box | null;
    if (!box) throw new Fail(401, "unauthorized");
    if (!(await d.limiter.allow(`box:${box.id}`, L.perBoxPerHour, 3600))) throw new Fail(429, "rate_limited");
    const hadChallenges = box.txts.length > 0;
    const now = d.now();
    const dirty = now - (box.seen ?? box.created) >= SEEN_EVERY;
    if (dirty) box.seen = now;
    return { box, body: a.body, hadChallenges, dirty };
  }

  /** Drops the values whose time is up (from DNS and from the box in memory); the caller saves the box. True when anything was dropped. */
  async function sweep(box: Box): Promise<boolean> {
    const now = d.now();
    const expired = box.txts.filter((t) => t.exp <= now);
    if (expired.length === 0) return false;
    box.txts = box.txts.filter((t) => t.exp > now);
    if (box.txts.length === 0) await bdns.clearChallenges(box.id);
    else for (const t of expired) await bdns.removeChallenge(box.id, t.value);
    return true;
  }

  async function register(req: Request, url: URL): Promise<Response> {
    // The signature is checked first: an unsigned or badly signed request costs the relay no counter write (a KV write each), so it cannot use up
    // the limits or the storage. Only a request signed by the key it registers is counted.
    let created: { id: string; fresh: boolean } | null = null;
    const a = await authenticate(req, url, async (id, body) => {
      if (id !== "-") throw new Fail(401, "unauthorized");
      const pk = parseObject(body, ["box_pubkey"]).box_pubkey!;
      if (!(await importPublicKey(pk))) throw new Fail(400, "bad_request");
      return pk;
    });
    const ipKey = (await sha256Hex(`ip:${sourceKey(req.headers.get("cf-connecting-ip") ?? "unknown")}`)).slice(0, 24);
    if (!(await d.limiter.allow(`reg-ip:${ipKey}`, L.registerPerIpPerHour, 3600))) throw new Fail(429, "rate_limited");
    // proof of possession done: the request was signed by the key it registers
    const known = await d.store.idByKey(a.pk);
    if (known) {
      created = { id: known, fresh: false };
    } else {
      // the global limit counts the boxes that are created, nothing else
      if (!(await d.limiter.allow("reg-all", L.registerGlobalPerHour, 3600))) throw new Fail(429, "rate_limited");
      for (let i = 0; i < 5 && !created; i++) {
        const id = randomBase32(12, d.random);
        if (!(await d.store.getBox(id))) created = { id, fresh: true };
      }
      if (!created) throw new Fail(503, "try_again");
      await d.store.createBox({ id: created.id, pk: a.pk, created: d.now(), seen: d.now(), txts: [] });
    }
    return reply(created.fresh ? 201 : 200, { id: created.id, name: `${created.id}.${d.zone}` });
  }

  async function putAddress(req: Request, url: URL): Promise<Response> {
    const { box, body, hadChallenges, dirty } = await signedBox(req, url);
    const v = checkPrivateAddress(parseObject(body, ["ip"]).ip!);
    if (!v.ok) throw new Fail(422, "ip_not_allowed");
    // the address the DNS already holds is not written again (a DNS call and a storage write each), except once a day to repair a record lost elsewhere
    const same = box.ip === v.ip && box.ipAt !== undefined && d.now() - box.ipAt < REPUBLISH_EVERY;
    if (!same) {
      await bdns.setAddress(box.id, v.ip, L.aTtl);
      box.ip = v.ip;
      box.ipAt = d.now();
    }
    if (!same || dirty) await d.store.saveBox(box, hadChallenges);
    return reply(200, { name: `${box.id}.${d.zone}`, ttl: L.aTtl });
  }

  async function putChallenge(req: Request, url: URL): Promise<Response> {
    const { box, body, hadChallenges, dirty } = await signedBox(req, url);
    const token = parseObject(body, ["token"]).token!;
    if (!TXT_RE.test(token)) throw new Fail(422, "bad_token");
    let changed = await sweep(box);
    if (!box.txts.some((t) => t.value === token)) {
      while (box.txts.length >= L.maxTxt) {
        const old = box.txts.shift()!;
        await bdns.removeChallenge(box.id, old.value);
      }
      await bdns.addChallenge(box.id, token, L.txtTtl);
      box.txts.push({ value: token, exp: d.now() + L.challengeTtl });
      changed = true;
    }
    if (changed || dirty) await d.store.saveBox(box, hadChallenges);
    return reply(200, { name: `_acme-challenge.${box.id}.${d.zone}`, ttl: L.txtTtl, expires_in: L.challengeTtl });
  }

  async function deleteChallenge(req: Request, url: URL): Promise<Response> {
    const { box, hadChallenges, dirty } = await signedBox(req, url);
    await bdns.clearChallenges(box.id); // every TXT at the name, also one the store does not remember
    box.txts = [];
    if (hadChallenges || dirty) await d.store.saveBox(box, hadChallenges);
    return reply(200, { ok: true });
  }

  async function deleteBox(req: Request, url: URL): Promise<Response> {
    const { box } = await signedBox(req, url);
    await bdns.removeBox(box.id);
    await d.store.deleteBox(box.id);
    return reply(200, { ok: true });
  }

  return async (req: Request): Promise<Response> => {
    try {
      const url = new URL(req.url);
      const key = `${req.method} ${url.pathname}`;
      switch (key) {
        case "GET /v1/health":
          return reply(200, { ok: true, v: 1 });
        case "POST /v1/register":
          return await register(req, url);
        case "PUT /v1/address":
          return await putAddress(req, url);
        case "PUT /v1/challenge":
          return await putChallenge(req, url);
        case "DELETE /v1/challenge":
          return await deleteChallenge(req, url);
        case "DELETE /v1/box":
          return await deleteBox(req, url);
      }
      const known = ["/v1/health", "/v1/register", "/v1/address", "/v1/challenge", "/v1/box"];
      if (known.includes(url.pathname)) return reply(405, { error: "method_not_allowed" });
      return reply(404, { error: "not_found" });
    } catch (e) {
      if (e instanceof Fail) return reply(e.status, { error: e.code }, e.status === 429 ? { "retry-after": "3600" } : {});
      // provider or storage failure: say nothing about it, log nothing
      return reply(502, { error: "upstream_error" });
    }
  };
}

/** The scheduled sweep: remove every TXT value whose time is up. Returns how many were removed. */
export async function sweepChallenges(d: Pick<Deps, "dns" | "store" | "zone" | "now">): Promise<number> {
  const bdns = new BoxDns(d.dns, d.zone);
  let n = 0;
  for (const id of await d.store.withChallenges()) {
    const box = await d.store.getBox(id);
    if (!box) continue;
    const now = d.now();
    const gone = box.txts.filter((t) => t.exp <= now);
    if (gone.length === 0) continue;
    box.txts = box.txts.filter((t) => t.exp > now);
    if (box.txts.length === 0) await bdns.clearChallenges(id);
    else for (const t of gone) await bdns.removeChallenge(id, t.value);
    n += gone.length;
    await d.store.saveBox(box, true);
  }
  return n;
}

/** The scheduled clean-up: a box that has not made a signed call for `staleAfter` seconds is removed with its records and its registration (a
 * reflashed, forgotten or abandoned box would otherwise keep a private address in public DNS and a place in the store for ever). At most `max` boxes
 * a run (a Worker run has a small allowance of outside calls); the rest follow in the next runs. Returns how many were removed. */
export async function sweepStale(d: Pick<Deps, "dns" | "store" | "zone" | "now">, staleAfter: number, max = 4): Promise<number> {
  const bdns = new BoxDns(d.dns, d.zone);
  const now = d.now();
  let removed = 0;
  let reads = 0;
  for (const e of await d.store.listBoxes()) {
    if (removed >= max) break;
    let seen = e.seen;
    if (seen === undefined) {
      // stored before the last-seen time existed: read it (a few a run), and judge by what it has
      if (reads++ >= 10) continue;
      const b = await d.store.getBox(e.id);
      if (!b) continue;
      seen = b.seen ?? b.created;
    }
    if (now - seen < staleAfter) continue;
    await bdns.removeBox(e.id);
    await d.store.deleteBox(e.id);
    removed++;
  }
  return removed;
}
