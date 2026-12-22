const B64 = /^[A-Za-z0-9_-]*$/;

export function b64uEncode(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

/** Strict base64url without padding; null when it is anything else. */
export function b64uDecode(s: string): Uint8Array<ArrayBuffer> | null {
  if (!B64.test(s) || s.length % 4 === 1) return null;
  try {
    const bin = atob(s.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((s.length + 3) % 4));
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    // reject non-canonical encodings (stray low bits): it must encode back to the same text
    return b64uEncode(out) === s ? out : null;
  } catch {
    return null;
  }
}

export function toHex(bytes: Uint8Array): string {
  let s = "";
  for (const b of bytes) s += b.toString(16).padStart(2, "0");
  return s;
}

export async function sha256Hex(data: Uint8Array | string): Promise<string> {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  return toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource)));
}

/** Comparison whose time does not depend on where the texts differ. */
export function constantTimeEqual(a: string, b: string): boolean {
  const x = new TextEncoder().encode(a);
  const y = new TextEncoder().encode(b);
  let diff = x.length ^ y.length;
  const n = Math.max(x.length, y.length);
  for (let i = 0; i < n; i++) diff |= (x[i] ?? 0) ^ (y[i] ?? 0);
  return diff === 0;
}

const ALPHABET = "abcdefghijklmnopqrstuvwxyz234567";

/** `len` base32 characters (lower case, a-z2-7) drawn uniformly from random bytes. */
export function randomBase32(len: number, random: (n: number) => Uint8Array): string {
  let out = "";
  while (out.length < len) {
    for (const b of random(len)) {
      if (out.length < len) out += ALPHABET[b & 31];
    }
  }
  return out;
}

export function systemRandom(n: number): Uint8Array {
  return crypto.getRandomValues(new Uint8Array(n));
}

/** The key a source address is counted under: the address itself for IPv4, the /64 for IPv6 (one host or one home owns a whole /64, so a
 * per-address count would give it as many sources as it likes). */
export function sourceKey(ip: string): string {
  if (!ip.includes(":")) return ip;
  if (ip.includes(".")) return ip; // an IPv4-mapped form: counted as written
  const [head, tail] = ip.toLowerCase().split("::", 2) as [string, string | undefined];
  const h = head === "" ? [] : head.split(":");
  const t = tail === undefined || tail === "" ? [] : tail.split(":");
  const groups = tail === undefined ? h : [...h, ...Array<string>(Math.max(0, 8 - h.length - t.length)).fill("0"), ...t];
  if (groups.length !== 8 || !groups.every((g) => /^[0-9a-f]{1,4}$/.test(g))) return ip;
  return groups.slice(0, 4).map((g) => g.padStart(4, "0")).join(":") + "::/64";
}
