# Cutover to skyctl.app and apt.skyctl.app

State of 2026-12-22 ([ADR 0088](../adr/0088-the-site-and-the-apt-repository-live-at-skyctl-app.md)). The apt repository, the redirects and the website's move are **done and live**; what is left is to fix **the old `github.io` apt line, which fails** (step B4 below), the rest of B4, one pull request of C1, and the soak (the 302s become 301s after 48 hours, then `APT_PUBLISH=repo`). A step marked Owner changes Cloudflare, Namecheap or a GitHub setting and is done only on the owner's go; steps marked Agent are pull requests and checks. The repository is public: this page describes each Cloudflare rule by what it matches and holds no rule identifier or account detail.

## What is in place (2026-12-22)

- **apt.skyctl.app**: its repository `skyctl-space/skyctl-apt` (own Pages site, HTTPS enforced) holds only the small signed files: `dists/`, `skyctl.gpg`, `skyctl.asc`, the index page and `CNAME`. The packages are release assets (ADR 0088: GitHub refuses a file over 100 MB in git). `APT_PUBLISH=both` is set on `skyctl-space/skyctl` (the project site still serves the packages as before; the secret `APT_REPO_TOKEN` is stored) and the workflow checks before publishing that every package of the index is a release asset.
- **The website**: the organisation site's custom domain is `skyctl.app` (the site pull request, B1, merged 13:56 local time on 2026-12-22); B2 (it answers) and B3 (the `skyctl.space` redirect) are done.
- **Cloudflare, both zones**: SSL/TLS mode **Full** (not strict; Cloudflare handles the certificates, see below). Apex and `www` of both names are proxied; "Always Use HTTPS" is on.
- **Redirect rules of the zone `skyctl.app`** (Single Redirect, all 302 for now, query not kept, in this order):
  1. the colour picture package (`/pool/main/all/skyctl-sky-colour_*_all.deb`);
  2. the app package (`/pool/main/*/skyctl_*-1_*.deb`);
  3. the driver packages (`/pool/main/*/skyctl-driver-*_*_*.deb`), which matches the names that ADR 0090 and `scripts/build-driver-debs.py` produce;
  4. the old github.io apt line: host `skyctl.app` with a path starting `/skyctl/dists/` or `/skyctl/pool/`, or `/skyctl/skyctl.gpg` or `/skyctl/skyctl.asc`, sent to the same path without `/skyctl` on `apt.skyctl.app`;
  5. `www.skyctl.app` to `skyctl.app` (301, query kept).

  The three package rules match the host `apt.skyctl.app`. The rules in full, as the replay tests read them (`packaging/apt-pool-redirects.json`; `scripts/test-apt-pool-redirects.sh` replays the names the build scripts make and any `Packages` file against them and checks that `docs/project/apt-repository.md` holds the same text):

  ```
  https://apt.skyctl.app/pool/main/*/skyctl_*-1_*.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/v${2}/skyctl_${2}-1_${3}.deb
  https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_*_all.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/sky-colour-${1}/skyctl-sky-colour_${1}_all.deb
  https://apt.skyctl.app/pool/main/*/skyctl-driver-*_*_*.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/driver-${2}-${3}/skyctl-driver-${2}_${3}_${4}.deb
  ```

  `${n}` counts the `*` from the left, the first one in the path being 1. App tags are `v<ver>` and the package revision is always `-1`; colour and driver tags carry their own version and revision. Avoid `~` in a package version (GitHub rewrites some characters in asset names, so the redirect would no longer match): use dots.
- **Cache rule** (zone `skyctl.app`): bypass for `apt.skyctl.app` `/dists/*`, `/skyctl.gpg` and `/skyctl.asc`, so a new index is seen at once.
- **Redirect rules of the zone `skyctl.space`** (apex and `www`, 302): first, the old apt paths (`/skyctl/dists/`, `/skyctl/pool/`, `/skyctl/skyctl.gpg`, `/skyctl/skyctl.asc`) to `apt.skyctl.app` with the `/skyctl` prefix dropped and the query dropped; second, everything else to the same path on `skyctl.app`, query kept.
- **Tests passed before the flip**: T1 (apt through a Cloudflare 302 then GitHub's 301) on amd64 and arm64, T1b, and the chained-redirect case (`APT_CHAIN=1`) in Debian 12, Ubuntu 22.04 and Ubuntu 24.04. apt follows up to 10 redirects (`Acquire::http::MaxRedirects`) and refuses only an https to http downgrade.
- Pull requests merged: the workflow switch (1010), the apt files in their own repository and the release-asset design (1015), the colour package (1019), the driver packages (1030).

## Certificates: Cloudflare, not GitHub (owner's decision, 2026-12-22)

Both zones use SSL/TLS mode **Full (not strict)**. Visitors and apt get Cloudflare's own certificates for `skyctl.app`, `www`, `apt` and `skyctl.space`; the leg from Cloudflare to GitHub is encrypted but not authenticated. What protects the packages is not the transport: the index is GPG-signed and every package's SHA-256 is in it. There was no wait for a GitHub certificate; GitHub routes by the `Host` header. A failing or expired GitHub certificate behind the proxy shows nothing in this mode, so no reminder is needed.

## Done

| # | Who | Step |
|---|---|---|
| A1 | Owner | SSL/TLS mode Full in both zones |
| A2 | Owner | Zone `skyctl.app`: apex and `www` proxied, Always Use HTTPS |
| A3 | Owner | Zone `skyctl.space`: apex and `www` proxied, Always Use HTTPS, the old-apt-path rule |
| A4 | Owner | Zone `skyctl.app`: the old github.io apt line rule |
| B1 | Owner + agent | The organisation site's custom domain changed to `skyctl.app` (site pull request merged 13:56 local) |
| B2 | Agent | `skyctl.app` answers with the new home page |
| B3 | Owner | Zone `skyctl.space`: the second rule (everything else to `skyctl.app`); the gap ended |

## Still open, in this order

| # | Who | Step | Check |
|---|---|---|---|
| B4 | Agent | **Not done: one check fails and some were not run** (see *B4 results*). **T3**: the matrix below (it includes what A5 would have checked, every old line ending in the release asset); `scripts/test-apt-redirect.sh` against `https://skyctl.space/skyctl`, `https://skyctl-space.github.io/skyctl`, `https://skyctl.app/skyctl` and `https://apt.skyctl.app`; every page of the site in Chrome and Safari on a phone and a desktop width; the Install page's commands; the manual; the skyview demo (its pack and wasm load); the Place step's location hop from a phone. The owner tells what `cat /etc/apt/sources.list.d/skyctl.list` says on the Pi | all green |
| C1 | Agent | **Partly done.** Pull request 1000 (docs and checklist) and landing source 1034 (`site.config.json`) are merged, 1034 before B4 was green although the order here said to wait; skyview 81 (three doc lines) is **still open**. The *Site* workflow ran green on main after 1000 merged | skyview 81 merged |
| C2 | Owner | **Not done**: the organisation profile's `blog` is still `https://skyctl.space` (change it to `https://skyctl.app`). Search Console (add `skyctl.app`): not checked | |
| C3 | Owner | **Not done, not due yet**: **48 hours after the rules went live** (they went live on 2026-12-22): change the 302s to **301** (both zones: the `skyctl.space` rules, the old github.io apt line rule and the three package rules on `apt.skyctl.app`; the `www.skyctl.app` rule is a 301 already); then Search Console, Change of address from the `skyctl.space` property | `curl -sI` shows 301 |
| C4 | Agent | **Not done** (`APT_PUBLISH` is `both`). After the soak and the 301s: `APT_PUBLISH=repo` (the project site stops serving the packages and the index: about 410 MB leave the project site; never before the redirects have soaked, because until then a request that misses them would find nothing), run the *Site* workflow, run T3 again | T3 green |
| C5 | Both | **Ongoing**: the `skyctl.space` redirect is in place. Keep it at least 12 months, the domain registered at least two years. A later release may rewrite an exact old line on the boxes (not part of this change) | |

### B4 results (2026-12-22, release 0.31.0, clean containers)

Each cell is Debian 12, Ubuntu 22.04 and Ubuntu 24.04.

| Check | arm64 | amd64 |
|---|---|---|
| `test-apt-redirect.sh https://apt.skyctl.app` | pass | pass |
| `test-apt-redirect.sh https://skyctl.app/skyctl` | pass | pass |
| `test-apt-redirect.sh https://skyctl.space/skyctl` | pass | pass |
| `test-apt-redirect.sh https://skyctl-space.github.io/skyctl` | **fail** | **fail** |
| Full `apt-get install skyctl` from `apt.skyctl.app` | pass | pass |
| Upgrade 0.30.0 to 0.31.0 with apt (Debian 12) | pass | not run |

The full install brought in 0.31.0, the four `skyctl-driver-*` packages and `skyctl-sky-colour`; `ldd` on the installed programs and libraries under `/opt/skyctl` found nothing missing and `skyctl-server --help` ran. In the upgrade, plain `apt-get upgrade` kept `skyctl` back (as `docs/guide/updating.md` says) and `apt upgrade` took it. The curl matrix below answered as listed, except that the `github.io` addresses redirect to `http://skyctl.app/...` first and reach `https` in one more hop.

**The failure.** The organisation site does not enforce HTTPS, so GitHub answers the old `https://skyctl-space.github.io/skyctl/...` addresses with a 301 to `http://skyctl.app/...`. apt refuses a redirect from https to http, so a computer that still has the `github.io` line cannot install or update from it. Browsers and `curl -L` follow it, which is why the curl matrix does not show it. The other three lines work. Two ways out: the owner turns on **Enforce HTTPS** for the organisation site's Pages (GitHub must first issue its own certificate for `skyctl.app`, which may need the record grey while it does, as in *GitHub's certificate renewal* below), then run `scripts/test-apt-redirect.sh https://skyctl-space.github.io/skyctl` again; or such a computer changes its line to `https://apt.skyctl.app`. The chained-redirect test before the flip did not catch this: its servers stand for the redirects, not for the `http` in GitHub's `Location`.

**Not run**: the site's pages in Chrome and Safari on a phone and a desktop width, the manual in a browser, the skyview demo's pack and wasm, the Place step's location hop from a phone, and the source line on the Pi (the owner's to tell).

**Decision (owner, 2026-12-23): tell users to switch.** The GitHub Pages and DNS settings stay as they are. The release notes of 0.31.0, the Install page of the site and the manual say that the `github.io` line no longer works and give the fix:

```sh
sudo sed -i 's#https://skyctl-space.github.io/skyctl#https://apt.skyctl.app#' /etc/apt/sources.list.d/skyctl.list && sudo apt update
```

If your file is `skyctl.sources` (the deb822 format), put that name in the command. The key file and the `signed-by` line stay as they are. Checked in a Debian 12 arm64 container against the real addresses, with the one-line and the deb822 source: `apt update` failed on the old line and passed after the command, with 0.31.0 as the candidate. So the `github.io` row above stays **fail** on purpose.

### The curl matrix after B3

```
https://skyctl.app/                                   200
https://www.skyctl.app/                               301 to https://skyctl.app/
http://skyctl.app/                                    301 to https
https://skyctl.app/skyctl/manual/                     200
https://skyctl.app/skyview/                           200
https://skyctl.app/skyctl/dists/stable/InRelease      302 (301 later) to https://apt.skyctl.app/dists/stable/InRelease
https://skyctl.app/skyctl/pool/main/arm64/<deb>       302 to https://apt.skyctl.app/pool/main/arm64/<deb>
https://skyctl.app/skyctl/skyctl.gpg                  302 to https://apt.skyctl.app/skyctl.gpg
https://apt.skyctl.app/dists/stable/InRelease         200
https://apt.skyctl.app/skyctl.gpg                     200
https://apt.skyctl.app/pool/main/arm64/<deb>          302 to https://github.com/skyctl-space/skyctl/releases/download/v<ver>/<deb>, then 302 to GitHub's objects host, then 200
https://skyctl-space.github.io/skyctl/manual/         301 to https://skyctl.app/skyctl/manual/
https://skyctl-space.github.io/skyctl/dists/stable/InRelease   301 to skyctl.app/skyctl/..., then 302 to apt.skyctl.app
https://skyctl.space/skyctl/dists/stable/InRelease    302 to https://apt.skyctl.app/dists/stable/InRelease
https://skyctl.space/skyctl/pool/main/arm64/<deb>     302 to https://apt.skyctl.app/pool/main/arm64/<deb>
https://www.skyctl.space/install/                     302 to https://skyctl.app/install/
http://skyctl.space/                                  301 to https, then 302 to https://skyctl.app/
```

The old box with the github.io line goes through four hops (GitHub 301, `skyctl.app` 302, `apt.skyctl.app` 302 to the release, the release's 302 to the objects host); `APT_CHAIN=1 scripts/test-apt-redirect.sh https://skyctl-space.github.io/skyctl` covers the shape and passed with three chained redirects.

## GitHub's certificate renewal (only if the zone returns to Full (strict))

In Full mode (the decision above) Cloudflare does not check GitHub's certificate, so an expired or failing one behind the proxy shows nothing, and no action or calendar reminder is needed. Only if the owner returns a zone to **Full (strict)**: a failing renewal gives visitors a 526; set that host's record grey, wait until the repository's Pages settings show the renewed certificate (remove and re-enter the custom domain if it does not), check `curl -vI`, then orange again. Never leave SSL/TLS on Flexible.

## Rollback

- **Before B1**: nothing visible changed; remove the A3 and A4 rules, set both apexes and `www` grey again (and SSL back if wanted).
- **After B1, before B3** (gap open): `gh api -X PUT repos/skyctl-space/skyctl-space.github.io/pages -f cname=skyctl.space` (or revert pull request 3): GitHub serves `skyctl.space` again, its certificate is still valid. The `skyctl.app` records may stay.
- **After B3**: disable the rules of A3, A4 and B3, set `skyctl.space` and `skyctl.app` apex and `www` grey again (the GitHub addresses are still in the records), and put the organisation site's domain back to `skyctl.space`. A 302 is not cached by browsers; that is why the first 48 hours use it. Revert the docs pull request if it was merged.
- **`apt.skyctl.app`**: set it grey and delete the three package rules and the cache rule (the old lines keep working through the project site while `APT_PUBLISH=both`).
- **After the 301s or after `APT_PUBLISH=repo`**: a rollback needs the reverse redirects in Cloudflare and `APT_PUBLISH=both` again first. `APT_PUBLISH=pages` returns the workflow to the behaviour it had before the move.

## Tests and tools

- `scripts/test-apt-redirect.sh <apt base URL> [linux/amd64|linux/arm64]`: apt in clean Debian 12, Ubuntu 22.04 and Ubuntu 24.04 containers, the one-line and the deb822 source, `apt update`, `apt-cache policy`, the redirect chain of the package, and a download-only install. `APT_CHAIN=1` puts two redirecting servers in front of the address.
- Colima must be running for it; nothing is installed on this Mac.

## History: 2026-12-22

- T1b through a Cloudflare 302 then GitHub's 301 passed on amd64 and arm64 (a new proxied record answered 522 for about a minute while a rule reached the edges: wait before testing). `skyctl.space` moved to Cloudflare's name servers (the registry change took a few hours). The record import made every record orange; they were set grey.
- Records, the repository `skyctl-apt`, the secret `APT_REPO_TOKEN` and the Pages settings were created; `APT_PUBLISH=both` was set at about 11:20 local time; the package redirect rules, the cache rule and SSL Full (strict) followed and `apt.skyctl.app` was turned orange.
- Steps A1 to A4 followed (SSL Full on both zones, apex and `www` proxied, the two old-apt-path rules); the site pull request (B1) merged at 13:56 local time; B2 and B3 followed.
