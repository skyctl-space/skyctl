import assert from "node:assert/strict";
import { test } from "node:test";
import { CloudflareDns } from "../src/dns-cloudflare.ts";

const ZONE_ID = "0123456789abcdef0123456789abcdef";

function fake(records: any[]) {
  const calls: { method: string; url: string; body?: any; auth?: string }[] = [];
  const f = async (url: string, init: RequestInit) => {
    const method = init.method ?? "GET";
    calls.push({ method, url, body: init.body ? JSON.parse(init.body as string) : undefined, auth: (init.headers as any).authorization });
    if (method === "GET") {
      const u = new URL(url);
      const name = u.searchParams.get("name");
      const type = u.searchParams.get("type");
      const result = records.filter((r) => r.name === name && (!type || r.type === type));
      return new Response(JSON.stringify({ success: true, result }), { status: 200 });
    }
    return new Response(JSON.stringify({ success: true, result: {} }), { status: 200 });
  };
  return { f, calls };
}

test("putA creates, updates and removes duplicates; the token goes only in the header", async () => {
  const { f, calls } = fake([]);
  const cf = new CloudflareDns(ZONE_ID, "tok", f);
  await cf.putA("a.z", "10.0.0.1", 120);
  assert.equal(calls[1]!.method, "POST");
  assert.deepEqual(calls[1]!.body, { type: "A", name: "a.z", content: "10.0.0.1", ttl: 120, proxied: false });
  assert.ok(calls.every((c) => c.auth === "Bearer tok" && c.url.startsWith(`https://api.cloudflare.com/client/v4/zones/${ZONE_ID}/dns_records`) && !c.url.includes("tok")));

  const two = fake([{ id: "r1", name: "a.z", type: "A", content: "10.0.0.9", ttl: 1 }, { id: "r2", name: "a.z", type: "A", content: "10.0.0.8", ttl: 1 }]);
  await new CloudflareDns(ZONE_ID, "t", two.f).putA("a.z", "10.0.0.1", 120);
  assert.deepEqual(two.calls.slice(1).map((c) => `${c.method} ${c.url.split("/").pop()}`), ["PUT r1", "DELETE r2"]);
});

test("TXT add is idempotent (quoted values compared unquoted) and removal deletes only that value", async () => {
  const v = "B".repeat(43);
  const s = fake([{ id: "t1", name: "_acme-challenge.a.z", type: "TXT", content: `"${v}"`, ttl: 60 }, { id: "t2", name: "_acme-challenge.a.z", type: "TXT", content: "other", ttl: 60 }]);
  const cf = new CloudflareDns(ZONE_ID, "t", s.f);
  await cf.addTxt("_acme-challenge.a.z", v, 60);
  assert.equal(s.calls.filter((c) => c.method !== "GET").length, 0);
  await cf.removeTxt("_acme-challenge.a.z", v);
  assert.deepEqual(s.calls.filter((c) => c.method === "DELETE").map((c) => c.url.split("/").pop()), ["t1"]);
  assert.deepEqual((await cf.list("_acme-challenge.a.z")).map((r) => r.content), [v, "other"]);
});

test("removeAll never touches a record of another name, a provider error throws, a bad zone id is refused", async () => {
  const s = fake([{ id: "x", name: "b.z", type: "A", content: "10.0.0.1", ttl: 1 }, { id: "y", name: "a.z", type: "A", content: "10.0.0.1", ttl: 1 }]);
  await new CloudflareDns(ZONE_ID, "t", s.f).removeAll("a.z");
  assert.deepEqual(s.calls.filter((c) => c.method === "DELETE").map((c) => c.url.split("/").pop()), ["y"]);
  const bad = async () => new Response(JSON.stringify({ success: false }), { status: 403 });
  await assert.rejects(new CloudflareDns(ZONE_ID, "t", bad).putA("a.z", "10.0.0.1", 60));
  assert.throws(() => new CloudflareDns("../x", "t"));
});
