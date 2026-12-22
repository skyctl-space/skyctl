# Secure address: setup for the owner (runbook, 2026-12-21)

For [ADR 0085](../adr/0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md) (see its addendum of 2026-12-21) and [secure-address.md](secure-address.md). Decided 2026-12-21: the box names live in their own registered domain, `skyctl.link`, registered at Cloudflare and used as its own zone (Cloudflare's free plan refuses a subdomain zone, so there is no delegation and no NS record anywhere). Box names are `<id>.skyctl.link`; the relay Worker is served at `relay.skyctl.link`. `skyctl.space` (the site, the apt repository) is not involved. Placeholders only where you must supply a secret or an id. No secret goes in this file or in the repository.

## What is unverified (check each, write the result here)

- That `skyctl.link` is still available and its price and renewal at Cloudflare are acceptable.
- That `.link` is not HSTS-preloaded (it is not on the list as far as is known; `.app`, `.dev`, `.page` are, and were rejected so that the box's plain-http fallback keeps working). Check after the zone answers: `curl -sI https://skyctl.link | grep -i strict` should print nothing.
- That a Workers custom domain (`relay.skyctl.link`) can be attached on the free plan.

## 1. The domain and the Cloudflare account

1. The account uses a mailbox the project controls, with two-factor authentication (an authenticator app or a hardware key) and the recovery codes stored offline.
2. Register `skyctl.link` in that account (Domain Registration). It becomes a zone by itself. Turn auto-renew on and put the renewal date in a calendar.
3. Note the zone id (the zone's Overview page).
4. Create an API token scoped to **only that zone** (`skyctl.link`) with "Zone / DNS / Edit". Never a global key. Give it an expiry you can live with and note where it is stored (the Worker's secret store only).

## 2. Deploy the relay

The commands are in [relay/README.md](../../relay/README.md), "Deployment": the KV namespace, the ids in `relay/wrangler.toml`, the `CF_API_TOKEN` secret, `wrangler deploy`, then attach the custom domain `relay.skyctl.link` to the Worker (the commented `[[routes]]` block). The relay refuses to build any name that is not a random box id, so `relay`, `www`, `api`, `mail`, `_psl` and the like can never be taken by a box.

## 3. Verify

```sh
dig NS skyctl.link +short            # Cloudflare's two nameservers
curl -s https://relay.skyctl.link/v1/health
curl -sI https://skyctl.link | grep -i strict   # nothing: not HSTS
```

Then one registration from a test box against Let's Encrypt **staging** (slice H2). The same checks run periodically (a scheduled job or the relay's health route).

## 4. Later: the Public Suffix List and Let's Encrypt

Publish a `_psl` TXT record on `skyctl.link` as the list's maintainers ask, then open the pull request (a request for the registered domain itself). The review time is unknown: the launch does not wait for it. Also ask Let's Encrypt for a rate-limit override (the 50 certificates per week now belong to this domain alone).

## What NOT to do

- Never delete the zone while any name, box or the relay still points at it, and never let the domain lapse: boxes would lose their names and the zone's names could be taken by whoever registers it next.
- Never recreate the zone later under a different account; move it deliberately.
- Never give the project, an agent or a token your Cloudflare or registrar login. The token is zone-only.
- Never put the token in the repository, a workflow log or an issue.
