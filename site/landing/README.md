# SkyCtl website (static)

Plain HTML, one CSS file, one small JavaScript file. No framework, no build step needed to deploy, nothing requested from any other site (fonts, images, scripts are all here), no cookies, no analytics.

**This folder is the source of the landing page** (the generator, the copy, the pictures' sources, the checks). The built site is NOT in this repository: it lives in `skyctl-space/skyctl-space.github.io`, whose root is the output of this build. To publish, build into a folder and copy its contents (not the folder itself) to the root of that repository. Everything is root-relative (`/solar/`, `/site.css`), so it works at any root with no `<base>`. The output has `.nojekyll`; the site repository's own `CNAME` (the live address) is not generated here: keep it there. (`site/location/` next to this folder is a separate page, not part of this build.)

## Rebuild

Needs Node 18+. Run everything from `site/landing/`. `SITE_OUT` (a path, absolute or relative to this folder) picks the output folder; with `--images` the same folder gets the pictures. `src/static/` (the fonts and their licence) is copied into the output as it is.

```sh
cd tools && npm ci && cd ..      # once: sharp (images), html-validate, axe-core
SITE_OUT=/some/folder ./build.sh  # pages (SITE_OUT is optional; the default is dist/ in this folder, which git ignores)
./build.sh                       # pages, CSS, JS, sitemap, robots: node only, runs offline
./build.sh --check-addresses     # fetches every address that depends on the migration and says which answer now
./build.sh --images              # also re-encodes the pictures (AVIF, WebP, JPEG) from src/img-src/ and redraws the share card
node tools/features-check.mjs    # every document and #anchor named in src/data/features.json exists in the project checkout (read-only)
```

* `site.config.json` holds every address in ONE place (`siteOrigin`, `projectBase`: the manual is `projectBase/manual/`, the apt repository is `aptBase` (its own host, `apt.skyctl.app`); `repo`; `builtOn` for the sitemap) and two switches: `showDeepSkyPlan` (false: the Deep sky page is only the coming-soon frame; true adds the list of what we want to build) and `released` (the wording about 0.25.0 on the move page).
* **`src/data/features.json` is the feature list** (one row per released feature: group, name, the benefit line, the technical hook, the documents that explain it, and `star` for the ones under "What sets SkyCtl apart"). The Features page, its counts and its group chips are generated from it. A `docs/...` path becomes a manual link, anything else a link to the code. Hand-written claims on the other pages point at a row with `feat('id')`: the build stops when the row is gone. It was derived on 2026-12-15 from the approved inventory (`docs/project/landing-outline-2026-12-15.md` in the project); the wording differs where the inventory had counts, model names or other programs' names. When a feature is released, add its row here.
* `src/build.mjs` is the generator: header, footer, every page and all the copy. `src/lib/art.mjs` holds the drawn illustrations (one line weight, the page's colours). `src/site.css`, `src/site.js`.
* **The mark is one file: `src/mark.svg`** (a placeholder). The build copies it to `dist/favicon.svg`, which the header, the footer and the tab icon use; `src/images.mjs` (`./build.sh --images`) makes `apple-touch-icon.png` from the same file, and `tools/og-card.mjs` puts it on the share card. To change the mark, replace that file, run `node tools/og-card.mjs` and then `./build.sh --images`. Keep it square and readable on dark and on light.
* Pictures: `src/img-src/` (the owner's photographs and screenshots of the app; the three practice screens and the Prominence view are captured in WebKit from the simulators with `tools/capture-app.mjs`: see the comment at its top; the status bar with its version number is cut off by `src/images.mjs`); `src/images.mjs` encodes them. The share card `src/img-src/og-card.png` is drawn by `tools/og-card.mjs` with the site's fonts: run it again when the headline, the mark or the Prominence view changes.
* Fonts: Newsreader (500), Hanken Grotesk (400, 500, 600) and JetBrains Mono (400, commands only), SIL OFL 1.1, Latin subset, in `dist/fonts/` with `OFL.txt` (linked from the footer).
* `REVIEW.md`: why the site was rewritten on 2026-12-14, what is placeholder, and what can go stale.

## Caching

The host lets a browser keep `site.css`, `site.js` and the pictures for hours, so the build writes every one of their addresses as `name?v=<hash of the file>` (`src/lib/version.mjs`). Build with `--images` in the same folder when you publish, then run `node tools/versions-check.mjs` (same `SITE_OUT`): it fails on an asset address with no hash, a stale hash or a missing file. The fonts keep plain addresses: a changed font gets a new file name.

## Pages

Home presents SkyCtl as open-source automation for astrophotography (the owner's positioning of 2026-12-15); the targets are cards below. Lists that change (models, versions, what was tested) live in the manual and are linked, never copied.

| Address | Page | Theme |
|---|---|---|
| `/` | Home: hero (automation, open, AI-friendly), why it is different (six), what it does today and where it is going (the five mode cards), one screen (two phone captures), is it for you, six technical facts, three things and a cable, install | dark |
| `/features/` | Every released feature from `src/data/features.json`: the starred ones first, then the groups in session order, then Coming. Group chips filter with a few lines of script and are jump links without it | dark |
| `/tinkerers/` | The architecture in one drawing, the API and its safety tags, the MCP server, the simulators, the hardware checklist | dark |
| `/how-it-works/` | A session in five drawn steps, then what runs on the box | dark |
| `/solar/` | The Sun: it holds the Sun (real capture), white light, hydrogen-alpha, eclipse | **day colours** (the only one) |
| `/moon/` | The Moon | dark, silver-blue |
| `/planetary/` | Planets | dark, gold |
| `/deep-sky/` | Coming, not available | dark, lavender |
| `/install/` | Install: Raspberry Pi, Linux computer, macOS, Windows (`#pi`, `#linux`, `#macos`, `#windows`; the visitor's system is preselected); try it without hardware | dark |
| `/hardware/` | What you need: kinds of gear, a link to the manual's list | dark |
| `/privacy/` | Privacy: what each product sends, to whom, and what stays on your own hardware; linked from the footer. Every claim was checked against the code when it was written: change the page in the same pull request as a product that starts sending something new, with a new date (`PRIV_UPDATED` in `src/build.mjs`) | dark |
| `/news.json` | Not a page: the opt-in news feed of the phone apps ([ADR 0104](../../docs/adr/0104-the-apps-opt-in-news-feed-is-one-static-file-on-skyctl-app.md)). Written from `src/data/news.json` by `src/news.mjs`, which checks every item (plain text, https links to skyctl.app, skyctl.space or github.com, newest first, at most 20) and stops the build on a bad one; the schema is at the top of `src/news.mjs`. **The owner curates it** (ADR 0104, point 4): a communication channel, not an advertisement or an automatic changelog. No item per release by default; an item is added only with the owner's explicit approval of its text (typically something critical, such as a security bug); no release script or agent adds one on its own. Remove old ones | - |
| `/404.html` | "RustFlare is now SkyCtl", migration and rollback commands; `noindex` | dark |

## The contact form (`/contact/`)

A plain form that sends the visitor's message to the maintainer through a form service; the maintainer's address is never in the page or the repository (the service keeps it, keyed by a public access key). No cookies, no tracking, no framework: `src/site.js` POSTs the fields as multipart FormData with `fetch` and says what happened in an `aria-live` region; without JavaScript the form is a normal POST to the same endpoint, which redirects to `/contact/sent/`. The page carries its own meta Content-Security-Policy that names the service host (`connect-src`, `form-action`), never a wildcard.

Config, `site.config.json`, key `contact`:

* `service`: `web3forms` (default) or `formspree`: picks the field names below.
* `endpoint`: the address the form posts to (Web3Forms: `https://api.web3forms.com/submit`; Formspree: your `https://formspree.io/f/<id>`).
* `accessKey`: Web3Forms only. A public identifier (it is meant to sit in the page); it is created by the owner for his own verified address. **Empty in the repository**: while it is empty (and for Web3Forms), the page shows a calm "not switched on yet, please open a GitHub issue" note instead of the form, and the build does not fail. `SITE_CONTACT_ACCESS_KEY` at build time overrides it, so the key can live in a repository variable (for example `vars.SITE_CONTACT_ACCESS_KEY`) passed to whatever job builds this folder, instead of in the file.

| | Web3Forms | Formspree |
|---|---|---|
| key field | `access_key` (hidden) | none (the id is in the endpoint) |
| honeypot | `botcheck` | `_gotcha` |
| subject | `subject` | `_subject` |
| reply-to | `email` | `email` |
| other fields | `name`, `message`, `topic`, `redirect` | `name`, `message`, `topic`, `_next` |

Another service: add a row to `FORM_SETS` in `src/build.mjs`. Check it with `SKYCTL_WEB_DIR=<web/ with @playwright/test> node tools/contact-check.mjs` (builds twice, mocks the service: empty key, success, failure, honeypot; `SHOTS=<folder>` saves screenshots).

## Checks

`npx html-validate -c ../.htmlvalidate.json ../dist/*.html ../dist/*/index.html` (from `tools/`), `node tools/links.mjs`, `node tools/versions-check.mjs`, `node tools/weights.mjs`, `node tools/contrast.mjs`, and `PLAYWRIGHT_BROWSERS_PATH=<dir> node tools/check.mjs` (WebKit: screenshots into `shots/`, axe-core at 390 and 1280, horizontal scroll at 320, 390 and 1280, third-party requests). Results of the last run are in `links.txt`, `weights.txt`, `contrast.txt`, `check-out.txt`; on 2026-12-14 after the rebuild from the approved outline: 0 validation errors, 0 link problems in 519 internal references, 0 axe violations at 390 and 1280 on all 11 pages, no horizontal scroll at 320, 390 and 1280, no external request, 30 to 48 KB of HTML + CSS + JS per page and 98 KB for the Features page, `features-check` 0 problems in 195 document references, and `./build.sh --check-addresses` found all 173 manual and repository addresses answering. WebKit sometimes hangs when it opens a page: run `check.mjs` again.

Placeholders and what can go stale: see `REVIEW.md`. The addresses under `repo` and `projectBase` exist only after the transfer and the first Site workflow run; the versions on `/404.html` come from the migration plan.

## DNS for skyctl.space (Namecheap) when the time comes

Nothing is done and nothing here may be done yet: the migration plan found `skyctl.space` serving someone else's page through dangling Netlify records. Remove those records first; the domain expires 2027-05-04 (turn on auto-renew).

From GitHub's documentation ("Managing a custom domain for your GitHub Pages site", fetched 2026-12-14):

* A records for the apex domain: `185.199.108.153`, `185.199.109.153`, `185.199.110.153`, `185.199.111.153`.
* Optional AAAA records: `2606:50c0:8000::153`, `2606:50c0:8001::153`, `2606:50c0:8002::153`, `2606:50c0:8003::153`.
* "Create a CNAME record for the www subdomain that points to your GitHub Pages default domain... Ensure that the CNAME record points directly to `<user>.github.io` or `<organization>.github.io`." So `www` -> `skyctl-space.github.io.`
* "We recommend verifying your custom domain prior to adding it to your repository" (the organization already did: TXT `_gh-skyctl-space-o`). "We strongly recommend that you do not use wildcard DNS records."
* For branch publishing, setting the domain "will create a commit that adds a CNAME file directly to the root of your source branch" (so do not add one by hand; with a custom Actions workflow no CNAME file is needed). HTTPS: "It can take up to 24 hours before this option is available", and "if you point your custom subdomain to your apex domain, you will encounter issues with enforcing HTTPS" (point `www` at `skyctl-space.github.io`, not at the apex).

Records to add in Namecheap, Advanced DNS (and delete any other A, AAAA or CNAME on `@` and `www`):

| Type | Host | Value |
|---|---|---|
| A | `@` | `185.199.108.153` |
| A | `@` | `185.199.109.153` |
| A | `@` | `185.199.110.153` |
| A | `@` | `185.199.111.153` |
| AAAA (optional) | `@` | `2606:50c0:8000::153`, `2606:50c0:8001::153`, `2606:50c0:8002::153`, `2606:50c0:8003::153` (one record each) |
| CNAME | `www` | `skyctl-space.github.io.` |
| TXT | `_gh-skyctl-space-o` | already there (organization verification): keep it |

Order of steps: (1) clean the old records and set auto-renew; (2) confirm the organization verification still shows verified; (3) add the A, AAAA and CNAME records; (4) in `skyctl-space/skyctl-space.github.io`, Settings, Pages, Custom domain: `skyctl.space`, Save, wait for "DNS check successful"; (5) tick **Enforce HTTPS** once it is offered (up to 24 hours); (6) in `site.config.json` set `siteOrigin` to `https://skyctl.space` and `projectBase` to `https://skyctl.space/skyctl`, run `./build.sh`, copy `dist/`, push (canonical, Open Graph, sitemap, the apt and manual addresses move together); (7) the project repository's Pages then answers at `skyctl.space/skyctl/` and GitHub redirects the old `skyctl-space.github.io/skyctl/` addresses; announce the new apt line.

## Deployment procedure (for the lead)

1. Create `skyctl-space/skyctl-space.github.io` (public, empty, no README).
2. `git clone` it, copy the contents of `dist/` into the clone (include `.nojekyll`; no CNAME), commit, push to `main`. (Optionally keep `src/`, `tools/` and this README in a separate repository: they are not needed to serve the site.)
3. Settings, Pages: Source "Deploy from a branch", branch `main`, folder `/ (root)`. Wait about a minute.
4. Check `https://skyctl-space.github.io/`: the home page, `/solar/` (day colours), `/deep-sky/`, `/sitemap.xml`, `/favicon.svg`, and a wrong address such as `/nothing/` (it must show the "RustFlare is now SkyCtl" page).
5. Run `node tools/links.mjs` again after the transfer, and open the external links listed in `links.txt`.

## Pictures

`src/img-src/` holds the sources (about 6 MB: two of the PNGs are 1.3 to 1.9 MB, the iPad screens). `./build.sh --images` writes AVIF, WebP and JPEG at several widths, the share card and the touch icon into `<output>/img/`. The app screens are captured with `tools/capture-app.mjs` (it needs a built `web/` of this repository: `SKYCTL_WEB_DIR` points elsewhere; the comment at its top says how), and `tools/redact-hero.mjs` blacks out anything that must not be public. `src/img-src/skymap-demo.jpg` is the published picture of the sky map demo: its original capture was lost, so the build re-encodes that one.

## What is in this folder and what is not

Checked in: `src/`, `tools/` (its `package.json` and lock, not `node_modules/`), `build.sh`, `site.config.json`, `.htmlvalidate.json`, this file and `REVIEW.md`. Not checked in (the build and the checks write them): `dist/`, `shots/`, `check-out.txt`, `links.txt`, `weights.txt`, `contrast.txt`. The result lines further down are from 2026-12-14 and describe a run on the earlier build.

<!-- rustflare-legacy:file (these notes name the old product where they describe the move page) -->
