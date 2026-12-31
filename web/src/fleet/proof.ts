// Before the page sends another computer a key, that computer proves it holds the key (ADR 0093, addendum of 2026-12-31).
//
// The page sends a fresh random challenge and the computer answers an HMAC-SHA-256 of it (with its own id and the page's address), keyed with the
// stored hash of the key: SHA-256 of the key, which the page can compute and the computer keeps. The key itself is never sent to find out. The
// page sends it only when its own HMAC is the same. A computer that took over the address does not hold the hash, so it cannot answer.
//
// SHA-256 and HMAC are written out here because `crypto.subtle` exists only on a page served over https or from localhost, and a page served by a
// computer on the local network is plain http. The same numbers are fixed by a known answer in `crates/access/src/lib.rs`
// (`the_fleet_proof_is_fixed_by_a_known_answer`), so a change on either side is a change of the protocol.
import type { Peer } from './client'

const K = Uint32Array.from([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
])

const rotr = (x: number, n: number) => (x >>> n) | (x << (32 - n))

/** SHA-256 of bytes. */
export function sha256(data: Uint8Array): Uint8Array {
  const h = Uint32Array.from([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19])
  const padded = new Uint8Array(((data.length + 9 + 63) >> 6) << 6)
  padded.set(data)
  padded[data.length] = 0x80
  const view = new DataView(padded.buffer)
  view.setUint32(padded.length - 8, Math.floor((data.length * 8) / 0x100000000))
  view.setUint32(padded.length - 4, (data.length * 8) >>> 0)
  const w = new Uint32Array(64)
  for (let at = 0; at < padded.length; at += 64) {
    for (let i = 0; i < 16; i++) w[i] = view.getUint32(at + i * 4)
    for (let i = 16; i < 64; i++) {
      const s0 = rotr(w[i - 15], 7) ^ rotr(w[i - 15], 18) ^ (w[i - 15] >>> 3)
      const s1 = rotr(w[i - 2], 17) ^ rotr(w[i - 2], 19) ^ (w[i - 2] >>> 10)
      w[i] = (w[i - 16] + s0 + w[i - 7] + s1) >>> 0
    }
    let [a, b, c, d, e, f, g, hh] = h
    for (let i = 0; i < 64; i++) {
      const t1 = (hh + (rotr(e, 6) ^ rotr(e, 11) ^ rotr(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) >>> 0
      const t2 = ((rotr(a, 2) ^ rotr(a, 13) ^ rotr(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) >>> 0
      hh = g; g = f; f = e; e = (d + t1) >>> 0; d = c; c = b; b = a; a = (t1 + t2) >>> 0
    }
    h[0] += a; h[1] += b; h[2] += c; h[3] += d; h[4] += e; h[5] += f; h[6] += g; h[7] += hh
  }
  const out = new Uint8Array(32)
  const ov = new DataView(out.buffer)
  h.forEach((x, i) => ov.setUint32(i * 4, x))
  return out
}

const utf8 = (s: string) => new TextEncoder().encode(s)
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('')

/** HMAC-SHA-256 (RFC 2104). */
export function hmacSha256(key: Uint8Array, message: Uint8Array): Uint8Array {
  const k = new Uint8Array(64)
  k.set(key.length > 64 ? sha256(key) : key)
  const inner = new Uint8Array(64 + message.length)
  const outer = new Uint8Array(96)
  for (let i = 0; i < 64; i++) { inner[i] = k[i] ^ 0x36; outer[i] = k[i] ^ 0x5c }
  inner.set(message, 64)
  outer.set(sha256(inner), 64)
  return sha256(outer)
}

/** What the box keeps of a key: SHA-256 of it, as hex. */
export const storedHash = (token: string): string => hex(sha256(utf8(token)))
/** What names the key to the box without giving it away. */
export const keyName = (token: string): string => hex(sha256(utf8(`${storedHash(token)}|kid`))).slice(0, 16)
/** The answer an honest box makes to `challenge`. */
export const expectedProof = (token: string, boxId: string, origin: string, challenge: string): string =>
  hex(hmacSha256(utf8(storedHash(token)), utf8(`skyctl-fleet-proof-v1\n${boxId}\n${origin}\n${challenge}`)))

/** `ok`: the box holds the key. `wrong`: an answer that does not match (another computer). `no_key`: it is the computer but does not hold this key
 * (ended there). `older`: it has no such route (a SkyCtl from before the proof) or does not answer like one. */
export type Proof = 'ok' | 'wrong' | 'no_key' | 'older'

const FRESH_MS = 10_000
const known = new Map<string, { at: number; promise: Promise<Proof> }>()

/** Forget what was proved of a key: the next call asks again. */
export const forgetProof = (): void => known.clear()

/**
 * Asks the box to prove it holds this peer's key. `get` fetches a path of the peer's address with no credential and no key (it throws when the box
 * does not answer, which the caller turns into "offline"). A proof is trusted for ten seconds, so one look at the screen is not a request per call;
 * a call that fails drops it. The challenge is new each time it is asked, so an answer recorded earlier is no use.
 */
export function proveBox(peer: Peer, get: (path: string) => Promise<Response>, now: number = Date.now()): Promise<Proof> {
  const id = `${peer.origin}|${peer.box_id}|${keyName(peer.token)}`
  const hit = known.get(id)
  if (hit && now - hit.at < FRESH_MS) return hit.promise
  const challenge = hex(crypto.getRandomValues(new Uint8Array(16)))
  const promise = (async (): Promise<Proof> => {
    const r = await get(`/api/fleet/proof?kid=${keyName(peer.token)}&n=${challenge}`)
    const body = (await r.json().catch(() => null)) as { proof?: unknown; key?: unknown } | null
    if (r.status === 404 && body?.key === 'error.fleet.no_proof') return 'no_key'
    if (!r.ok || typeof body?.proof !== 'string') return 'older'
    return body.proof === expectedProof(peer.token, peer.box_id, window.location.origin, challenge) ? 'ok' : 'wrong'
  })()
  known.set(id, { at: now, promise })
  void promise.then((p) => { if (p !== 'ok') known.delete(id) }, () => known.delete(id))
  return promise
}
