import type { DnsProvider, DnsRecord } from "./types.ts";

type FetchFn = (url: string, init: RequestInit) => Promise<Response>;

interface CfRecord {
  id: string;
  name: string;
  type: string;
  content: string;
  ttl: number;
}

const unquote = (s: string): string => (s.length >= 2 && s.startsWith('"') && s.endsWith('"') ? s.slice(1, -1) : s);

/** Cloudflare's DNS API for one zone. The token needs only "DNS: Edit" on that zone and comes from the platform's secret store. */
export class CloudflareDns implements DnsProvider {
  private base: string;
  private token: string;
  private doFetch: FetchFn;
  constructor(zoneId: string, token: string, doFetch: FetchFn = (u, i) => fetch(u, i), apiBase = "https://api.cloudflare.com/client/v4") {
    this.token = token;
    this.doFetch = doFetch;
    if (!/^[0-9a-f]{32}$/.test(zoneId)) throw new Error("zone id must be 32 hex characters");
    this.base = `${apiBase}/zones/${zoneId}/dns_records`;
  }

  private async call(method: string, url: string, body?: unknown): Promise<any> {
    const res = await this.doFetch(url, {
      method,
      headers: { authorization: `Bearer ${this.token}`, "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const json: any = await res.json().catch(() => null);
    if (!res.ok || !json || json.success !== true) throw new Error(`dns provider ${method} failed (${res.status})`);
    return json;
  }

  private async raw(name: string, type?: string): Promise<CfRecord[]> {
    const q = new URLSearchParams({ name, per_page: "100" });
    if (type) q.set("type", type);
    const json = await this.call("GET", `${this.base}?${q}`);
    return (json.result as CfRecord[]).filter((r) => r.name === name && (r.type === "A" || r.type === "TXT"));
  }

  async list(name: string): Promise<DnsRecord[]> {
    return (await this.raw(name)).map((r) => ({
      name: r.name,
      type: r.type as "A" | "TXT",
      content: r.type === "TXT" ? unquote(r.content) : r.content,
      ttl: r.ttl,
    }));
  }

  async putA(name: string, ip: string, ttl: number): Promise<void> {
    const have = await this.raw(name, "A");
    const [first, ...extra] = have;
    const body = { type: "A", name, content: ip, ttl, proxied: false };
    if (first) await this.call("PUT", `${this.base}/${first.id}`, body);
    else await this.call("POST", this.base, body);
    for (const r of extra) await this.call("DELETE", `${this.base}/${r.id}`);
  }

  async addTxt(name: string, value: string, ttl: number): Promise<void> {
    const have = await this.raw(name, "TXT");
    if (have.some((r) => unquote(r.content) === value)) return;
    await this.call("POST", this.base, { type: "TXT", name, content: value, ttl });
  }

  async removeTxt(name: string, value: string): Promise<void> {
    for (const r of await this.raw(name, "TXT")) {
      if (unquote(r.content) === value) await this.call("DELETE", `${this.base}/${r.id}`);
    }
  }

  async removeAll(name: string): Promise<void> {
    for (const r of await this.raw(name)) await this.call("DELETE", `${this.base}/${r.id}`);
  }
}
