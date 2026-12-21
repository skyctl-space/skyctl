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
  txts: Challenge[];
}

export interface Store {
  getBox(id: string): Promise<Box | null>;
  putBox(box: Box): Promise<void>;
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
