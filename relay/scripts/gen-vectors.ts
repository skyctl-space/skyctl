// Writes relay/test-vectors.json. Ed25519 is deterministic, so the file is reproducible; test/vectors.test.ts fails when it is stale.
// The key below is a TEST key published on purpose; it protects nothing.
import { writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { checkPrivateAddress } from "../src/ip.ts";
import { parseOwnName } from "../src/names.ts";
import { canonicalString, signCanonical } from "../src/sign.ts";
import { sha256Hex } from "../src/util.ts";
import { keyFromSeed } from "../test/helpers.ts";

export const VECTOR_ZONE = "box.example.test";
export const TEST_SEED_HEX = Array.from({ length: 32 }, (_, i) => i.toString(16).padStart(2, "0")).join("");
const ID = "kq7xw2bnd4fe";
const NONCE = "AAECAwQFBgcICQoLDA0ODw";
const TS = "1800000000";

export async function buildVectors() {
  const key = await keyFromSeed(TEST_SEED_HEX);
  const reqs = [
    { name: "register (id is a dash, the body carries the key)", method: "POST", path: "/v1/register", id: "-", body: JSON.stringify({ box_pubkey: key.pub }) },
    { name: "publish an address", method: "PUT", path: "/v1/address", id: ID, body: '{"ip":"192.168.1.20"}' },
    { name: "set a challenge", method: "PUT", path: "/v1/challenge", id: ID, body: JSON.stringify({ token: "A".repeat(43) }) },
    { name: "delete the challenge (empty body)", method: "DELETE", path: "/v1/challenge", id: ID, body: "" },
    { name: "delete the box (empty body)", method: "DELETE", path: "/v1/box", id: ID, body: "" },
  ];
  const signing = [];
  for (const r of reqs) {
    const body = new TextEncoder().encode(r.body);
    const parts = { method: r.method, path: r.path, timestamp: TS, nonce: NONCE, id: r.id, body };
    const canonical = await canonicalString(parts);
    signing.push({ ...r, timestamp: TS, nonce: NONCE, body_sha256: await sha256Hex(body), canonical, signature: await signCanonical(key.priv, canonical) });
  }
  const good = signing[1]!;
  const ips = [
    "10.0.0.1", "10.255.255.255", "172.16.0.1", "172.31.255.255", "192.168.1.20", "100.64.0.1", "100.127.255.255",
    "8.8.8.8", "127.0.0.1", "169.254.1.1", "224.0.0.1", "255.255.255.255", "0.0.0.0", "172.32.0.1", "100.128.0.1", "192.169.0.1",
    "010.0.0.1", "10.0.0.1 ", "10.0.0", "0xa.0.0.1", "::1", "fd00::1", "::ffff:10.0.0.1",
  ].map((ip) => ({ ip, allowed: checkPrivateAddress(ip).ok }));
  const names = [
    `${ID}.${VECTOR_ZONE}`, `_acme-challenge.${ID}.${VECTOR_ZONE}`, VECTOR_ZONE, `*.${ID}.${VECTOR_ZONE}`, `_psl.${VECTOR_ZONE}`, `${ID.toUpperCase()}.${VECTOR_ZONE}`,
    `${ID}.${VECTOR_ZONE}.`, `x.${ID}.${VECTOR_ZONE}`, `${ID}.other.example.test`,
  ].map((name) => ({ name, own: parseOwnName(name, VECTOR_ZONE) !== null }));
  const tokens = ["A".repeat(43), "a-_9".repeat(10) + "abc", "A".repeat(42), "A".repeat(44), "A".repeat(42) + "=", "A".repeat(42) + "+"].map((token) => ({ token, valid: /^[A-Za-z0-9_-]{43}$/.test(token) }));
  return {
    description: "Test vectors for PROTOCOL.md. Both the relay and the box implementation must reproduce them. The key is a published TEST key.",
    zone: VECTOR_ZONE,
    test_key: { seed_hex: TEST_SEED_HEX, public_key: key.pub },
    signing,
    verify: [
      { name: "valid", public_key: key.pub, canonical: good.canonical, signature: good.signature, valid: true },
      { name: "body changed", public_key: key.pub, canonical: good.canonical.replace("192.168.1.20", "192.168.1.21").replace(good.body_sha256, await sha256Hex('{"ip":"192.168.1.21"}')), signature: good.signature, valid: false },
      { name: "path changed", public_key: key.pub, canonical: good.canonical.replace("/v1/address", "/v1/challenge"), signature: good.signature, valid: false },
      { name: "signature of another message", public_key: key.pub, canonical: good.canonical, signature: signing[2]!.signature, valid: false },
    ],
    private_addresses: ips,
    own_names: names,
    challenge_tokens: tokens,
  };
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  writeFileSync(new URL("../test-vectors.json", import.meta.url), JSON.stringify(await buildVectors(), null, 2) + "\n");
}
