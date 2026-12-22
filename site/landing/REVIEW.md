# Rebuild from the approved outline, 2026-12-15

Source: `docs/project/landing-outline-2026-12-15.md` in the project (130 features, 11 groups, 20 starred) and the owner's answers to its questions. After the build had started the owner changed the positioning of Home; that came last and wins where the two differ.

## The positioning of Home (owner, 2026-12-15)

Home is no longer about the Sun. It presents SkyCtl as **open-source software that automates an astrophotography session, and is AI-friendly**.

* Hero: "Automate your astrophotography." Under it: open-source software for a small computer at your telescope, it runs the whole session, use it from any phone, script it, or let an AI assistant lend a hand. Then six words (Connect, Aim, Track, Capture, Stack, Share). The hero picture is still the owner's solar photograph; its caption is the only place the hero names the Sun.
* Order: hero; why it is different; what it does today and where it is going (the mode cards); the whole observatory on one screen; is SkyCtl for you; built for people who care how it works; three things and a cable; install.
* "Starts with the Sun, the Moon and the planets. Deep sky is on the way." is said once, over the mode cards. No deep-sky feature is claimed anywhere.
* The six reasons, in this order: a session that finishes without you; open, and built to be scripted; AI-friendly, with the brakes on; raw data that stays yours; it stacks while you record and says which are good; it guides on the target itself. The first four are automation, openness, AI and data. The outline's Sun-specific reasons (the disc as guide star, cloud and totality, disc and prominences) are told in full on `/solar/` and on the Features page; on Home they are one target-neutral line, the sixth.
* The page title, the description, the share card (`og-image.jpg`) and the footer line carry the new message. "For tinkerers" is in the top navigation (Features, How it works, For tinkerers); "What you need" left the top bar and is linked from Home twice, from Install and from the footer.

## What was built

* **Features** (`/features/`, new): generated from `src/data/features.json`. The 20 starred features first as "What sets SkyCtl apart" (name, benefit, why it is different), then the 11 groups in session order with every feature: name, benefit line, technical hook in the quieter type, links to the manual pages and decisions. Counts on the page (130, 11, 20, per group) are computed by the build. "Coming" lists deep sky and the secure remote link, nothing else.
* **For tinkerers** (`/tinkerers/`, new): one drawing of the architecture, six design facts with their decision records, the API with its six safety tags and two `curl` lines, the MCP server (read and debug by default, the rest allowed by name), running it from source on the simulators, and the hardware checklist.
* **The Sun**: hero "The Sun, held for hours"; "It holds the Sun, not a star" with a real capture of the outline on a Sun larger than the frame; white light; hydrogen-alpha with the two-exposure pair; "Ready for an eclipse"; what you need. Nothing about any particular eclipse year.
* **Moon** and **Planets**: three benefits each, then "Lost? Ask the stars" (Moon) and "Sharp before you record" (Planets).
* **How it works**: each step gained one line that links a starred feature; new section "What runs on the box" with the one drawing.
* **What you need**, **Install**: the accessories line, the simulators line, and a "Try it without hardware" block (the three lines from the project README).
* **Footer**: ONE sentence about features that have run only on the simulators, linking the manual's hardware checklist. No per-feature marks anywhere.
* **Screens**: three fresh captures from the simulators (phone Track on a Sun larger than the frame, phone Record, the same Track on a wide screen), in the app's daylight theme. The status bar is cut off because the only server binary available said 0.24.0 (see below).

## Rules followed

* No competitor is named. Categories only ("a deep-sky suite or a desktop capture program"); the tools SkyCtl works with are named (AutoStakkert, Siril, PIPP).
* No count is hand-written. The inventory's "about 160 routes", "59 decisions", "eleven tours and sixty terms", "about 320 browser runs" and "four makers" were reworded in the data file; mount, focuser and computer model names became maker names. Product behaviour that the manual documents stays as a number in the hooks (for example "about 3 seconds", "up to 60 times the speed", "over 15 arcseconds"), each beside its manual link.
* Dead reckoning is "for minutes" (the manual says 15 in one place and 45 in another).
* Only what is released in 0.25.0 is in the feature list.

## What the outline asked for and is not there

* **The Files grid with grades** as a third real picture on the Features page: it needs real stacks; not captured.
* **A real screenshot on Saturn and a Moon profile capture** for the Planets and Moon pages: the manual's are from the old look; not captured. Those pages keep the single Saturn frame and the drawn Moon.
* **Group icons** on the Features page (the app's tab icons): left out to keep the page lean.
* **Maker names and install commands read from the manual at build time**: still hand-written in `build.mjs` (see the table below). Only the feature list is data.
* **The feature data file in the project repository** (`docs/site/features.json`, reviewed with each feature's pull request): it lives in this site repository for now, because the project checkout is read-only for this work. `tools/features-check.mjs` checks it against a checkout (0 problems in 195 references on 2026-12-14).
* **Captures at 0.25.0**: no 0.25.0 server binary existed locally and building one would have touched the project checkout. The captures come from the 0.24.0 build that already carries the SkyCtl name and look; the version text is cropped out.

## Claims to check before publishing

* "Let an AI assistant lend a hand" and "AI-friendly": true as built (the OpenAPI description, the tags, the MCP server). The manual says the MCP server was tested against a mock box, not a real one; the footer sentence covers it, the page does not say it.
* "The mount flips at the meridian, finds the target again and goes home at the end": the flip has one real run, the home at the end is real, the power-off is not claimed.
* "It guides on the target itself ... the Sun, the Moon or a planet" is implied by the sixth reason; planet guiding has one real session, the Moon none.
* "Lost? Ask the stars" (Moon): plate solving is released; its first real sky did not solve (the inventory's note). Covered by the footer sentence only.
* The tag list (read, debug, settings, session, moves, destructive) is from the manual's Agents page and `api-routes.json`; the project's AGENTS.md still says "control" for two of them.

## The design skill

Run as an extension of the existing look (typefaces, dark palette, per-mode accents, the drawings): Home and the mode pages in its Persuade mode, Features as a Read page. Its product interview could not be held from here; the outline and the owner's messages stood in. Its detector's remaining remarks are about things kept on purpose: the drawn illustrations (placeholders until photographs exist) and the cream day colours of the Sun page.

---

# Review and rewrite, 2026-12-14

The owner's verdict on the first build: "it looks like made with AI and a bunch of disclaimers, it's marketing, not a paper."

## What was wrong (read as a stranger with a telescope)

1. The headline was a triplet ("Point it. Hold it. Keep every frame.") and the three promises under it were "X, not Y" slogans.
2. The first screen already apologised: "a young project with a handful of users", "says exactly what has been tried".
3. Every mode card carried a test state ("simulated only; no real Moon session yet") before saying why you would want the mode.
4. Words nobody outside the project knows sat in headings and first paragraphs: limb, SER, FITS, debayer, profile, API, engine, lease.
5. "How it works" was boxes and arrows with labels like "one engine owns the hardware", plus a legend for solid and dashed boxes.
6. The home page had ten sections, among them a safety rule list for code reviewers and a "built / not built" ledger.
7. Hardware was four tables of models with a "what was actually done" column: a checklist, and stale within weeks.
8. Mode pages were feature tables with five kinds of state mark and a "what it does not do" section.
9. Captions carried versions, dates, issue numbers and "the screen still says RustFlare".
10. The footer was five paragraphs of fine print (security, cookies, ephemerides, translations with issue numbers).

## What changed

* **Home** now says, in order: what it is (one sentence, one photo); the five modes as picture cards with one line each; "Is SkyCtl for you?" (four "if you" lines and who it is not for yet); why people use it (four reasons beside the real screen on a phone); how it fits together (telescope, small computer, phone, picture: three drawings and the owner's photo); install.
* **How it works** is five drawn steps with one sentence each. The five technical diagrams are gone (the manual has the architecture).
* **What you need** (`/hardware/`) is six drawn silhouettes with one line each and ONE link to the manual's hardware page. No models, no versions, no test states.
* **Mode pages**: one picture, three benefits, what you need, one call to action. Solar keeps the day colours and covers white light and hydrogen-alpha.
* **Deep sky** is still the coming-soon frame; `showDeepSkyPlan` and `released` work as before.
* **Install** keeps the commands, loses the caveats; the manual has the long version.
* **Footer**: licence, the camera library acknowledgements (no version numbers, a link to NOTICE.md), the language note. Nothing else.
* **The mark** is one file, `src/mark.svg` (see README).
* The old screenshots that showed the name RustFlare are removed. One new real screenshot (the Track screen on a phone, the simulated Sun, captured in WebKit) replaces them.
* Kept on purpose: the typefaces, the dark palette and the per-mode accents. The complaint was about the words and the boxes.
* Kept honest in one line each: "Never point a telescope at the Sun without [a filter]" (Solar), "Moon mode is younger than the Sun modes" (Moon), "says which ones have been tried on a real telescope" (the link to the manual).

Decided without asking: maker names (ZWO, Player One, ToupTek, QHY, iOptron, Sky-Watcher, OnStep) stay on the hardware page as one sentence per kind, because "does it work with my camera" is the first question; models do not. The design skill's product interview was not run (no way to ask from here): the brief and the product docs stood in for it.

## Still placeholder

* The white-light Sun, the Moon and the galaxy on the mode cards and pages are drawings. Replace the first two with the owner's photographs when they exist.
* The three app captures show the simulator's grey practice Sun (the captions say so). Captures from a real session would sell better.
* The eclipse picture on `/solar/` and the drawings beside the six reasons on Home are drawings.
* Saturn is one small frame (360 px); a stacked picture would be better.
* Every address under `repo` and `projectBase` (they answer after the transfer).

## What can go stale, and where it comes from

| On the site | Where | Source of truth |
|---|---|---|
| Maker names for cameras and mounts; "focusers, filter wheels, rotators and flat covers" | `/hardware/`, footer | `docs/reference/hardware.md` |
| Go to targets named (Sun, Moon, Mars, Jupiter, Saturn) | `/planetary/`, home card | `docs/guide/aim.md` |
| The three apt lines and the two setup commands | `/install/` | `docs/guide/install.md`, `linux-computer.md` |
| `skyctl-diag`, port 8080, "starts without a password" | `/install/` | `docs/guide/sending-diagnostics.md`, `phone-setup.md` |
| "English, Spanish and French", "machine translations" | footer | `docs/project/translating.md` |
| The three app captures (the interface changes) | home, `/solar/`, `/features/` | recapture with `tools/capture-app.mjs` |
| Every row of the feature list | `/features/`, and the claims that point at it | `src/data/features.json`; `node tools/features-check.mjs` |
| The safety tags, the `curl` and MCP lines, the three build-from-source lines | `/tinkerers/`, `/install/` | `docs/reference/agents.md`, the project README |
| "about 3 seconds", "up to 60 times the speed", "100 frames every 30 seconds", "up to six exposures" | `/solar/`, `/moon/` | `docs/reference/eclipse-accuracy.md`, `docs/guide/more.md`, `docs/guide/record.md` |
| Versions 0.24.0, 0.25.0, 0.27 and the migration commands | `/404.html` only | `docs/guide/updating.md`; delete the page's body when nobody runs RustFlare |
| "Deep sky is coming" | `/deep-sky/`, home card | the owner's plan; flip `showDeepSkyPlan` |
| Manual addresses (`reference/hardware/`, `guide/install/`, `guide/getting-started/`) | links | `mkdocs.yml` nav; `./build.sh --check-addresses` |
| `builtOn` | sitemap | `site.config.json` |

<!-- rustflare-legacy:file (these notes name the old product where they describe the move page) -->
