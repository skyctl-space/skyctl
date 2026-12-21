import { DEFAULT_LIMITS, type Limits } from "../src/config.ts";
import { FakeDns } from "../src/dns-fake.ts";
import { createHandler } from "../src/handler.ts";
import { canonicalString, signCanonical } from "../src/sign.ts";
import { MemoryLimiter, MemoryStore } from "../src/store.ts";
import { b64uEncode } from "../src/util.ts";

export const ZONE = "box.test.example";
const PKCS8_PREFIX = "302e020100300506032b657004220420";

export interface TestKey {
  priv: CryptoKey;
  pub: string;
}

export async function keyFromSeed(seedHex: string): Promise<TestKey> {
  const der = Uint8Array.from(Buffer.from(PKCS8_PREFIX + seedHex, "hex"));
  const priv = await crypto.subtle.importKey("pkcs8", der, { name: "Ed25519" }, true, ["sign"]);
  const jwk = await crypto.subtle.exportKey("jwk", priv);
  return { priv, pub: jwk.x! };
}

export async function randomKey(): Promise<TestKey> {
  const seed = Buffer.from(crypto.getRandomValues(new Uint8Array(32))).toString("hex");
  return keyFromSeed(seed);
}

export function makeRelay(over: Partial<Limits> = {}, start = 1_800_000_000) {
  const clock = { t: start };
  const now = () => clock.t;
  const dns = new FakeDns();
  const store = new MemoryStore(now);
  const limiter = new MemoryLimiter(now);
  let ctr = 0;
  const random = (n: number) => {
    // deterministic but distinct bytes per call so ids differ between registrations
    ctr++;
    return Uint8Array.from({ length: n }, (_, i) => (ctr * 37 + i * 11 + ((ctr * i) % 7)) & 255);
  };
  const handler = createHandler({ zone: ZONE, dns, store, limiter, limits: { ...DEFAULT_LIMITS, ...over }, now, random });
  return { clock, dns, store, limiter, handler };
}

export interface Opts {
  id?: string;
  ts?: number;
  nonce?: string;
  ip?: string;
  rawBody?: string;
  contentType?: string | null;
  tamper?: (h: Record<string, string>) => void;
}

let nonceCtr = 0;
export function freshNonce(): string {
  return b64uEncode(crypto.getRandomValues(new Uint8Array(16))) + "";
}

/** Builds and signs a request the way a box does (PROTOCOL.md). */
export async function signed(
  relay: ReturnType<typeof makeRelay>,
  key: TestKey,
  method: string,
  path: string,
  json: unknown,
  o: Opts = {},
): Promise<Request> {
  const text = o.rawBody ?? (json === undefined ? "" : JSON.stringify(json));
  const body = new TextEncoder().encode(text);
  const ts = String(o.ts ?? relay.clock.t);
  const nonce = o.nonce ?? freshNonce();
  const id = o.id ?? "-";
  const sig = await signCanonical(key.priv, await canonicalString({ method, path, timestamp: ts, nonce, id, body }));
  const headers: Record<string, string> = {
    "x-skyctl-id": id,
    "x-skyctl-timestamp": ts,
    "x-skyctl-nonce": nonce,
    "x-skyctl-signature": sig,
  };
  if (o.contentType !== null && method !== "DELETE") headers["content-type"] = o.contentType ?? "application/json";
  if (o.ip) headers["cf-connecting-ip"] = o.ip;
  o.tamper?.(headers);
  nonceCtr++;
  return new Request(`https://relay.test${path}`, { method, headers, body: method === "GET" || text === "" ? undefined : text });
}

export async function register(relay: ReturnType<typeof makeRelay>, key: TestKey, ip = "198.51.100.1") {
  const res = await relay.handler(await signed(relay, key, "POST", "/v1/register", { box_pubkey: key.pub }, { ip }));
  return { res, json: (await res.json()) as any };
}

export const TOKEN = "A".repeat(43);
export const token = (c: string) => c.repeat(43);
