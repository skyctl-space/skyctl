import assert from "node:assert/strict";
import { test } from "node:test";
import { BoxDns } from "../src/box-dns.ts";
import { FakeDns } from "../src/dns-fake.ts";
import { parseOwnName } from "../src/names.ts";
import { randomBase32 } from "../src/util.ts";
import { ZONE } from "./helpers.ts";

const id = "abcdefghijkl".replace(/[hijklg]/g, "2");
const other = "zzzzzzzzzzzz";

test("the two own names parse, nothing else does", () => {
  assert.deepEqual(parseOwnName(`${id}.${ZONE}`, ZONE), { id, challenge: false });
  assert.deepEqual(parseOwnName(`_acme-challenge.${id}.${ZONE}`, ZONE), { id, challenge: true });
  const bad = [
    ZONE, `.${ZONE}`, `_psl.${ZONE}`, `_acme-challenge.${ZONE}`, `*.${ZONE}`, `*.${id}.${ZONE}`, `${id}.${ZONE}.`, `${id.toUpperCase()}.${ZONE}`,
    `../${id}.${ZONE}`, `${id}/../x.${ZONE}`, `${id}.${id}.${ZONE}`, `x.${id}.${ZONE}`, `_acme-challenge._acme-challenge.${id}.${ZONE}`,
    `${id}x.${ZONE}`, `${id.slice(1)}.${ZONE}`, `${id}\u200b.${ZONE}`, `${id}.${ZONE}\0`, `${id}%2e.${ZONE}`, `${id}.evil.example`, `${id}.${ZONE}.evil.example`,
    `${id} .${ZONE}`, `_ACME-CHALLENGE.${id}.${ZONE}`, "", "@", `${"ａ".repeat(12)}.${ZONE}`, `${id.replace("a", "0")}.${ZONE}`, `xn--${id}.${ZONE}`,
  ];
  for (const n of bad) assert.equal(parseOwnName(n, ZONE), null, JSON.stringify(n));
});

test("BoxDns refuses a bad id before any call reaches the provider", async () => {
  const dns = new FakeDns();
  const b = new BoxDns(dns, ZONE);
  for (const bad of ["", "@", "*", "../x", "_psl", id.toUpperCase(), `${id}.`, `${id}.x`, "_acme-challenge", "ab\u0000cd"]) {
    await assert.rejects(b.setAddress(bad, "10.0.0.1", 60));
    await assert.rejects(b.addChallenge(bad, "A".repeat(43), 60));
    await assert.rejects(b.removeBox(bad));
  }
  assert.equal(dns.calls.length, 0);
});

test("BoxDns writes only under the id it was given", async () => {
  const dns = new FakeDns();
  const b = new BoxDns(dns, ZONE);
  await b.setAddress(id, "10.0.0.1", 60);
  await b.addChallenge(id, "A".repeat(43), 60);
  assert.deepEqual(dns.records.map((r) => r.name).sort(), [`${id}.${ZONE}`, `_acme-challenge.${id}.${ZONE}`].sort());
  await b.setAddress(other, "10.0.0.2", 60);
  await b.removeBox(id);
  assert.deepEqual(dns.records.map((r) => r.name), [`${other}.${ZONE}`]);
});

test("random ids use only a-z2-7 and have the right length", () => {
  for (let i = 0; i < 200; i++) {
    const s = randomBase32(12, (n) => crypto.getRandomValues(new Uint8Array(n)));
    assert.match(s, /^[a-z2-7]{12}$/);
  }
});
