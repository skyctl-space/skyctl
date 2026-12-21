import { b64uDecode, b64uEncode, sha256Hex } from "./util.ts";

export const SIGN_PREFIX = "SKYCTL-RELAY-V1";

export interface SignedParts {
  method: string;
  /** The URL path only, e.g. /v1/address. No query string is ever signed or accepted. */
  path: string;
  /** Unix seconds, decimal text, exactly as sent in X-Skyctl-Timestamp. */
  timestamp: string;
  /** base64url, 16 to 32 bytes, exactly as sent in X-Skyctl-Nonce. */
  nonce: string;
  /** The box id, or "-" for the registration request. */
  id: string;
  body: Uint8Array;
}

/** The text a box signs; see PROTOCOL.md. */
export async function canonicalString(p: SignedParts): Promise<string> {
  const bodyHash = await sha256Hex(p.body);
  return [SIGN_PREFIX, p.method, p.path, p.timestamp, p.nonce, p.id, bodyHash].join("\n");
}

export async function importPublicKey(pk: string): Promise<CryptoKey | null> {
  const raw = b64uDecode(pk);
  if (!raw || raw.length !== 32 || raw.every((b) => b === 0)) return null;
  try {
    return await crypto.subtle.importKey("raw", raw, { name: "Ed25519" }, false, ["verify"]);
  } catch {
    return null;
  }
}

export async function verifySignature(pk: string, sigB64: string, canonical: string): Promise<boolean> {
  const sig = b64uDecode(sigB64);
  if (!sig || sig.length !== 64) return false;
  const key = await importPublicKey(pk);
  if (!key) return false;
  try {
    return await crypto.subtle.verify({ name: "Ed25519" }, key, sig, new TextEncoder().encode(canonical) as BufferSource);
  } catch {
    return false;
  }
}

/** Used by tests and the vector generator (a box implements its own). */
export async function signCanonical(privateKey: CryptoKey, canonical: string): Promise<string> {
  const sig = await crypto.subtle.sign({ name: "Ed25519" }, privateKey, new TextEncoder().encode(canonical) as BufferSource);
  return b64uEncode(new Uint8Array(sig));
}
