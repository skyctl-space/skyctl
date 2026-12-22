# Cutover to skyctl.app and apt.skyctl.app: the steps in order

Decided 2026-12-22 ([ADR 0088](../adr/0088-the-site-and-the-apt-repository-live-at-skyctl-app.md)). **Not scheduled**: after the flip day, in daytime, with no session running. Everything below the line "Owner" is done in Cloudflare, Namecheap or the GitHub settings by the owner; "Agent" steps are `gh` and pull requests, done only on the owner's go. The owner is told before the repository `skyctl-apt` is created.

Prepared in draft pull requests (do not merge before their step): the docs of this repository, the site repository `skyctl-space.github.io` (every address, the `CNAME` file) and `skyview` (three doc lines).

## Before the day (nothing visible changes)

| # | Who | Step | Check |
|---|---|---|---|
| 0.1 | Owner | GitHub organisation, Settings, Pages: **add a verified domain** for `skyctl.app` and for `skyctl.space`. Put the `_github-pages-challenge-skyctl-space` TXT records in Cloudflare (`skyctl.app`) and Namecheap (`skyctl.space`, until step 0.3). This stops another account from claiming either name for its own Pages site | `dig TXT _github-pages-challenge-skyctl-space.skyctl.app`; both domains show Verified |
| 0.2 | Owner | Namecheap: turn on auto-renew for `skyctl.space` and renew to 2028 or later (it expires 2027-05-04) | whois |
| 0.3 | Owner | Add `skyctl.space` as a zone in Cloudflare and copy **every record grey-cloud (DNS only)**: the four `A` (add the missing `185.199.111.153`), the four `AAAA`, the `www` CNAME, both TXT records, the new challenge record. The MX and SPF records of the old email forwarding can be dropped (no `@skyctl.space` address is in use). Then change the name servers at Namecheap to the two Cloudflare names | the zone is Active; `dig NS skyctl.space` shows Cloudflare; the site and the apt repository answer exactly as before |
| 0.4 | Agent | Open and keep as **draft**: the three pull requests above | CI green |
| 0.5 | Owner + agent | **Test T1**, apt through a redirect, before anything moves. Owner: in the `skyctl.app` zone add a proxied `AAAA apt-test 100::` and a Single Redirect rule `apt-test.skyctl.app/*` to `https://skyctl-space.github.io/skyctl` + the path, status 302 (then repeat with 301 and 308). Agent: `scripts/test-apt-redirect.sh https://apt-test.skyctl.app` (amd64) and with `linux/arm64`. Owner deletes the record and the rule afterwards | PASS on Debian 12, Ubuntu 22.04 and Ubuntu 24.04, one-line and deb822; the log is kept |
| 0.5b | Owner + agent | **Test T1b, the old path (a double redirect), on a temporary host.** Owner: keep the `apt-test` record of 0.5 and give its rule the shape of the real one: path starts with `/skyctl/dists/` or `/skyctl/pool/`, or is `/skyctl/skyctl.gpg`, then target `concat("https://skyctl-space.github.io/skyctl", substring(http.request.uri.path, 7))` (the real rule's target is apt.skyctl.app; apt.skyctl.app does not exist yet, so the test target is the current address, which itself answers a 301). Agent: `scripts/test-apt-redirect.sh https://apt-test.skyctl.app/skyctl` (Cloudflare, then GitHub, then the file). Owner deletes the record and the rule afterwards | PASS on the three distributions |
| 0.5c | Agent | **Chained redirects with no Cloudflare at all**, local: `APT_CHAIN=1 scripts/test-apt-redirect.sh https://skyctl-space.github.io/skyctl` (two redirecting servers inside the container, then GitHub's own 301 to skyctl.space: three chained redirects) | PASS (done 2026-12-22 on amd64, see below) |
| 0.6 | Owner | Tell the agent what `cat /etc/apt/sources.list.d/skyctl.list` says on the Pi | |

`scripts/test-apt-redirect.sh https://skyctl-space.github.io/skyctl` can be run at any time: that address already answers with a 301 today.

**Does apt follow two chained redirects? Yes.** apt's http and https methods follow 301, 302, 303, 307 and 308 up to a limit of 10 redirects (`Acquire::http::MaxRedirects`, default 10), and refuse only an https to http downgrade. Verified 2026-12-22 on amd64 in clean Debian 12, Ubuntu 22.04 and Ubuntu 24.04 containers, with the one-line and the deb822 source: `apt update`, the candidate version (0.30.0-1) and a download-only install of the .deb all pass through three chained redirects (a local `http://127.0.0.1:8081` 301 to a second local server, 301 to `skyctl-space.github.io/skyctl`, which answers 301 to `skyctl.space/skyctl`). The real chain after the cutover (github.io 301, skyctl.app 301/302, apt.skyctl.app) is two hops: inside the limit. T3 repeats it live in step 7.

## The day

Order matters: the gap (the old name 404, the new name without a certificate) starts at step 4 and ends at step 6. Never turn `skyctl.app` orange before its certificate exists: the proxy would hide the DNS check that GitHub makes for it.

| # | Who | Step | Check |
|---|---|---|---|
| 1 | Owner | Tell the agent. The agent creates the repository **`skyctl-space/skyctl-apt`** (public, empty, default branch `main`) and a fine-grained token with *Contents: write* on that one repository only; the owner stores it as the secret `APT_REPO_TOKEN` of `skyctl-space/skyctl` (never in chat, never in a file) | the repository exists; the secret is listed |
| 2 | Agent | Set the repository variable `APT_PUBLISH=both` on `skyctl-space/skyctl` and run the *Site* workflow once by hand. Settings of `skyctl-apt`: Pages, source: branch `main`, root (custom domain `apt.skyctl.app`, Enforce HTTPS when offered) | `skyctl-apt` holds `dists/`, `pool/`, `skyctl.gpg`, `CNAME` |
| 3 | Owner | Cloudflare `skyctl.app`, **grey-cloud (DNS only) for now; it is turned orange only in step 6a**: `A @` x 4 (185.199.108.153, .109.153, .110.153, .111.153), `AAAA @` x 4 (2606:50c0:8000::153 to 8003::153), `CNAME www` to `skyctl-space.github.io.`, `CNAME apt` to `skyctl-space.github.io.`. If a CAA record exists it must allow `letsencrypt.org` | `dig +short A skyctl.app`, `dig +short CNAME apt.skyctl.app` |
| 4 | Agent | Merge the **site pull request** (its `CNAME` file reads `skyctl.app`, every address is `skyctl.app`). **The gap starts here**: `skyctl.space` now answers GitHub's 404 | `gh api repos/skyctl-space/skyctl-space.github.io/pages` shows `cname: skyctl.app` |
| 5 | Agent | Wait for GitHub's certificates (`https_certificate.state: approved`) for `skyctl.app` and `apt.skyctl.app` (a few minutes, up to 24 hours; `.app` names are HSTS-preloaded, so browsers show nothing until the certificate exists). Then enforce HTTPS on both Pages sites | `curl -vI https://skyctl.app` and `https://apt.skyctl.app/dists/stable/InRelease` show a valid certificate |
| 6a | Owner | **Only now** that GitHub has issued the certificate for `skyctl.app` (step 5) and Enforce HTTPS is on: in Cloudflare set SSL/TLS mode to **Full (strict)** first, then turn the `skyctl.app` apex and `www` records **orange (proxied)**. `apt.skyctl.app` stays **grey** (it is the destination). Then add the redirect rule of the section "The rule on `skyctl.app`" with status **302** | `curl -sI https://skyctl.app/skyctl/manual/` still 200 (not matched); `curl -sI https://skyctl.app/skyctl/dists/stable/InRelease` 302 to `https://apt.skyctl.app/dists/stable/InRelease` |
| 6 | Owner | Cloudflare `skyctl.space`: switch the apex and `www` to **proxied**, "Always Use HTTPS" on, and add the two Single Redirect rules below, status **302**. **The gap ends** | the curl matrix below |
| 7 | Agent | Run **T3**: the matrix below, `scripts/test-apt-redirect.sh` against all four lines (`https://skyctl.space/skyctl`, `https://skyctl-space.github.io/skyctl`, `https://skyctl.app/skyctl`, `https://apt.skyctl.app`), every page of the site in Chrome and Safari on a phone and a desktop width, the Install page's copy buttons, `/skyctl/manual/`, the demo at `/skyview/` (its pack and wasm load), and the Place step's location hop from a phone | all green |
| 8 | Agent | Merge the **docs pull request** (this repository) and the **skyview** one; run the *Site* workflow so the manual and the index page say the new addresses. Keep `APT_PUBLISH=both` | the Site workflow is green |
| 9 | Owner | The organisation profile's `blog` field to `https://skyctl.app`. Search Console: add `skyctl.app` | |

### The two redirect rules on `skyctl.space` (and `www.skyctl.space`)

1. Path starts with `/skyctl/dists/`, `/skyctl/pool/` or is `/skyctl/skyctl.gpg` or `/skyctl/skyctl.asc`: dynamic target `concat("https://apt.skyctl.app", substring(http.request.uri.path, 7))` (drops the `/skyctl` prefix), query not kept.
2. Everything else: dynamic target `concat("https://skyctl.app", http.request.uri.path)`, query kept.

### The rule on `skyctl.app` (for the boxes with the github.io line)

Single Redirect, applies to host `skyctl.app` only. When incoming requests match: `starts_with(http.request.uri.path, "/skyctl/dists/") or starts_with(http.request.uri.path, "/skyctl/pool/") or http.request.uri.path in {"/skyctl/skyctl.gpg" "/skyctl/skyctl.asc"}`. Then: dynamic target `concat("https://apt.skyctl.app", substring(http.request.uri.path, 7))` (drops `/skyctl`), query not kept, status **302** for 48 hours, then **301**. These four are every path of the real repository layout that apt and the install commands use (`dists/stable/{InRelease,Release,Release.gpg,main/binary-*/Packages*}`, `pool/main/<arch>/*.deb`, `skyctl.gpg`, `skyctl.asc`). `/skyctl/manual/` and `/skyctl/location/` do not match and stay on the site.

### If GitHub's certificate renewal fails behind the proxy

GitHub renews the `skyctl.app` certificate by itself. If the Pages settings ever show the certificate as expired or failing: set the `skyctl.app` records grey (DNS only) again, wait for GitHub to renew (Pages settings, remove and re-enter the custom domain if it does not), check `curl -vI https://skyctl.app`, then orange again. While grey, the old github.io line breaks (the redirect rule does not run) but the skyctl.space line and every new box keep working, so do it quickly. Do not leave the apex orange with SSL mode Flexible.

### The curl matrix after step 6a

```
https://skyctl.app/                                   200
https://www.skyctl.app/                               301 to https://skyctl.app/
http://skyctl.app/                                    301 to https
https://apt.skyctl.app/dists/stable/InRelease         200
https://apt.skyctl.app/skyctl.gpg                     200
https://skyctl.app/skyctl/manual/                     200
https://skyctl.app/skyview/                           200
https://skyctl.app/skyctl/dists/stable/InRelease      302/301 to https://apt.skyctl.app/dists/stable/InRelease
https://skyctl.app/skyctl/pool/main/arm64/<deb>       302/301 to https://apt.skyctl.app/pool/main/arm64/<deb>
https://skyctl.app/skyctl/skyctl.gpg                  302/301 to https://apt.skyctl.app/skyctl.gpg
https://skyctl-space.github.io/skyctl/manual/         301 to https://skyctl.app/skyctl/manual/
https://skyctl-space.github.io/skyctl/dists/stable/InRelease   301 to skyctl.app/skyctl/..., then 302/301 to apt.skyctl.app
https://skyctl.space/skyctl/dists/stable/InRelease    302 to https://apt.skyctl.app/dists/stable/InRelease
https://skyctl.space/skyctl/pool/main/arm64/<deb>     302 to https://apt.skyctl.app/pool/main/arm64/<deb>
https://www.skyctl.space/install/                     302 to https://skyctl.app/install/
```

## After the day

- 48 hours later (owner): change the rules from 302 to **301**; then Search Console, Change of address from the `skyctl.space` property.
- Keep the `skyctl.space` redirect at least 12 months and the domain registered at least two years.
- **`APT_PUBLISH`: `both` on the day only.** When the matrix is green (the redirect on `skyctl.app` verified with T3), set `APT_PUBLISH=repo` and run the Site workflow: the project site stops serving the apt files. The old `dists/` and `pool/` leave the site's `/skyctl/` folder with that deploy, so do it only after the redirect has soaked (48 hours with the 302, and the switch to 301 done), never before: until then a request that misses the redirect would find nothing.
- Pages size: on the day the apt files are about 410 MB in each of the two sites (limit 1 GB per site, so the two copies are fine for now); after `repo` only `skyctl-apt` holds them and it grows with every release, so prune old packages from `pool/` before it nears 1 GB.
- Not part of this change: the later release that rewrites an exact old `skyctl.list` line, and the `packaging/preinst` link (pull request 986 fixes its path; point it at `https://skyctl.app/skyctl/manual/guide/updating/` afterwards).

## Rollback

- **Before step 6** (gap open): revert the site pull request, or `gh api -X PUT repos/skyctl-space/skyctl-space.github.io/pages -f cname=skyctl.space`; GitHub serves `skyctl.space` again (its certificate is still valid). The `skyctl.app` records may stay.
- **After step 6**: disable the redirect rules, set `skyctl.space` apex and `www` back to grey-cloud (the GitHub addresses are still in the records), and put the organisation site's domain back to `skyctl.space`. Revert the docs pull request if merged. The 302 is not cached by browsers; that is why the first 48 hours use it.
- **Rollback of the `skyctl.app` proxy**: records grey again (the redirect rule then does not run: put `APT_PUBLISH=both` back first if the apt files were already removed from the project site).
- **After the 301**: a rollback needs the reverse redirect (`skyctl.app` to `skyctl.space`) in Cloudflare.
- `APT_PUBLISH=pages` returns the workflow to today's behaviour at any time.
