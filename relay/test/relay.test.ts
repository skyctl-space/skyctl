import assert from "node:assert/strict";
import { test } from "node:test";
import { sweepChallenges, sweepStale } from "../src/handler.ts";
import { KvStore, MemoryLimiter, MemoryStore, type KvLike } from "../src/store.ts";
import { sourceKey } from "../src/util.ts";
import { TOKEN, ZONE, makeRelay, randomKey, register, signed, token } from "./helpers.ts";

async function boxWithId(over = {}) {
  const relay = makeRelay(over);
  const key = await randomKey();
  const { res, json } = await register(relay, key);
  assert.equal(res.status, 201);
  return { relay, key, id: json.id as string };
}
const call = async (r: ReturnType<typeof makeRelay>, k: Awaited<ReturnType<typeof randomKey>>, id: string, m: string, p: string, body?: unknown, o = {}) =>
  r.handler(await signed(r, k, m, p, body, { id, ...o }));

test("registration returns a random id and the full name; the same key gets the same id back", async () => {
  const relay = makeRelay();
  const key = await randomKey();
  const a = await register(relay, key);
  assert.equal(a.res.status, 201);
  assert.match(a.json.id, /^[a-z2-7]{12}$/);
  assert.equal(a.json.name, `${a.json.id}.${ZONE}`);
  const again = await register(relay, key);
  assert.equal(again.res.status, 200);
  assert.equal(again.json.id, a.json.id);
  const other = await register(relay, await randomKey());
  assert.notEqual(other.json.id, a.json.id);
});

test("registration must be signed by the key it registers, and the key must be a real 32-byte key", async () => {
  const relay = makeRelay({ registerPerIpPerHour: 100 });
  const k1 = await randomKey();
  const k2 = await randomKey();
  const wrong = await relay.handler(await signed(relay, k1, "POST", "/v1/register", { box_pubkey: k2.pub }));
  assert.equal(wrong.status, 401);
  for (const bad of ["", "AAAA", "A".repeat(43), "!".repeat(43), k1.pub + "A"]) {
    const r = await relay.handler(await signed(relay, k1, "POST", "/v1/register", { box_pubkey: bad }));
    assert.ok(r.status === 400 || r.status === 401, `${bad} -> ${r.status}`);
  }
  assert.equal(relay.store.boxes.size, 0);
});

test("the id is never derived from the request", async () => {
  const relay = makeRelay();
  const ids = new Set<string>();
  for (let i = 0; i < 5; i++) ids.add((await register(relay, await randomKey(), `198.51.100.${i}`)).json.id);
  assert.equal(ids.size, 5);
});

test("registration is rate limited per source address and for the whole relay", async () => {
  const relay = makeRelay({ registerPerIpPerHour: 3, registerGlobalPerHour: 5 });
  const codes: number[] = [];
  for (let i = 0; i < 4; i++) codes.push((await register(relay, await randomKey(), "198.51.100.1")).res.status);
  assert.deepEqual(codes, [201, 201, 201, 429]);
  assert.equal((await register(relay, await randomKey(), "198.51.100.2")).res.status, 201);
  assert.equal((await register(relay, await randomKey(), "198.51.100.3")).res.status, 201);
  assert.equal((await register(relay, await randomKey(), "198.51.100.4")).res.status, 429, "global limit");
  relay.clock.t += 3601;
  assert.equal((await register(relay, await randomKey(), "198.51.100.4")).res.status, 201, "window ends");
});

test("address: private ranges are published, everything else is refused and nothing reaches DNS", async () => {
  const { relay, key, id } = await boxWithId();
  const ok = await call(relay, key, id, "PUT", "/v1/address", { ip: "192.168.1.20" });
  assert.equal(ok.status, 200);
  assert.deepEqual(relay.dns.records, [{ name: `${id}.${ZONE}`, type: "A", content: "192.168.1.20", ttl: 120 }]);
  await call(relay, key, id, "PUT", "/v1/address", { ip: "10.9.8.7" });
  assert.deepEqual(relay.dns.records.map((r) => r.content), ["10.9.8.7"], "an update replaces, one A record");
  for (const ip of ["8.8.8.8", "127.0.0.1", "169.254.1.1", "224.0.0.1", "::ffff:10.0.0.1", "fd00::1", "010.0.0.1", "10.0.0.1 ", "", "abc"]) {
    const r = await call(relay, key, id, "PUT", "/v1/address", { ip });
    assert.equal(r.status, 422, ip);
    assert.equal(((await r.json()) as any).error, "ip_not_allowed");
  }
  assert.deepEqual(relay.dns.records.map((r) => r.content), ["10.9.8.7"]);
  assert.equal((await call(relay, key, id, "PUT", "/v1/address", { ip: 10 })).status, 400);
  assert.equal((await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1", name: "x" })).status, 400, "no extra keys");
  assert.equal((await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1", ttl: 1 })).status, 400);
});

test("a body cannot name a record: only the signed id's own names are written", async () => {
  const a = await boxWithId();
  const key2 = await randomKey();
  const b = await register(a.relay, key2, "198.51.100.9");
  await call(a.relay, a.key, a.id, "PUT", "/v1/address", { ip: "10.0.0.1", id: b.json.id });
  assert.deepEqual([...new Set(a.relay.dns.records.map((r) => r.name))], []); // refused: extra key
  await call(a.relay, a.key, a.id, "PUT", "/v1/address", { ip: "10.0.0.1" });
  assert.deepEqual(a.relay.dns.records.map((r) => r.name), [`${a.id}.${ZONE}`]);
});

test("a box cannot act as another box: wrong key for an id, unknown id, registration id header", async () => {
  const a = await boxWithId();
  const intruder = await randomKey();
  assert.equal((await call(a.relay, intruder, a.id, "PUT", "/v1/address", { ip: "10.0.0.1" })).status, 401);
  assert.equal((await call(a.relay, a.key, "zzzzzzzzzzzz", "PUT", "/v1/address", { ip: "10.0.0.1" })).status, 401);
  assert.equal((await call(a.relay, a.key, "-", "PUT", "/v1/address", { ip: "10.0.0.1" })).status, 401);
  for (const bad of ["../x", "ABCDEFGHIJKL", `${a.id}.`, "*", "", "_psl"]) {
    assert.equal((await call(a.relay, a.key, bad, "PUT", "/v1/address", { ip: "10.0.0.1" })).status, 401, bad);
  }
  assert.equal(a.relay.dns.records.length, 0);
});

test("signature: tampering with body, path, method, id, timestamp or nonce breaks it", async () => {
  const { relay, key, id } = await boxWithId();
  const good = await signed(relay, key, "PUT", "/v1/address", { ip: "10.0.0.1" }, { id });
  const h = (r: Request) => Object.fromEntries(r.headers);
  const body = '{"ip":"10.0.0.1"}';
  const variants: Request[] = [
    new Request("https://relay.test/v1/address", { method: "PUT", headers: h(good), body: '{"ip":"10.0.0.2"}' }),
    new Request("https://relay.test/v1/challenge", { method: "PUT", headers: h(good), body: JSON.stringify({ token: TOKEN }) }),
    new Request("https://relay.test/v1/address", { method: "PUT", headers: { ...h(good), "x-skyctl-timestamp": String(relay.clock.t + 1) }, body }),
    new Request("https://relay.test/v1/address", { method: "PUT", headers: { ...h(good), "x-skyctl-nonce": "B".repeat(22) }, body }),
    new Request("https://relay.test/v1/address", { method: "PUT", headers: { ...h(good), "x-skyctl-signature": "A".repeat(86) }, body }),
    new Request("https://relay.test/v1/address?x=1", { method: "PUT", headers: h(good), body }),
  ];
  for (const v of variants) assert.ok([400, 401].includes((await relay.handler(v)).status));
  assert.equal(relay.dns.records.length, 0);
  assert.equal((await relay.handler(good)).status, 200);
});

test("replay: the same signed request is accepted once; the nonce is only stored for a valid signature", async () => {
  const { relay, key, id } = await boxWithId();
  const mk = () => signed(relay, key, "PUT", "/v1/address", { ip: "10.0.0.1" }, { id, nonce: "A".repeat(22) });
  assert.equal((await relay.handler(await mk())).status, 200);
  const r = await relay.handler(await mk());
  assert.equal(r.status, 401);
  assert.equal(((await r.json()) as any).error, "replay");
  // an invalid signature with a fresh nonce leaves no trace
  const before = relay.store.nonces.size;
  await relay.handler(await signed(relay, await randomKey(), "PUT", "/v1/address", { ip: "10.0.0.1" }, { id }));
  assert.equal(relay.store.nonces.size, before);
});

test("replay is still refused 5 minutes later is impossible: the timestamp is out of window", async () => {
  const { relay, key, id } = await boxWithId();
  const req = await signed(relay, key, "PUT", "/v1/address", { ip: "10.0.0.1" }, { id });
  assert.equal((await relay.handler(req.clone())).status, 200);
  relay.clock.t += 301;
  const r = await relay.handler(req.clone());
  assert.equal(r.status, 401);
  assert.equal(((await r.json()) as any).error, "clock_skew");
});

test("clock skew: 5 minutes either way is accepted, more is refused", async () => {
  const { relay, key, id } = await boxWithId();
  for (const [d, want] of [[0, 200], [299, 200], [-299, 200], [300, 200], [-300, 200], [301, 401], [-301, 401], [86400, 401]] as const) {
    const r = await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" }, { ts: relay.clock.t + d });
    assert.equal(r.status, want, `skew ${d}`);
  }
  for (const ts of ["abc", "-5", "1e9", "", "1800000000.5"]) {
    assert.equal((await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" }, { tamper: (h: Record<string, string>) => (h["x-skyctl-timestamp"] = ts) })).status, 401, ts);
  }
});

test("headers and bodies: size limit, content type, JSON shape, no query, no CORS", async () => {
  const { relay, key, id } = await boxWithId();
  const big = JSON.stringify({ ip: "10.0.0.1", pad: "x".repeat(2000) });
  assert.equal((await call(relay, key, id, "PUT", "/v1/address", undefined, { rawBody: big })).status, 413);
  assert.equal((await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" }, { contentType: "text/plain" })).status, 415);
  assert.equal((await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" }, { contentType: null })).status, 415);
  for (const raw of ["", "{", "[]", "null", '"x"', '{"ip":"10.0.0.1"}{"ip":"8.8.8.8"}', "\u0000"]) {
    assert.equal((await call(relay, key, id, "PUT", "/v1/address", undefined, { rawBody: raw })).status, 400, JSON.stringify(raw));
  }
  const res = await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" });
  const pre = await relay.handler(new Request("https://relay.test/v1/address", { method: "OPTIONS", headers: { origin: "https://evil.example", "access-control-request-method": "PUT" } }));
  for (const r of [res, pre]) {
    for (const [k] of r.headers) assert.ok(!k.startsWith("access-control-"), k);
    assert.equal(r.headers.get("x-content-type-options"), "nosniff");
    assert.equal(r.headers.get("cache-control"), "no-store");
  }
  assert.equal(pre.status, 405);
  assert.equal((await relay.handler(new Request("https://relay.test/v1/address", { method: "GET" }))).status, 405);
  assert.equal((await relay.handler(new Request("https://relay.test/v1/nothing"))).status, 404);
});

test("challenge: only a 43-character base64url value, at most 2 outstanding, expiry and sweep clean up", async () => {
  const { relay, key, id } = await boxWithId();
  const host = `_acme-challenge.${id}.${ZONE}`;
  for (const bad of ["", "short", "A".repeat(42), "A".repeat(44), "A".repeat(42) + "=", "A".repeat(42) + "+", "A".repeat(42) + " ", "é".repeat(43), '"' + "A".repeat(42)]) {
    assert.equal((await call(relay, key, id, "PUT", "/v1/challenge", { token: bad })).status, 422, JSON.stringify(bad));
  }
  assert.equal(relay.dns.records.length, 0);
  assert.equal((await call(relay, key, id, "PUT", "/v1/challenge", { token: token("a") })).status, 200);
  assert.equal((await call(relay, key, id, "PUT", "/v1/challenge", { token: token("a") })).status, 200, "same value twice is one record");
  assert.equal((await call(relay, key, id, "PUT", "/v1/challenge", { token: token("b") })).status, 200);
  assert.deepEqual(relay.dns.records.map((r) => [r.name, r.content]), [[host, token("a")], [host, token("b")]]);
  await call(relay, key, id, "PUT", "/v1/challenge", { token: token("c") });
  assert.deepEqual(relay.dns.records.map((r) => r.content), [token("b"), token("c")], "the oldest goes");
  // expiry on the next call
  relay.clock.t += 601;
  await call(relay, key, id, "PUT", "/v1/challenge", { token: token("d") });
  assert.deepEqual(relay.dns.records.map((r) => r.content), [token("d")]);
  // the scheduled sweep without any call from the box
  relay.clock.t += 601;
  assert.equal(await sweepChallenges({ dns: relay.dns, store: relay.store, zone: ZONE, now: () => relay.clock.t }), 1);
  assert.equal(relay.dns.records.length, 0);
  assert.deepEqual(await relay.store.withChallenges(), []);
  // delete after use
  await call(relay, key, id, "PUT", "/v1/challenge", { token: token("e") });
  assert.equal((await call(relay, key, id, "DELETE", "/v1/challenge")).status, 200);
  assert.equal(relay.dns.records.length, 0);
});

test("DELETE /v1/box removes every record and the box; its key cannot be used again", async () => {
  const { relay, key, id } = await boxWithId();
  const other = await register(relay, await randomKey(), "198.51.100.8");
  await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" });
  await call(relay, key, id, "PUT", "/v1/challenge", { token: TOKEN });
  assert.equal((await call(relay, key, id, "DELETE", "/v1/box")).status, 200);
  assert.equal(relay.dns.records.length, 0);
  assert.equal(await relay.store.getBox(id), null);
  assert.equal((await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" })).status, 401);
  assert.ok(await relay.store.getBox(other.json.id), "another box is untouched");
});

test("per-box call limit", async () => {
  const { relay, key, id } = await boxWithId({ perBoxPerHour: 3 });
  const codes: number[] = [];
  for (let i = 0; i < 5; i++) codes.push((await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" })).status);
  assert.deepEqual(codes, [200, 200, 200, 429, 429]);
});

test("health says nothing about the fleet and needs no secret", async () => {
  const { relay } = await boxWithId();
  const res = await relay.handler(new Request("https://relay.test/v1/health"));
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { ok: true, v: 1 });
});

test("a provider failure gives a bare 502 and leaves the stored state as it was", async () => {
  const { relay, key, id } = await boxWithId();
  relay.dns.failNext = true;
  const r = await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" });
  assert.equal(r.status, 502);
  assert.deepEqual(await r.json(), { error: "upstream_error" });
  assert.equal((await relay.store.getBox(id))!.ip, undefined);
});

test("no logging: nothing is written to the console on success, refusal or failure, and the source has no console call", async () => {
  const seen: unknown[][] = [];
  const names = ["log", "info", "warn", "error", "debug", "trace"] as const;
  const saved = names.map((n) => console[n]);
  names.forEach((n) => (console[n] = (...a: unknown[]) => void seen.push(a)));
  try {
    const { relay, key, id } = await boxWithId();
    await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.5" }, { ip: "203.0.113.77" });
    await call(relay, key, id, "PUT", "/v1/address", { ip: "8.8.8.8" });
    relay.dns.failNext = true;
    await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.1" });
    await call(relay, await randomKey(), id, "PUT", "/v1/address", { ip: "10.0.0.1" });
  } finally {
    names.forEach((n, i) => (console[n] = saved[i]!));
  }
  assert.deepEqual(seen, []);
  const { readdirSync, readFileSync } = await import("node:fs");
  for (const f of readdirSync(new URL("../src/", import.meta.url))) {
    assert.ok(!/\bconsole\./.test(readFileSync(new URL(`../src/${f}`, import.meta.url), "utf8")), `${f} must not log`);
  }
});

test("source addresses are not stored: only a hashed, expiring rate-limit key exists", async () => {
  const relay = makeRelay();
  await register(relay, await randomKey(), "203.0.113.200");
  const dump = JSON.stringify([...relay.store.boxes.values()]) + JSON.stringify([...(relay.limiter as any).hits.keys()]);
  assert.ok(!dump.includes("203.0.113.200"));
  assert.ok(relay.limiter instanceof MemoryLimiter && relay.store instanceof MemoryStore);
});

test("an unsigned or badly signed registration costs no counter: it cannot use up the limits", async () => {
  const relay = makeRelay({ registerPerIpPerHour: 2, registerGlobalPerHour: 2 });
  const k = await randomKey();
  for (let i = 0; i < 20; i++) {
    const bad = await relay.handler(await signed(relay, k, "POST", "/v1/register", { box_pubkey: k.pub }, { ip: `203.0.113.${i}`, tamper: (h) => (h["x-skyctl-signature"] = "A".repeat(86)) }));
    assert.equal(bad.status, 401);
    const none = await relay.handler(new Request("https://relay.test/v1/register", { method: "POST", headers: { "cf-connecting-ip": `203.0.113.${i}` }, body: "{}" }));
    assert.ok(none.status === 401 || none.status === 415);
  }
  assert.equal((await register(relay, await randomKey(), "198.51.100.9")).res.status, 201, "the limits are untouched");
  assert.equal((await register(relay, await randomKey(), "198.51.100.10")).res.status, 201);
});

test("the global registration limit counts created boxes only: a key that is known registers again freely", async () => {
  const relay = makeRelay({ registerPerIpPerHour: 100, registerGlobalPerHour: 1 });
  const k = await randomKey();
  assert.equal((await register(relay, k)).res.status, 201);
  for (let i = 0; i < 5; i++) assert.equal((await register(relay, k)).res.status, 200);
  assert.equal((await register(relay, await randomKey())).res.status, 429, "a second new box is over the global limit");
});

test("IPv6 sources are counted per /64", async () => {
  const relay = makeRelay({ registerPerIpPerHour: 2, registerGlobalPerHour: 100 });
  assert.equal((await register(relay, await randomKey(), "2001:db8:1:2::1")).res.status, 201);
  assert.equal((await register(relay, await randomKey(), "2001:db8:1:2:aaaa:bbbb:cccc:dddd")).res.status, 201);
  assert.equal((await register(relay, await randomKey(), "2001:0db8:0001:0002::ffff")).res.status, 429, "same /64, same counter");
  assert.equal((await register(relay, await randomKey(), "2001:db8:1:3::1")).res.status, 201, "another /64");
});

test("sourceKey reads every IPv6 notation to the same /64", () => {
  assert.equal(sourceKey("2001:db8::1"), "2001:0db8:0000:0000::/64");
  assert.equal(sourceKey("2001:DB8:0:0:1:2:3:4"), sourceKey("2001:db8::9"));
  assert.equal(sourceKey("::1"), "0000:0000:0000:0000::/64");
  assert.equal(sourceKey("198.51.100.1"), "198.51.100.1");
  assert.equal(sourceKey("unknown"), "unknown");
});

test("DELETE /v1/challenge removes every TXT at the challenge name, also one the store does not list", async () => {
  const { relay, key, id } = await boxWithId();
  assert.equal((await call(relay, key, id, "PUT", "/v1/challenge", { token: TOKEN })).status, 200);
  relay.dns.records.push({ name: `_acme-challenge.${id}.${ZONE}`, type: "TXT", content: token("B"), ttl: 60 }); // orphan
  assert.equal((await call(relay, key, id, "DELETE", "/v1/challenge")).status, 200);
  assert.deepEqual(relay.dns.records, []);
});

test("the sweep clears orphaned values once the box's own values have expired", async () => {
  const { relay, key, id } = await boxWithId();
  await call(relay, key, id, "PUT", "/v1/challenge", { token: TOKEN });
  relay.dns.records.push({ name: `_acme-challenge.${id}.${ZONE}`, type: "TXT", content: token("B"), ttl: 60 });
  relay.clock.t += 700;
  await sweepChallenges({ dns: relay.dns, store: relay.store, zone: ZONE, now: () => relay.clock.t });
  assert.deepEqual(relay.dns.records, []);
});

test("an unchanged address is a no-op: no DNS call, no box write; it is published again after a day and when it changes", async () => {
  const { relay, key, id } = await boxWithId();
  const put = (ip: string) => call(relay, key, id, "PUT", "/v1/address", { ip });
  assert.equal((await put("192.168.1.20")).status, 200);
  const calls = relay.dns.calls.length;
  const writes = relay.store.writes;
  for (let i = 0; i < 5; i++) {
    relay.clock.t += 3600;
    const r = await put("192.168.1.20");
    assert.equal(r.status, 200);
    assert.deepEqual(await r.json(), { name: `${id}.${ZONE}`, ttl: 120 });
  }
  assert.equal(relay.dns.calls.length, calls, "no DNS call");
  assert.equal(relay.store.writes, writes, "no box write");
  assert.equal((await put("192.168.1.21")).status, 200);
  assert.equal(relay.dns.calls.length, calls + 1, "a changed address is published");
  relay.clock.t += 86400 + 1;
  await put("192.168.1.21");
  assert.equal(relay.dns.calls.length, calls + 2, "an unchanged one is repaired once a day");
  relay.dns.records = [];
  relay.clock.t += 86400 + 1;
  await put("192.168.1.21");
  assert.deepEqual(relay.dns.records.map((r) => r.content), ["192.168.1.21"], "a record lost elsewhere comes back");
});

test("a signed call keeps the last-seen time to the day, and a box not seen for 120 days is removed with its records", async () => {
  const { relay, key, id } = await boxWithId();
  const otherKey = await randomKey();
  const other = { id: (await register(relay, otherKey, "198.51.100.77")).json.id as string };
  const day = 86400;
  await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.5" });
  const t0 = relay.clock.t;
  assert.equal(relay.store.boxes.get(id)!.seen, t0, "set by the call");
  relay.clock.t += 3600;
  await call(relay, key, id, "PUT", "/v1/address", { ip: "10.0.0.5" });
  assert.equal(relay.store.boxes.get(id)!.seen, t0, "not written again within a day");
  // the first box goes silent; the second was seen yesterday
  const d = { dns: relay.dns, store: relay.store, zone: ZONE, now: () => relay.clock.t };
  relay.clock.t = t0 + 119 * day;
  assert.equal(await sweepStale(d, 120 * day), 0, "119 days: stays");
  relay.clock.t = t0 + 121 * day;
  relay.store.boxes.get(other.id)!.seen = relay.clock.t - day; // seen yesterday
  assert.equal(await sweepStale(d, 120 * day), 1);
  assert.equal(relay.store.boxes.has(id), false);
  assert.equal(relay.store.boxes.has(other.id), true);
  assert.ok(!relay.dns.records.some((r) => r.name.includes(id)), "its records are gone");
  assert.equal(await relay.store.idByKey(key.pub), null, "its key is free");
});

test("the clean-up removes a few boxes a run, and judges a box stored before last-seen existed by its creation", async () => {
  const relay = makeRelay();
  const keys = [];
  for (let i = 0; i < 6; i++) {
    const k = await randomKey();
    keys.push(k);
    await register(relay, k, `198.51.100.${i}`).then((r) => assert.equal(r.res.status, 201));
  }
  for (const b of relay.store.boxes.values()) delete b.seen;
  relay.clock.t += 121 * 86400;
  const d = { dns: relay.dns, store: relay.store, zone: ZONE, now: () => relay.clock.t };
  assert.equal(await sweepStale(d, 120 * 86400, 4), 4);
  assert.equal(await sweepStale(d, 120 * 86400, 4), 2);
  assert.equal(relay.store.boxes.size, 0);
});

function fakeKv() {
  const data = new Map<string, { value: string; metadata?: unknown }>();
  const log: string[] = [];
  const kv: KvLike = {
    async get(k) { return data.get(k)?.value ?? null; },
    async put(k, value, o) { log.push(`put ${k}`); data.set(k, { value, metadata: o?.metadata }); },
    async delete(k) { log.push(`delete ${k}`); data.delete(k); },
    async list({ prefix, cursor }) {
      const all = [...data.keys()].filter((k) => k.startsWith(prefix)).sort();
      const from = cursor ? Number(cursor) : 0;
      const page = all.slice(from, from + 2); // small pages: the cursor is exercised
      const next = from + 2;
      return { keys: page.map((name) => ({ name, metadata: data.get(name)?.metadata })), list_complete: next >= all.length, cursor: next >= all.length ? undefined : String(next) };
    },
  };
  return { kv, log, data };
}

test("KvStore: a box is written once (the key and the marker only when they change), listing follows the cursor and carries last-seen", async () => {
  const { kv, log } = fakeKv();
  const st = new KvStore(kv, () => 0);
  const box = { id: "a".repeat(12), pk: "P".repeat(43), created: 5, seen: 7, txts: [] as { value: string; exp: number }[] };
  await st.createBox(box);
  assert.deepEqual(log.splice(0), [`put box:${box.id}`, `put pk:${box.pk}`]);
  await st.saveBox(box, false);
  assert.deepEqual(log.splice(0), [`put box:${box.id}`], "an update is one write");
  box.txts.push({ value: "v", exp: 9 });
  await st.saveBox(box, false);
  assert.deepEqual(log.splice(0), [`put box:${box.id}`, `put ch:${box.id}`]);
  await st.saveBox(box, true);
  assert.deepEqual(log.splice(0), [`put box:${box.id}`], "the marker is already there");
  for (const c of "bcdef") await st.createBox({ ...box, id: c.repeat(12), pk: c.repeat(43), seen: undefined, txts: [] });
  const all = await st.listBoxes();
  assert.equal(all.length, 6);
  assert.equal(all.find((e) => e.id === box.id)!.seen, 7);
  assert.equal(all.find((e) => e.id === "b".repeat(12))!.seen, 5, "metadata falls back to the creation time");
  assert.deepEqual(await st.withChallenges(), [box.id]);
});
