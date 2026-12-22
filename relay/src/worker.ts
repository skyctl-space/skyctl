import { DEFAULT_BOX_ZONE, DEFAULT_LIMITS } from "./config.ts";
import { CloudflareDns } from "./dns-cloudflare.ts";
import { createHandler, sweepChallenges, sweepStale } from "./handler.ts";
import { KvStore, type KvLike } from "./store.ts";
import { systemRandom } from "./util.ts";

interface Env {
  /** Secret: a Cloudflare API token with DNS edit on the one zone. Set with `wrangler secret put CF_API_TOKEN`. */
  CF_API_TOKEN: string;
  CF_ZONE_ID: string;
  BOX_ZONE?: string;
  RELAY_KV: KvLike;
}

function deps(env: Env) {
  const now = () => Math.floor(Date.now() / 1000);
  const kv = new KvStore(env.RELAY_KV, now);
  return {
    zone: env.BOX_ZONE ?? DEFAULT_BOX_ZONE,
    dns: new CloudflareDns(env.CF_ZONE_ID, env.CF_API_TOKEN),
    store: kv,
    limiter: kv,
    limits: DEFAULT_LIMITS,
    now,
    random: systemRandom,
  };
}

export default {
  fetch(req: Request, env: Env): Promise<Response> {
    return createHandler(deps(env))(req);
  },
  async scheduled(_event: unknown, env: Env): Promise<void> {
    const d = deps(env);
    await sweepChallenges(d);
    await sweepStale(d, d.limits.staleAfter);
  },
};
