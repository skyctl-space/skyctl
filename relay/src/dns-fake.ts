import type { DnsProvider, DnsRecord } from "./types.ts";

/** An in-memory DNS host for tests and local runs. */
export class FakeDns implements DnsProvider {
  records: DnsRecord[] = [];
  calls: string[] = [];
  failNext = false;

  private check(): void {
    if (this.failNext) {
      this.failNext = false;
      throw new Error("provider down");
    }
  }
  async list(name: string): Promise<DnsRecord[]> {
    this.check();
    return this.records.filter((r) => r.name === name).map((r) => ({ ...r }));
  }
  async putA(name: string, ip: string, ttl: number): Promise<void> {
    this.check();
    this.calls.push(`putA ${name}`);
    this.records = this.records.filter((r) => !(r.name === name && r.type === "A"));
    this.records.push({ name, type: "A", content: ip, ttl });
  }
  async addTxt(name: string, value: string, ttl: number): Promise<void> {
    this.check();
    this.calls.push(`addTxt ${name}`);
    if (!this.records.some((r) => r.name === name && r.type === "TXT" && r.content === value)) {
      this.records.push({ name, type: "TXT", content: value, ttl });
    }
  }
  async removeTxt(name: string, value: string): Promise<void> {
    this.check();
    this.calls.push(`removeTxt ${name}`);
    this.records = this.records.filter((r) => !(r.name === name && r.type === "TXT" && r.content === value));
  }
  async removeAll(name: string): Promise<void> {
    this.check();
    this.calls.push(`removeAll ${name}`);
    this.records = this.records.filter((r) => r.name !== name);
  }
}
