# SkyCtl Secure address relay

The small service behind the Secure address ([ADR 0085](../docs/adr/0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md), design in [secure-address.md](../docs/project/secure-address.md), slice H1). A box registers, then publishes its **private** address as `<id>.<box-zone>` and puts the `_acme-challenge` TXT value for its Let's Encrypt DNS-01 order. That is all it does. **The worker is deployed** (2026-12-22); the run with a real certificate is not yet verified, and nothing in the tests calls a real service.

It is a separate package: not in the web build, not in the cargo workspace. CI: `.github/workflows/relay.yml`, only when `relay/**` changes.

## Architecture

```
box --signed HTTPS--> Worker (src/worker.ts) --> handler (src/handler.ts)
                                                  |-- Store + RateLimiter (Workers KV; memory in tests)
                                                  `-- BoxDns (names built from a validated id only) --> DnsProvider
                                                         CloudflareDns (the zone's DNS API)  |  FakeDns (tests)
```

- `DnsProvider` (`src/types.ts`) is the only thing that knows the DNS host. Another host replaces `CloudflareDns` by implementing five methods.
- `BoxDns` is the only way the handler reaches DNS. It builds every name from the validated id (`<id>.<zone>`, `_acme-challenge.<id>.<zone>`) and re-parses it before each call, so no request can name the apex, `_psl`, NS records, a wildcard or another box.
- The domain is one constant, `DEFAULT_BOX_ZONE` in `src/config.ts` (`skyctl.link`), overridden by the `BOX_ZONE` variable.
- No dependency at runtime: Web Crypto (Ed25519, SHA-256) and hand-written validators. Dev dependencies: `typescript`, `@types/node` (pinned, lockfile committed). Tests use `node:test` and Node's built-in TypeScript support (Node 22.18 or later).

## API

Full wire format, canonical string, errors: [PROTOCOL.md](PROTOCOL.md). Vectors: [test-vectors.json](test-vectors.json) (`npm run vectors` rewrites it).

| Call | What |
| --- | --- |
| `POST /v1/register {box_pubkey}` | random id and full name; signed by the key itself; rate limited (5 per source address and 200 in all, per hour) |
| `PUT /v1/address {ip}` | A record, private IPv4 only (10/8, 172.16/12, 192.168/16; not 100.64/10) |
| `PUT /v1/challenge {token}` | TXT `_acme-challenge`, 43-character base64url, at most 2, gone after 10 minutes |
| `DELETE /v1/challenge`, `DELETE /v1/box` | clean up |
| `GET /v1/health` | `{"ok":true,"v":1}` |

Develop: `cd relay && npm ci && npm run check` (type-check and the tests).

## Threat model

| Threat | What stops it |
| --- | --- |
| Someone registers thousands of names | Per-source and global registration limits; registration needs a signature by the key it registers (cheap, but it costs a request each); no id is derived from input |
| A name outside the box's own is written (apex, `_psl`, NS, wildcard, another box) | `BoxDns` builds names itself from the signed id; `parseOwnName` re-checks; request bodies never carry a name; tested with traversal, case, unicode, dot, wildcard attacks |
| A public or odd address is published (the relay as a naming service for public hosts) | Strict IPv4 parser (no hex, octal, short forms, spaces, signs), allow list of three private ranges, IPv6 refused whole (so IPv4-mapped tricks cannot pass) |
| A request is forged | Ed25519 over method, path, time, nonce, id and body hash; same `unauthorized` for an unknown id and a bad signature |
| A request is replayed | 5-minute clock window plus a nonce store, filled only after a valid signature |
| A captured TXT or address stays forever | TXT values expire after 10 minutes (cleaned on the box's next call and by a scheduled sweep every 10 minutes); `DELETE /v1/box` |
| Request flooding, large bodies | 1024-byte body limit, per-box 60 calls per hour, Cloudflare's own edge protection |
| The log reveals who runs a box | The code never logs (a test fails on any `console.` call and on any console output); aggregate counters are not implemented |
| The DNS token leaks | It is a Worker secret scoped to the one zone's DNS edit; never in the repository |
| The relay is compromised | An attacker could point names elsewhere or get a certificate for an id, but only for private addresses and only people on the same network are exposed; boxes keep working over plain http. This is the residual risk named in ADR 0085 |
| Weak KV consistency | Rate limits and the nonce check are best effort across data centres (KV has no atomic increment). A Durable Object can implement `Store` and `RateLimiter` if abuse appears |

## What the relay learns, and what it does not hold

- Learns: the box id, the box's public key, the private address the box publishes, and the source address of each request (used in memory to rate limit, stored only as a one-hour hashed counter, never logged). The DNS host sees ordinary DNS queries.
- Does **not** hold: any private key (the box's TLS key and signing key stay on the box), a password, a site, a coordinate or any traffic. It never sees the certificate.
- Cloudflare itself (the platform) has its own request logs and dashboards; the project cannot switch those off. The `workers_dev` hostname is disabled, and observability stays off in `wrangler.toml`.

## Deployment (for the owner; the worker was deployed 2026-12-22, kept for a redeploy)

The steps below were run for the live relay; the run with a real certificate is not yet verified. Values in angle brackets are yours; no secret goes in the repository.

1. Domain: register `skyctl.link` at Cloudflare (the registrar and the DNS are then the same account; no Namecheap step, no NS records, `skyctl.space` is not involved). The domain is its own Cloudflare zone; note its zone id.
2. Cloudflare: create an API token with only "Zone / DNS / Edit" on that one zone (`skyctl.link`).
3. Create a KV namespace: `npx wrangler kv namespace create RELAY_KV`; put the ids in `wrangler.toml` (the placeholders `REPLACE_WITH_...`).
4. Secret: `npx wrangler secret put CF_API_TOKEN` (paste the token when asked; it is stored by the platform only).
5. Deploy: `cd relay && npm ci && npx wrangler deploy`; attach the custom domain `relay.skyctl.link` (a Workers custom domain in the same zone; the commented `[[routes]]` block in `wrangler.toml`). The code reserves `relay`, `www`, `api`, `mail`, `_psl`, `_acme-challenge`, `_dmarc` and every label that is not a random id, so no box can ever take such a name.
6. Check `GET /v1/health`; set up the delegation monitor on it and on a test name; run one registration from a test box against Let's Encrypt **staging** first (slice H2).

### Updating a deployed relay (what the owner runs)

The relay code changes independently of the app release. After a pull request that touches `relay/`: `cd relay && git pull && npm ci && npm run check && npx wrangler deploy` (the wrangler in `package.json` is pinned; `npx wrangler login` once if the session has ended). No secret, variable or KV change is needed for the changes below. The new relay accepts the requests of every box that exists (the wire protocol did not change), and a new box works with the old relay.

- 2026-12-22 (security review F1, F2, F7): the registration signature is checked before any counter is written, the per-source limit counts an IPv6 /64 as one source, the global limit counts created boxes only; `100.64.0.0/10` is no longer accepted by `PUT /v1/address` (the box never sent it); `DELETE /v1/challenge` and the sweep remove every TXT at the challenge name. A box that had published a 100.64/10 address (none does) would get 422 on its next update.

- 2026-12-22 (security review F3, F4): a call writes less (the key only when a box is registered, the challenge marker only when it changes, an unchanged address is neither sent to DNS nor stored again until a day has passed); every box keeps a last-seen time (stored with the box and as its KV metadata, updated at most once a day), and the scheduled run, every 10 minutes, removes boxes not seen for 120 days with their records and their registration, at most 4 a run (a Worker run has a small allowance of outside calls). A box stored before this change is judged by its creation time until it calls once. A removed box that comes back gets `401 unauthorized` until the app re-registers it on that answer (the next server change); nothing else is needed on the relay. The box side: three propagation timeouts in a row are retried after 2 minutes, the fourth and later climb the normal back-off (5 min, 15 min, 45 min, up to 6 h).

### Checklist before the first real box

- [ ] The zone `skyctl.link` answers from the public internet
- [ ] The token is scoped to that zone only, expiry noted in a calendar
- [ ] `workers_dev` off, logs/observability off, no Logpush
- [ ] KV namespace created, `CF_ZONE_ID` and the namespace id filled in
- [ ] Health monitor and an alert to the person on call (O2)
- [ ] Public Suffix List request for `skyctl.link` (Let's Encrypt limit of 50 certificates per week per registered domain, ADR 0085)
- [ ] Privacy text for Settings > Secure address says what is in the section above
