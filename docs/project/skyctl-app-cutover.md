# Cutover to skyctl.app and apt.skyctl.app

Decided 2026-12-22 ([ADR 0088](../adr/0088-the-site-and-the-apt-repository-live-at-skyctl-app.md)). The apt repository part is **live and done**; what is left is moving the website. Every step marked Owner changes Cloudflare, Namecheap or a GitHub setting and is done only on the owner's go; steps marked Agent are pull requests and checks.

## What is already done (2026-12-22)

- **apt.skyctl.app is live and used by nobody yet** (the manual still shows the old line until the docs pull request merges). Its repository `skyctl-space/skyctl-apt` (own Pages site, HTTPS enforced, certificate valid to 2027-03-22) holds only the small signed files: `dists/`, `skyctl.gpg`, `skyctl.asc`, the index page and `CNAME`. The packages are release assets (ADR 0088: GitHub refuses a file over 100 MB in git).
- **Cloudflare, zone `skyctl.app`**: SSL/TLS currently **Full (strict)** (step 1 below changes it to **Full**, the owner's decision of 2026-12-22: Cloudflare handles the certificates); `apt.skyctl.app` **proxied**; three Single Redirect rules, in this order, all wildcard patterns, 302 for now, query not kept; one cache rule (bypass for `/dists/*`, `/skyctl.gpg`, `/skyctl.asc`, so a new index is seen at once). The apex and `www` of `skyctl.app` are **still grey** (DNS only, pointing at GitHub). The rules, in full:

  ```
  https://apt.skyctl.app/pool/main/*/skyctl_*-1_*.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/v${2}/skyctl_${2}-1_${3}.deb
  https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_*_all.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/sky-colour-${1}/skyctl-sky-colour_${1}_all.deb
  https://apt.skyctl.app/pool/main/*/skyctl-driver-*_*_*.deb  ->  https://github.com/skyctl-space/skyctl/releases/download/driver-${2}-${3}/skyctl-driver-${2}_${3}_${4}.deb
  ```

  The **driver rule is already live** (the driver packages are in ADR 0090; until a driver release exists it only matches a name that does not exist yet). `${n}` counts the `*` from the left, the first one in the path being 1. App tags are `v<ver>` and the package revision is always `-1`; colour and driver tags carry their own version and revision. Avoid `~` in a package version (GitHub rewrites some characters in asset names, so the redirect would no longer match): use dots.
- **Workflow**: `APT_PUBLISH=both` is set on `skyctl-space/skyctl` (the project site still serves the packages as before, the apt repository's own repository the signed files; the secret `APT_REPO_TOKEN` is stored); the workflow checks before publishing that every package of the index is a release asset.
- **DNS**: the `skyctl.app` records (A and AAAA for the apex, `www` and `apt`) exist; the Cloudflare import had made them orange and they were set grey where required. `skyctl.space` is a Cloudflare zone (name servers moved, grey), still serving the organisation site from GitHub.
- **Tests passed**: T1 (apt through a Cloudflare 302 then GitHub's 301) on amd64 and arm64, T1b, and the chained-redirect case (`APT_CHAIN=1`) in Debian 12, Ubuntu 22.04 and Ubuntu 24.04. Does apt follow chained redirects? Yes: up to 10 (`Acquire::http::MaxRedirects`), and it refuses only an https to http downgrade; three chained redirects were verified.
- Pull requests merged: the workflow switch (1010), the apt files in their own repository and the release-asset design (1015), the colour package (1019).

## Certificates: Cloudflare, not GitHub (owner's decision, 2026-12-22)

Both zones use SSL/TLS mode **Full (not strict)**. Visitors and apt get Cloudflare's own certificates for `skyctl.app`, `www`, `apt` and `skyctl.space`; the leg from Cloudflare to GitHub is encrypted but not authenticated (GitHub's certificate is not checked). What protects the packages is not the transport: the index is GPG-signed and every package's SHA-256 is in it. Consequences:

- **No waiting for a GitHub certificate.** The old rule "never turn `skyctl.app` orange before its certificate exists" is gone: it existed because a proxy in front of Pages needs GitHub's certificate valid in strict mode, and a `.app` name is HSTS-preloaded so a browser would show nothing without one. In Full mode Cloudflare answers with its own certificate at once; GitHub routes by the `Host` header. **Unverified until the flip: that GitHub serves a custom domain through the proxy before it has issued its certificate; B2 checks it, and if it fails the fallback is to wait for the certificate (B2 note).** So the gap shrinks to the custom-domain switch and its propagation, a few minutes.
- **GitHub's Enforce HTTPS** may stay on where its certificate exists and may be off where it does not; Cloudflare's "Always Use HTTPS" does the http to https redirect.
- The renewal worry (a 526 when GitHub's certificate expires behind the proxy) does not exist in Full mode; see the end of this page. The reminder for the `apt.skyctl.app` certificate (valid to 2027-03-22) is optional.

## What waits, in this order

The order is chosen so that **old apt lines have no gap** and only the website has one, of a few minutes. Draft or open pull requests: docs and this checklist, the site repository's `skyctl-space.github.io` pull request 3, skyview 81, landing source 1034.

### Step 1 and A: the Cloudflare part that changes nothing for visitors (about 15 minutes)

All of it can be done first, in one go with the prompt at the end of this page: `skyctl.app` is used by nobody yet, so turning it orange before GitHub knows it as a custom domain only means a 404 that nobody sees, and `skyctl.space` keeps serving the site through the proxy.

| # | Who | Step | Check |
|---|---|---|---|
| A0 | Owner | GitHub organisation, Settings, Pages: both domains **verified** (`skyctl.app` and `skyctl.space`; the `_github-pages-challenge-skyctl-space` TXT records), if not yet done: it stops anybody else from claiming either name. Namecheap: auto-renew on for `skyctl.space`, renewed to 2028 or later (it expires 2027-05-04) | the org page shows Verified; whois |
| A1 | Owner | **SSL/TLS mode Full** in both zones (`skyctl.app`: now strict, change it; `skyctl.space`: set it) | the setting reads Full |
| A2 | Owner | Zone `skyctl.app`: apex and `www` **orange**; "Always Use HTTPS" on | `dig +short A skyctl.app` shows Cloudflare addresses |
| A3 | Owner | Zone `skyctl.space`: apex and `www` **orange**; "Always Use HTTPS" on; and **only this one rule** first (Rules, Redirect Rules, custom filter expression, 302, query not preserved), the one for the old `skyctl.space` apt line: when `(http.host in {"skyctl.space" "www.skyctl.space"}) and (starts_with(http.request.uri.path, "/skyctl/dists/") or starts_with(http.request.uri.path, "/skyctl/pool/") or http.request.uri.path in {"/skyctl/skyctl.gpg" "/skyctl/skyctl.asc"})`, target dynamic `concat("https://apt.skyctl.app", substring(http.request.uri.path, 7))` (it drops the `/skyctl` prefix). Everything else goes through to GitHub, so the website is unchanged | `curl -sI https://skyctl.space/` 200 (the site); `curl -sI https://skyctl.space/skyctl/dists/stable/InRelease` 302 to `https://apt.skyctl.app/dists/stable/InRelease` |
| A4 | Owner | Zone `skyctl.app`: the rule for the boxes that still have the old github.io line (GitHub answers them with a 301 to `skyctl.app/skyctl/...`), 302, query not preserved: when `http.host eq "skyctl.app" and (starts_with(http.request.uri.path, "/skyctl/dists/") or starts_with(http.request.uri.path, "/skyctl/pool/") or http.request.uri.path in {"/skyctl/skyctl.gpg" "/skyctl/skyctl.asc"})`, target dynamic `concat("https://apt.skyctl.app", substring(http.request.uri.path, 7))`. The manual (`/skyctl/manual/`) is not matched | read back the rule |
| A5 | Agent | `scripts/test-apt-redirect.sh https://skyctl.space/skyctl` and `https://apt.skyctl.app` (amd64; arm64 too if time): every old `skyctl.space` line now ends in the release asset. **From here the skyctl.space apt line has no gap at all.** The owner tells what `cat /etc/apt/sources.list.d/skyctl.list` says on the Pi | PASS on Debian 12, Ubuntu 22.04, Ubuntu 24.04 |

### B. The flip (the gap: a few minutes; daytime, no session running)

| # | Who | Step | Check |
|---|---|---|---|
| B1 | Owner | Says go. **The organisation site's custom domain changes from `skyctl.space` to `skyctl.app`**: merge the site repository's pull request 3 (the agent does it; it carries the `CNAME` file and every address) or set it in Settings, Pages, Custom domain (GitHub then commits the same `CNAME`). The gap starts: `skyctl.space` now shows GitHub's 404 through the proxy | `gh api repos/skyctl-space/skyctl-space.github.io/pages` shows `cname: skyctl.app` |
| B2 | Agent | Poll `curl -sI https://skyctl.app/` until it answers 200 (a minute or two). **If it never does** (GitHub will not serve the custom domain before it has issued its certificate): wait for `https_certificate.state: approved` (minutes, GitHub says up to 24 hours), the same as in the old plan, then continue; the rollback below is available at any time. Then **Enforce HTTPS** on the org site if GitHub allows it (a Pages setting: the owner's go) | `skyctl.app` answers 200 with the new home page |
| B3 | Owner | Zone `skyctl.space`: add the **second rule**, 302, query preserved, ordered **after** the one of A3: when `http.host in {"skyctl.space" "www.skyctl.space"}`, target dynamic `concat("https://skyctl.app", http.request.uri.path)`. **The gap ends** | `curl -sI https://skyctl.space/install/` 302 to `https://skyctl.app/install/` |
| B4 | Agent | **T3**: the matrix below; `scripts/test-apt-redirect.sh` against `https://skyctl.space/skyctl`, `https://skyctl-space.github.io/skyctl`, `https://skyctl.app/skyctl` and `https://apt.skyctl.app`; every page of the site in Chrome and Safari on a phone and a desktop width; the Install page's commands; the manual; the skyview demo (its pack and wasm load); the Place step's location hop from a phone | all green |

### C. After the flip

| # | Who | Step |
|---|---|---|
| C1 | Agent | Merge, in this order, on the owner's go: this pull request (the docs and the checklist, for the manual's new lines), skyview 81 (three doc lines), landing source 1034 (`site.config.json`: the next rebuild must not bring the old address back). **Do not merge 1034 or 81 before B4 is green.** Then run the *Site* workflow so the manual and the index page carry the new addresses |
| C2 | Owner | Organisation profile: `blog` to `https://skyctl.app`. Search Console: add `skyctl.app` |
| C3 | Owner | **48 hours later**: change the redirect rules (both zones: A3, A4, B3 and the three package rules on `apt.skyctl.app`) from **302 to 301**; then Search Console, Change of address from the `skyctl.space` property |
| C4 | Agent | After the soak: `APT_PUBLISH=repo` (the project site stops serving the packages and the index: about 410 MB leave `skyctl-space/skyctl`'s site; never before the redirects have soaked, because until then a request that misses them would find nothing), run the *Site* workflow, run T3 again |
| C5 | Both | Keep the `skyctl.space` redirect at least 12 months, the domain registered at least two years. A later release may rewrite an exact old line on the boxes (not part of this change) |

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

## The prompt for the Cloudflare terminal (steps A1 to A4, all of them before B1)

```
Work on the Cloudflare zones skyctl.app and skyctl.space of this account. Change nothing else, and read each setting back after changing it. Stop and tell me if anything differs from what is written here.
1. SSL/TLS encryption mode: set Full (not strict) on skyctl.app and on skyctl.space. Read both back.
2. Zone skyctl.app: set the DNS records for the apex (A and AAAA) and www (CNAME) to proxied (orange). Leave the apt record as it is (already proxied). Turn on "Always Use HTTPS". Read the records back (name, type, content, proxied).
3. Zone skyctl.space: set the apex records and www to proxied. Turn on "Always Use HTTPS". Add ONE redirect rule (Single Redirect, custom filter expression, status 302, preserve query string off):
   name: old apt paths to apt.skyctl.app
   when: (http.host in {"skyctl.space" "www.skyctl.space"}) and (starts_with(http.request.uri.path, "/skyctl/dists/") or starts_with(http.request.uri.path, "/skyctl/pool/") or http.request.uri.path in {"/skyctl/skyctl.gpg" "/skyctl/skyctl.asc"})
   then (dynamic): concat("https://apt.skyctl.app", substring(http.request.uri.path, 7))
   Do NOT add the rule that redirects the rest of skyctl.space yet.
4. Zone skyctl.app: add ONE redirect rule (302, preserve query string off):
   name: old github.io apt line to apt.skyctl.app
   when: http.host eq "skyctl.app" and (starts_with(http.request.uri.path, "/skyctl/dists/") or starts_with(http.request.uri.path, "/skyctl/pool/") or http.request.uri.path in {"/skyctl/skyctl.gpg" "/skyctl/skyctl.asc"})
   then (dynamic): concat("https://apt.skyctl.app", substring(http.request.uri.path, 7))
   The existing three rules for apt.skyctl.app and the cache rule stay as they are.
5. Read back every rule of both zones (id, expression, target, status, order) and trace these URLs with the rules tracer, reporting the status and the Location of each: https://skyctl.space/ (no rule, passes to the origin), https://skyctl.space/skyctl/dists/stable/InRelease, https://skyctl.space/skyctl/pool/main/arm64/skyctl_0.30.0-1_arm64.deb, https://skyctl.app/skyctl/dists/stable/InRelease, https://skyctl.app/skyctl/manual/ (no rule), https://apt.skyctl.app/pool/main/arm64/skyctl_0.30.0-1_arm64.deb.
Rollback if I ask: delete the two rules added in steps 3 and 4, set the apex and www records of skyctl.app and skyctl.space back to DNS only (grey), SSL mode back to what it was (skyctl.app: Full (strict)).
```

The second step of the second Cloudflare round, after B1 and B2, is only: "Zone skyctl.space: add the Single Redirect rule (302, preserve query string on) named `everything else to skyctl.app`, when `http.host in {"skyctl.space" "www.skyctl.space"}`, then dynamic `concat("https://skyctl.app", http.request.uri.path)`, ordered after the one added before; read back and trace https://skyctl.space/install/."

## Tests and tools

- `scripts/test-apt-redirect.sh <apt base URL> [linux/amd64|linux/arm64]`: apt in clean Debian 12, Ubuntu 22.04 and Ubuntu 24.04 containers, the one-line and the deb822 source, `apt update`, `apt-cache policy`, the redirect chain of the package, and a download-only install. `APT_CHAIN=1` puts two redirecting servers in front of the address.
- Colima must be running for it; nothing is installed on this Mac.

## History: 2026-12-22

- T1b through a Cloudflare 302 then GitHub's 301 passed on amd64 and arm64 (a new proxied record answered 522 for about a minute while a rule reached the edges: wait before testing). `skyctl.space` moved to Cloudflare's name servers (the registry change took a few hours). The record import made every record orange; they were set grey.
- Records, the repository `skyctl-apt`, the secret `APT_REPO_TOKEN` and the Pages settings were created; `APT_PUBLISH=both` was set at about 11:20 local time; the package redirect rules, the cache rule and SSL Full (strict) followed and `apt.skyctl.app` was turned orange.
