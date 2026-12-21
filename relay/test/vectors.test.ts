import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { buildVectors } from "../scripts/gen-vectors.ts";
import { checkPrivateAddress } from "../src/ip.ts";
import { parseOwnName } from "../src/names.ts";
import { canonicalString, verifySignature } from "../src/sign.ts";

const file = JSON.parse(readFileSync(new URL("../test-vectors.json", import.meta.url), "utf8"));

test("test-vectors.json is what the generator makes (run `npm run vectors` after a protocol change)", async () => {
  assert.deepEqual(file, await buildVectors());
});

test("the published vectors verify with the relay's own code", async () => {
  for (const s of file.signing) {
    const canonical = await canonicalString({ method: s.method, path: s.path, timestamp: s.timestamp, nonce: s.nonce, id: s.id, body: new TextEncoder().encode(s.body) });
    assert.equal(canonical, s.canonical, s.name);
    assert.ok(await verifySignature(file.test_key.public_key, s.signature, canonical), s.name);
  }
  for (const v of file.verify) assert.equal(await verifySignature(v.public_key, v.signature, v.canonical), v.valid, v.name);
  for (const v of file.private_addresses) assert.equal(checkPrivateAddress(v.ip).ok, v.allowed, v.ip);
  for (const v of file.own_names) assert.equal(parseOwnName(v.name, file.zone) !== null, v.own, v.name);
});
