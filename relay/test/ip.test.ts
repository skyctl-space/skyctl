import assert from "node:assert/strict";
import { test } from "node:test";
import { checkPrivateAddress } from "../src/ip.ts";

const allowed = ["10.0.0.1", "10.255.255.254", "172.16.0.1", "172.31.255.255", "192.168.0.1", "192.168.255.255", "10.0.0.0"];
const refused: [string, string][] = [
  ["127.0.0.1", "loopback"], ["127.255.255.255", "loopback"], ["0.0.0.0", "unspecified"], ["169.254.1.1", "link_local"], ["169.254.169.254", "link_local"],
  ["8.8.8.8", "public"], ["1.1.1.1", "public"], ["172.15.255.255", "public"], ["172.32.0.0", "public"], ["192.169.0.1", "public"], ["192.167.1.1", "public"],
  ["100.63.255.255", "public"], ["100.64.0.1", "public"], ["100.127.255.255", "public"], ["100.128.0.0", "public"], ["11.0.0.1", "public"], ["9.255.255.255", "public"], ["198.51.100.7", "public"],
  ["224.0.0.1", "multicast"], ["239.255.255.250", "multicast"], ["240.0.0.1", "reserved"], ["255.255.255.255", "reserved"],
];

test("every allowed private address passes and is returned normalised", () => {
  for (const ip of allowed) assert.deepEqual(checkPrivateAddress(ip), { ok: true, ip }, ip);
});

test("every other class is refused with its reason", () => {
  for (const [ip, reason] of refused) assert.deepEqual(checkPrivateAddress(ip), { ok: false, reason }, ip);
});

test("tricks in the notation are malformed, never read as another address", () => {
  const nasty = [
    "", " ", "10.0.0", "10.0.0.1.1", "10.0.0.256", "10.0.0.-1", "10.0.0.+1", "010.0.0.1", "10.00.0.1", "10.0.0.01", "0x0a.0.0.1", "0xa000001", "167772161",
    "10.1", "10.0.0.1 ", " 10.0.0.1", "10.0.0.1\n", "10.0.0.1\0", "10.0.0.1/8", "10.0.0.1#", "10.0.0.1%20", "10,0,0,1", "10..0.1", ".10.0.0.1", "10.0.0.1.",
    "１０.0.0.1", "10。0.0.1", "10.0.0.1\u00a0", "1e1.0.0.1", "10.0.0.1e0", "localhost", "a.b.c.d", "10.0.0.1\r\n", "\t10.0.0.1",
  ];
  for (const s of nasty) {
    const v = checkPrivateAddress(s);
    assert.equal(v.ok, false, JSON.stringify(s));
    assert.equal((v as any).reason, "malformed", JSON.stringify(s));
  }
});

test("IPv6 in any spelling is refused (loopback, ULA, link-local, IPv4-mapped, with zone or brackets)", () => {
  const v6 = [
    "::1", "::", "fd00::1", "fc00::1", "fe80::1", "fe80::1%eth0", "[::1]", "::ffff:10.0.0.1", "::ffff:a00:1", "::ffff:8.8.8.8", "0:0:0:0:0:ffff:10.0.0.1",
    "64:ff9b::10.0.0.1", "2001:db8::1", "::10.0.0.1", "ff02::1", "FD00::1", "::ffff:127.0.0.1", "1::", "a:b:c:d:e:f:1:2",
  ];
  for (const s of v6) assert.deepEqual(checkPrivateAddress(s), { ok: false, reason: "ipv6_unsupported" }, s);
});

test("non-strings are refused", () => {
  for (const x of [null, undefined, 10, {}, ["10.0.0.1"]]) assert.equal(checkPrivateAddress(x as any).ok, false);
});

test("a port is not an address", () => {
  assert.equal(checkPrivateAddress("10.0.0.1:80").ok, false);
});
