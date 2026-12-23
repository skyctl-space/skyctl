# 0072. The sky's data pack and its small pool

- Status: Accepted (built; the sky pack and the sky pool are on main)
- Date: 2026-12-16
- Related: [0043](0043-bundle-zwo-sdk-libraries.md) (the bundled-files pattern: manifest, fetch script, CI cache), [0053](0053-translate-the-interface-by-key-and-let-the-server-send-keys.md) (the server sends keys), [0070](0070-go-to-a-coordinate-the-server-is-the-authority.md) (R1, R7, T1: the server resolves ids, the catalogue outranks a copy, text is cleaned), [0068](0068-the-engine-is-split-by-moves-first.md); issues #653 (the sky routes), #655 (the pool), #657 (the pin)

## Context

The sky (search, an object card, "tonight") needs two things the box did not have: a catalogue of objects and star names, and a place to do its maths. Both
can hurt the product. A data file replaced on the way to the box is data a person trusts when pointing a telescope. And sky maths that run where the
frames run (the engine thread) or on tokio's blocking pool (hundreds of threads) let fifty tabs, or one script, start fifty passes over fourteen thousand
objects while a recording is on a Raspberry Pi 5 with four cores: "Raw data is the product."

The data is skyview's pack (format 1, `docs/pack-format.md` of the skyview repository), built by skyview's own CI from OpenNGC (CC BY-SA 4.0), the IAU
star names (CC BY), Hipparcos and Tycho-2 (CC BY-NC 3.0 IGO) and the constellation figures (BSD-3-Clause). The code is MIT; the data keeps its licences,
each in its own file with its licence text.

## Decision

1. **The pack is pinned by sha256 in this repository.** `vendor/sky-pack-manifest.json` lists the pack version, the base URL and, for every file the
   server reads (and the pack's own `manifest.json`), its path, size and sha256. `scripts/fetch-sky-pack.sh` downloads into `vendor/.cache/sky-pack/<version>/`,
   verifies every size and hash, never keeps a file that does not match (exit 1) and says "cannot be reached" separately (exit 3). It caches like
   `scripts/fetch-vendor-sdks.sh` (CI caches the folder by the manifest's hash; `SKYCTL_SKY_PACK_SRC` takes a local folder). A change of the manifest is a pin
   bump: a pull request that names the skyview commit, as for the SDK libraries. At first only what the server reads was pinned; with the map (I6) every file the
   pack's own manifest lists is pinned (the constellation lines, which the map cannot start without, and the all-sky pictures; about 15 MB in all), and
   the fetch script refuses a pack that lists a file the manifest does not. The star files and the DSS2 picture file are for non-commercial use (NOTICE.md).
   The files are fetched from the pack archive of a skyview release (`release`, `base_url` and `archive` in the manifest, the archive pinned too), not from the
   demo site: a deploy of the site must not be able to break this package's build (2026-12-17).
2. **The package carries it.** `scripts/build-deb.sh` stages the folder and the `.deb` installs it in `/opt/skyctl/sky/pack/` with the licence texts. A pull
   request may build without it when its source cannot be reached (`SKYCTL_SKY_PACK_OPTIONAL`, set by CI for pull requests only, and the package then holds a
   `NOT-BUNDLED.txt`); main and tags must have it. The install test in clean containers checks that the installed app finds M 31.
3. **The pack is read on arrival, never trusted.** The reader (`skyctl_sky::pack`) checks the manifest's rules (format, a version it knows, safe paths, no
   duplicate, 1 MiB), the size and sha256 of every file before it parses it, every count against the bytes that remain before it allocates, drops what has
   no name, and cleans every name with `clean_text` (ADR 0070, T1). A bad file is an `Err`, and a test feeds it every truncation and every flipped byte.
4. **The box works without the pack.** The routes that need the catalogue answer `503` with `error.sky.no_data` (or `data_damaged`) and the state of the
   pack; the visibility of a point and the setup need no pack and answer. A pack that appears later is found within 10 seconds.
5. **The sky has a pool of its own.** Two threads at nice 10 and a queue of eight; a full queue is `429` with `Retry-After`. No sky maths on the engine
   thread, on tokio's workers or on its blocking pool. Inputs are bounded (a query of 64 characters, a limit of 200, finite values in range, a time within a
   century), a point is rounded before it is worked out, and the cache is an LRU of 512 answers keyed by the rounded values, so a loop cannot make it grow.
   A panic in the maths is a failed answer and the thread lives on.
6. **While a recording runs the sky answers from its cache only.** An answer worked out before is served whatever its age (the sky does not change in a
   way a page can see in minutes); a request that would need new work is refused with `503` and its reason (the rule of the index installer and the tile
   fetch). This also holds for a search: a person planning the next target during a recording sees what they asked for before, and a new question waits for
   the recording to end. `GET /api/sky/setup` does no sky maths and always answers.
7. **The engine does not know the sky.** A test fails when a file under `crates/server/src/engine` names the sky crate, its pool or its catalogue. The
   coordinate Go to (milestone I2) is the one place that will need the apparent place of a coordinate, one precession; it is added to that test by name, with
   its file, when it exists.
8. **An id is the pack's primary designation.** `dso:NGC 224` is the Andromeda Galaxy (OpenNGC's primary and skyview's host id); `dso:M 31`, `dso:m31` and any
   other name that is exactly one object's find it, and the answer says which id to keep. `user:<uuid>` is reserved for the person's own objects (milestone I7)
   and is refused here without touching a file.

## Alternatives considered

- **Sky maths on tokio's blocking pool.** Rejected: hundreds of threads; fifty requests become fifty passes (issue #655).
- **Refuse everything during a recording.** Rejected: an answer already worked out costs a map lookup and is the most useful thing to show then.
- **Compute during a recording at a lower priority.** Rejected for now: the rule is simple, matches the other background jobs and can be relaxed later (a
  search is cheap) with a measurement from a real Pi, which this pull request does not have.
- **Ship the whole pack (2.6 MB stars, 5 MB pictures) pinned now.** Rejected: the server reads 2.5 MB of it; the rest is pinned when the page that draws it exists
  (I5, I6), so each pin has a reader and a test.
- **Pin the pack by a URL on the demo's pages.** What is done today, because skyview has published no release asset for the built pack yet: the sha256 is the
  control, not the address. When skyview publishes a release with the pack, `base_url` moves there and nothing else changes.

## Consequences

- Easier: the first sky page needs no data work; a damaged or replaced file is refused, and the box says so; fifty tabs cannot slow a recording.
- Harder: a pack bump is a reviewed pull request; the package is 2.5 MB larger; CI fetches the pack (cached).
- To watch: the pool's size and the refusal rate on a real Pi 5 (the numbers here are from a laptop, simulators only); the cache-only rule if a person wants to
  search during a recording; the pack's licences shown in About (milestone I5).
- Not measured: anything on real hardware. The 50-client test runs the simulated camera and the recorder on a laptop.

## Addendum, 2026-12-22: only a high-rate video recording holds the sky

Decision 6 refused new sky work during any capture, so two-minute darks and light frames stopped the search. The owner: "Disabling searching on
deepsky to protect the recordings doesn't make sense, those are long exposures, not high fps videos." The rule now applies only to a **high-rate
video recording**: `capture.state` is `sequence` or `bursts`, no plan run is going, the camera is not in Still mode (`manual_exposure` false) and
its exposure is under 1 s. Not held: a single frame, darks and flats, a plan run, a Still-mode recording, exposures of 1 s or more. The profile
plays no part. A camera that dropped during a recording leaves it held (its exposure is not known). The server decides in `skyapi::recording`;
the page repeats the rule in `web/src/sky/held.ts` for its chip and note. It covers everything that runs in the sky's pool (search, card,
tonight, nights, plan check, list rows, import, export). "While a recording runs" above and in the route texts reads as this rule.

