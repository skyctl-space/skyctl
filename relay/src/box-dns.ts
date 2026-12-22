import { challengeHostFor, hostFor, isId, parseOwnName } from "./names.ts";
import type { DnsProvider } from "./types.ts";

/** The only way the handler reaches DNS. It builds every name itself from a validated id and checks it again before each call, so no input can
 * name another box, the apex, `_psl`, NS records or a wildcard. */
export class BoxDns {
  private provider: DnsProvider;
  private zone: string;
  constructor(provider: DnsProvider, zone: string) {
    this.provider = provider;
    this.zone = zone;
  }

  private own(id: string, challenge: boolean): string {
    if (!isId(id)) throw new Error("scope: bad id");
    const name = challenge ? challengeHostFor(id, this.zone) : hostFor(id, this.zone);
    const parsed = parseOwnName(name, this.zone);
    if (!parsed || parsed.id !== id || parsed.challenge !== challenge) throw new Error("scope: name outside the box");
    return name;
  }

  async setAddress(id: string, ip: string, ttl: number): Promise<void> {
    return this.provider.putA(this.own(id, false), ip, ttl);
  }
  async addChallenge(id: string, value: string, ttl: number): Promise<void> {
    return this.provider.addTxt(this.own(id, true), value, ttl);
  }
  async removeChallenge(id: string, value: string): Promise<void> {
    return this.provider.removeTxt(this.own(id, true), value);
  }
  /** Removes every TXT value at the box's challenge name, whatever the store remembers (a value can be orphaned by a failed call). */
  async clearChallenges(id: string): Promise<void> {
    const name = this.own(id, true);
    for (const r of await this.provider.list(name)) if (r.type === "TXT") await this.provider.removeTxt(name, r.content);
  }
  async removeBox(id: string): Promise<void> {
    await this.provider.removeAll(this.own(id, true));
    await this.provider.removeAll(this.own(id, false));
  }
}
