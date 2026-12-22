export type IpVerdict =
  | { ok: true; ip: string }
  | { ok: false; reason: "malformed" | "ipv6_unsupported" | "public" | "loopback" | "link_local" | "multicast" | "reserved" | "unspecified" };

const OCTET = "(0|[1-9][0-9]{0,2})";
const V4 = new RegExp(`^${OCTET}\\.${OCTET}\\.${OCTET}\\.${OCTET}$`);

/** Strict dotted quad: four decimal parts, no leading zeros, no hex, octal, short forms, spaces or signs. */
export function parseIPv4(s: string): [number, number, number, number] | null {
  if (typeof s !== "string" || s.length > 15) return null;
  const m = V4.exec(s);
  if (!m) return null;
  const o = [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4])] as [number, number, number, number];
  return o.every((n) => n <= 255) ? o : null;
}

/** Only these ranges may ever be published: 10/8, 172.16/12, 192.168/16 (RFC 1918). 100.64/10 (carrier NAT, Tailscale) is refused on purpose: an
 * attacker on the same carrier NAT could point a name at a neighbour's device (security review 2026-12-22, F2). IPv6 is refused for now. */
export function checkPrivateAddress(s: string): IpVerdict {
  if (typeof s === "string" && s.includes(":")) return { ok: false, reason: "ipv6_unsupported" };
  const o = parseIPv4(s);
  if (!o) return { ok: false, reason: "malformed" };
  const [a, b] = o;
  if (a === 0) return { ok: false, reason: "unspecified" };
  if (a === 127) return { ok: false, reason: "loopback" };
  if (a === 169 && b === 254) return { ok: false, reason: "link_local" };
  if (a >= 224 && a <= 239) return { ok: false, reason: "multicast" };
  if (a >= 240) return { ok: false, reason: "reserved" };
  const rfc1918 = a === 10 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168);
  if (rfc1918) return { ok: true, ip: o.join(".") };
  return { ok: false, reason: "public" };
}
