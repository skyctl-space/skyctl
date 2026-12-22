# 0088. The site lives at skyctl.app and the apt repository at apt.skyctl.app

- Status: Accepted (owner, chat, 2026-12-22); prepared in draft pull requests, the cutover is not scheduled (after the flip day)
- Date: 2026-12-22

## Context

The site, the user manual, the skyview demo and the apt repository are served from `skyctl.space` (GitHub Pages: the organisation site plus the project sites of `skyctl` and `skyview`, which inherit its custom domain). `skyctl.space` was hijacked once, is registered at Namecheap and expires 2027-05-04. The project owns `skyctl.app` (Cloudflare), which is also a better name, and a GitHub Pages site has one custom domain only.

## Decision

1. The landing page, the manual (`/skyctl/manual/`) and the demo (`/skyview/`) are served at `https://skyctl.app`.
2. The apt repository gets its own host, `https://apt.skyctl.app`, served by its own repository `skyctl-space/skyctl-apt` (its own Pages site, because one site has one domain). Layout at the root: `dists/`, `pool/`, `skyctl.gpg`, `skyctl.asc`. The owner creates it at the cutover step, after being told; nothing creates it earlier.
3. The signing key does not change. A box trusts the key file (`signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg`, shipped in the package), not the host.
4. `skyctl.space` stays registered and its DNS moves to Cloudflare, where a redirect keeps old links and old `apt` lines working (302 for 48 hours, then 301). No `@skyctl.space` email is in use, so nothing replaces the old forwarding.
5. The workflow that publishes the apt files has a switch (`APT_PUBLISH`: `pages`, `both`, `repo`) and a target (`APT_TARGET_REPO`, `APT_TARGET_BRANCH`); the default is today's behaviour. Order: `both` first, `repo` only when nothing depends on the old paths.

## What keeps working (owner's choice, 2026-12-22: a redirect, not a second copy)

- A box with the `skyctl.space/skyctl` line: a Cloudflare redirect on `skyctl.space` sends `/skyctl/dists/*`, `/skyctl/pool/*`, `/skyctl/skyctl.gpg` and `/skyctl/skyctl.asc` to `https://apt.skyctl.app/<the rest>` (the apt files are no longer under `/skyctl/` there), and every other path to `https://skyctl.app/<path>`.
- A box with the `skyctl-space.github.io/skyctl` line (the manual's line since 0.25): GitHub answers 301 to `https://skyctl.app/skyctl/dists/...`; a Cloudflare redirect on `skyctl.app` sends the same four paths on to `https://apt.skyctl.app/<the rest>`. That is a double redirect, which apt follows (`docs/project/skyctl-app-cutover.md` says what was verified). The manual (`/skyctl/manual/`) is not matched by the rule.
- So `skyctl.app` is **proxied** by Cloudflare (orange cloud), but only after GitHub has issued its certificate for it, with SSL/TLS mode Full (strict) and Enforce HTTPS on in GitHub Pages. If GitHub's certificate renewal ever fails behind the proxy, the rollback is to set the records grey again.
- The apt files stay in the project site's `/skyctl/` folder only for the cutover day (`APT_PUBLISH=both`), until the redirect is verified; then `APT_PUBLISH=repo`. The roughly 410 MB leave that site after the redirect has soaked, not before (GitHub's limit is 1 GB per Pages site, and the two copies together stay below it).
- A later release may rewrite an exact old line in `/etc/apt/sources.list.d/skyctl.list` to the new address (not part of this change; never before the redirect has soaked for a week).

## Alternatives considered

- Keep the apt files at `skyctl.app/skyctl/` (no new repository): fewer moving parts, but the owner chose a separate host so that the repository and the site can change independently.
- A mirror site on `skyctl.space` instead of a redirect: no real 301, a second copy to keep fresh.

## Consequences

One more repository and one token to look after; the domain change is reversible until the 301 is set (rollback in [skyctl-app-cutover.md](../project/skyctl-app-cutover.md)). The ADR 0085 text about `skyctl.space` is history and stays.
