import { RESERVED_LABELS } from "./config.ts";

/** Box ids: 12 characters of lower-case base32, random, never derived from anything the box sends. */
export const ID_RE = /^[a-z2-7]{12}$/;
export const CHALLENGE_LABEL = "_acme-challenge";

export function isId(s: unknown): s is string {
  return typeof s === "string" && ID_RE.test(s) && !RESERVED_LABELS.includes(s) && !s.startsWith("_");
}

export function hostFor(id: string, zone: string): string {
  if (!isId(id)) throw new Error("bad id");
  return `${id}.${zone}`;
}

export function challengeHostFor(id: string, zone: string): string {
  return `${CHALLENGE_LABEL}.${hostFor(id, zone)}`;
}

/** The only names the relay may write: `<id>.<zone>` and `_acme-challenge.<id>.<zone>`. Anything else (apex, `_psl`, NS, wildcards, other labels,
 * upper case, a trailing dot, other characters) gives null. */
export function parseOwnName(name: string, zone: string): { id: string; challenge: boolean } | null {
  if (typeof name !== "string") return null;
  const suffix = `.${zone}`;
  if (!name.endsWith(suffix)) return null;
  const head = name.slice(0, name.length - suffix.length);
  const challenge = head.startsWith(`${CHALLENGE_LABEL}.`);
  const id = challenge ? head.slice(CHALLENGE_LABEL.length + 1) : head;
  return isId(id) ? { id, challenge } : null;
}
