export interface DnsRecord {
  name: string;
  type: "A" | "TXT";
  content: string;
  ttl: number;
}

/** The thin interface to a DNS host. Any other provider replaces CloudflareDns by implementing this. Names are always full host names. */
export interface DnsProvider {
  list(name: string): Promise<DnsRecord[]>;
  /** Make the name hold exactly one A record with this address. */
  putA(name: string, ip: string, ttl: number): Promise<void>;
  /** Add a TXT value to the name (nothing happens if it is already there). */
  addTxt(name: string, value: string, ttl: number): Promise<void>;
  removeTxt(name: string, value: string): Promise<void>;
  /** Remove every A and TXT record at the name. */
  removeAll(name: string): Promise<void>;
}

export interface Challenge {
  value: string;
  /** Unix seconds after which the sweep removes it. */
  exp: number;
}

export interface Box {
  id: string;
  /** base64url of the 32-byte Ed25519 public key. */
  pk: string;
  created: number;
  ip?: string;
  /** When `ip` was last published to DNS (Unix seconds): an unchanged address is published again only after a day, to repair a record lost elsewhere. */
  ipAt?: number;
  /** The last signed call, kept to the day (Unix seconds); a box not seen for 120 days is removed. Absent in a box stored before it existed. */
  seen?: number;
  txts: Challenge[];
}

export interface Store {
  getBox(id: string): Promise<Box | null>;
  /** A new box: writes the box and its key. */
  createBox(box: Box): Promise<void>;
  /** An existing box: writes the box only; the challenge marker is written only when it changes (`hadChallenges` is what it was when the box was read). */
  saveBox(box: Box, hadChallenges: boolean): Promise<void>;
  /** Every box with its last-seen time when the store can say it without reading the box. */
  listBoxes(): Promise<{ id: string; seen?: number }[]>;
  deleteBox(id: string): Promise<void>;
  idByKey(pk: string): Promise<string | null>;
  /** Remember a nonce; true when it had been seen already. */
  nonceSeen(id: string, nonce: string, ttlSeconds: number): Promise<boolean>;
  /** Ids of boxes that have at least one TXT value outstanding. */
  withChallenges(): Promise<string[]>;
}

export interface RateLimiter {
  /** Count one hit in a window; false when the limit is already used up. */
  allow(key: string, limit: number, windowSeconds: number): Promise<boolean>;
}
