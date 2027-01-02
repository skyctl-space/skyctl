# Testing: the layers, what runs where, and the gaps

A map of every kind of test in this repository: what each protects, how many there are, how long it takes, where it runs (pull request, main, nightly, release, never) and on which platforms. The rules for writing a test (wait for conditions, own your state, take turns for the CPU, quarantine) are in the [development guide](development.md#flaky-tests-the-rules); this page does not repeat them, it points at them. The CI tiers and the merge queue are in [CI tiers](development.md#ci-tiers-and-the-merge-queue).

Numbers are from main at the end of December 2026: test counts from the source, times from the CI runs of 2026-12-31 (a full run on a push to main, a fast-gate pull request and the nightly run) and from a run on an Apple-silicon Mac. They drift; the commands to measure them again are at the end.

## The layers

| # | Layer | What it protects | Size | Time | Runs |
|---|---|---|---|---|---|
| 1 | Rust unit tests, device and library crates (`crates/*` but the server) | protocols against mock serial ports (ZWO, iOptron, OnStep, Sky-Watcher, Celestron, focusers, wheels), the trackers and the guider against synthetic frames and a closed-loop model, the stacker, SER/FITS writing, the ring buffer, the sky catalogue, access control, the Wi-Fi and update helpers | about 1,100 tests | one job, 8 to 10 min (compile about 2 min; the stacker's `tests/live.rs` alone 2.5 min, unoptimised) | every pull request that touches Rust, main, nightly |
| 2 | Vendor drivers against fake SDK libraries (`crates/camera/tests/*_fake_library.rs`, the `#[cfg(feature = ...)]` tests of the drivers) | the loader, the signatures and the call order of the QHY, SVBONY, ToupTek, ZWO, Player One libraries without a camera | QHY and SVBONY: in the Linux job; ToupTek, ASI, EFW, EAF, CAA, Player One wheel: see "Gaps" | seconds each | QHY and SVBONY: every Rust pull request; the others: Windows nightly and macOS release runs only |
| 3 | Rust unit tests of the server (`crates/server`, one binary) | the API handlers, storage, access, fleet, plans and runs, the night planner, power, updates, and the engine (below) | about 1,670 tests, 27 ignored (the eclipse simulations and machine-only checks) | four jobs of 13 to 16 min each (the tests themselves about 13 min per part: the wall-clock engine tests dominate) | every Rust pull request (without the slow scenarios unless the simulation paths changed), main, nightly |
| 3a | Engine tests (`engine/tests/`, `*_tests.rs`) | the engine on the simulators through `Command`s: calibration, guiding, flips, recordings, cooler, focuser, parking, power-off, restarts | part of 3; 147 tests take `real_time_turn()` (at most two at once) | the slowest 20 are 2 to 5 minutes each (the unattended flip-search scenarios, refocus between bursts, two-pass focus) | as 3 |
| 3b | Scenario goldens (`engine/scenarios/`, `crates/server/tests/golden/`) | what the engine did (events, mount commands, camera commands, files, status shapes) for about 20 scenarios; the frame ledger of every recording path; the shape of all 386 API routes (`api-shapes`); the refusals of guarded commands per state and per profile | 21 golden folders, 386 route files | inside 3 | as 3; `refusals_do_not_depend_on_the_profile` (3 min) and `scenarios_flip_search*` only with the slow set |
| 3c | API description (`openapi` test) | every route in `api-routes.json` has its safety tag and `docs/reference/openapi.json` is current | 1 test | seconds | as 3 |
| 4 | Eclipse and sequencer simulations (`#[ignore]`, release build) | tracking and guiding through a whole simulated eclipse (solar, lunar, annular, beads) and the sequencer's long runs (calibration, autofocus, cloud hold, sky flats) against known true positions | 3 jobs | 12 to 18 min each | nightly, release tags, `ci:full`, a pull request that changes tracking, guiding, the simulators or the sun model; **not** on a push to main |
| 5 | Smoke test (`scripts/smoke.sh`) | the release binary end to end through HTTP: calibration, guiding, single, sequence, flats, the stacker, that a release build ignores crash points | 18 steps | 1.5 min | every app pull request, main, nightly; also with the installed binary in the install tests; on the macOS runner at releases |
| 6 | Browser tests (Playwright, `web/e2e/`) | the page against a real server on the simulators: every tab, sheet and card, the fixed-screen rules, the tour, translations, the red theme, the CSP, fleet, security, Wi-Fi, remote access, 12 V outputs, the computer page | 173 spec files, about 1,300 test definitions, 2,729 runs over 16 projects (phone and desktop of: solar, deep sky, security, Wi-Fi, remote, outputs, computer; plus fleet) | full suite: 5 shards of 13.7 to 15.2 min, about 73 runner-minutes (measured 2026-12-31 after PR C; before: 4 shards of 19.0 to 25.5 min, 87 runner-minutes, runs 53055599702 and 53063798615); fast gate: 3 solar shards on the phone plus 1 deep-sky shard on the desktop, 5 to 15 min each | fast gate by area (below), full suite on main, nightly, merge queue, `ci:full` |
| 7 | Docs and script checks (the job *Docs, translations and script checks*) | the i18n catalogue, no HTML sinks (ADR 0070), time formats, the red theme's contrast, the old name (ADR 0059), the generated guide pages, the release notes' form, the CI scope rules, the workflows parse, the package scripts (postinst, Wi-Fi, remote, update helper units and polkit rules), the MCP server against a mock box, the diagnostic collector, the version forms, the refactor tools | about 25 steps | under 1 min | always, documents-only changes included |
| 8 | Licence check (`scripts/check-licences.mjs`) | every crate, npm package and bundled data file has an allowed licence | 1 job | 20 s | full suite |
| 9 | Packages (arm64 and amd64 `.deb`, the driver and colour packages) | the package builds, holds no vendor library, depends on its driver packages, ships compressed pages | 2 jobs | 4 to 6 min | full suite |
| 10 | Install tests (`scripts/ci/install-all.sh`) | the amd64 package installs in clean Debian 12, Ubuntu 22.04 and 24.04 containers (no systemd) and the installed binary passes the smoke test | 1 job, 3 images | 7 min | full suite |
| 11 | Update helper against real apt (`scripts/test-update-apt.sh`) | update, go back, pin and hold, refusals, the automatic way back, in an Ubuntu 24.04 container | 1 job | 11 to 12 min | full suite; a pull request that touches the helper, the update code or the packaging |
| 12 | Windows (`windows.yml`, not part of *CI passed*) | the workspace type-checks for Windows (cross-build); on a Windows runner: record and stack on the simulators, the crates' tests with every device feature, and the server tests of the Windows components (`platform::`, `storage::`, `memory::`, `servertz::` and a few more) | cross-check plus one runner job | 1 to 3 min (cross); the runner job longer | cross-check on every Rust pull request; the runner nightly, at tags, label `windows`, or a change to the Windows files |
| 13 | macOS (`macos.yml`, `macos-devices.yml`, not part of *CI passed*) | build, smoke, the crates' tests and the server's macOS components; FAT32 and exFAT disk images; every vendor library loads through its driver | 2 workflows | 15 to 45 min | release tags and by hand only |
| 14 | Desktop app (`windows-app.yml`, `macos-app.yml`) | the Tauri shell's logic (`desktop/shell/logic`, 16 tests), the installer or disk image is built, installs, and records and stacks on the simulators | 2 workflows | 11 to 28 min | after each release, a pull request that changes the Windows app, by hand |
| 15 | Simulator scenarios (`scripts/sim/*.sh`) | 20 multi-step scripts: lanes with guiding, a Sun hidden for a minute, the automatic flip with a recording, dead reckoning, fleet, the stacker | 20 scripts | minutes each | **never in CI**; by hand |
| 16 | Read-only checks against a real box (`npx playwright test --grep @pi`, `SMOKE_URL=... scripts/smoke.sh`, `scripts/pi-check.sh`) | a deployed box answers as expected | a few | minutes | by hand |
| 17 | Real hardware | everything a simulator cannot show | [hardware checklist](hardware-checklist.md) | sessions | by hand, by the owner and volunteers |

Sibling repositories have their own CI: the sky map component (`skyview`: fmt, clippy, unit tests, goldens, a real-data render test) and the SkyCtl Imager. The iOS and Android repositories have no CI workflow.

## Where each layer runs

| | Pull request (fast gate) | Push to main, merge queue | Nightly | Release tag | By hand |
|---|---|---|---|---|---|
| Docs and script checks | yes | yes | yes | yes | |
| Rust unit tests (1, 2 QHY/SVBONY, 3) | when Rust changed; slow scenarios only on the simulation paths | all | all | covered by main's run or all | `cargo test --workspace` |
| App build, smoke | when the app can change | yes | yes | as above | `scripts/smoke.sh` |
| Browser tests | areas touched, one viewport, plus the changed spec files on every project | 5 shards placed by duration, every project | same | as above | `npx playwright test`, `scripts/local-playwright.sh` |
| Eclipse simulations | simulation paths only | no | yes | yes | `cargo test --release -p skyctl-server -- --ignored eclipse_` |
| Update helper, real apt | update paths only | yes | yes | as above | `scripts/test-update-apt.sh` |
| Licences, packages, install tests | no | yes | yes | as above | `scripts/build-deb.sh` (installs: not locally) |
| Quarantined tests | no | push only | yes | | |
| Windows cross-check / runner | cross-check if Rust changed / Windows files or label | | runner | runner | `scripts/build-windows.sh check` |
| macOS | | | | yes | `workflow_dispatch` |
| Simulator scenarios, real hardware | never | never | never | never | yes |

**Browser areas of the fast gate.** A shared change (the shell, components, any Rust or script file) runs the solar app on the phone in three jobs, with the security, Wi-Fi, outputs and remote projects, and deep sky on the desktop in one job. The `computer-*` projects (`computer.spec.ts`) and the whole desktop viewport of the solar app are not in the fast gate: they run in the full suite only (see "What the fast gate misses").

## Platforms

| Platform | What tests it |
|---|---|
| Linux amd64 (Ubuntu runner) | everything in `ci.yml` |
| Linux arm64 (the Raspberry Pi) | the package is cross-built with `cargo zigbuild`; **no test runs on arm64 in CI**. `scripts/local-playwright.sh` runs the browser tests in an arm64 container on a Mac, against an arm64 server |
| Debian 12, Ubuntu 22.04, 24.04 | the install tests (amd64 only, containers without systemd) |
| Windows | `windows.yml` (type-check on every Rust pull request; a runner nightly), `windows-app.yml` |
| macOS (Apple silicon) | `macos.yml`, `macos-devices.yml`, `macos-app.yml` at releases; contributors' Macs (`scripts/local-ci.sh`) |
| Chromium | every browser test (phone projects emulate a Pixel 7) |
| Safari / WebKit (iPhone, iPad, the Mac app's window) | **no automated test**. There is no WebKit project in `playwright.config.ts` |
| Firefox | no automated test |
| Time zones | CI runs at UTC; no test job sets `TZ` or a browser `timezoneId` |

## Running each layer on your machine

All of this runs without hardware. On a repository on an external drive or a path with a space, see [Browser tests on a Mac or on Windows](development.md#browser-tests-on-a-mac-or-on-windows).

```sh
# Linux or macOS
cargo test --workspace                                   # layers 1 to 3 (add -- --skip scenarios_flip_search for the fast set)
cargo test -p skyctl-camera --features qhy               # one fake-SDK driver (qhy, svbony, toupcam, asi)
SKYCTL_TEST_SLACK=1 cargo test -p skyctl-server NAME     # see how long an engine test really takes
cargo test --release -p skyctl-server -- --ignored --test-threads=1 eclipse_whole   # one eclipse simulation
RECORD_GOLDENS=1 cargo test -p skyctl-server scenarios_  # re-record goldens (read development.md first)
UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi     # rewrite the API description
cargo build --release -p skyctl-server -p skyctl-stack && scripts/smoke.sh ./target/release/skyctl-server ./data-smoke
cd web && npm ci && npx playwright install chromium && npx playwright test e2e/FILE.spec.ts --project=desktop
scripts/local-ci.sh                                      # what CI would run for this branch (Mac: browser tests in Colima)
scripts/local-playwright.sh --shard 3                    # one CI browser shard in a Linux arm64 container

# Windows (from macOS or Linux, with zig and cargo-zigbuild)
scripts/build-windows.sh check                           # the workspace, tests included, type-checks for Windows
scripts/build-windows.sh                                 # skyctl-server.exe and skyctl-stack.exe
# on a Windows machine with Git Bash: scripts/windows-start-check.sh ./skyctl-server.exe (record and stack on the simulators)
```

On a Mac or Windows box the server refuses what only a Linux box has (Wi-Fi, 12 V ports, power-off, Tailscale, direct writes): those browser tests skip with their reason (`skipWhereUnsupported`, `skipOnDesktopApp`) or rewrite the status to look like a Linux box (`asLinuxBox`), all in `web/e2e/reset.ts`. `SKYCTL_TEST_NO_STACKER` keeps the stacker from starting beside a test server, and `skyapi::tests::fifty_clients_asking_the_sky_do_not_delay_the_engine_or_the_frames` is known to fail on macOS (the `rust` lane of `local-ci.sh` skips it).

## Coverage by area

Judged from the test inventories (no line coverage is measured). *Good*: the behaviour is pinned at the right layer and a regression would fail CI. *Thin*: some tests, but whole paths or a platform are missing. *None*: nothing automated.

| Area | Coverage | Where | Missing |
|---|---|---|---|
| Sun tracking, sun model, detector | good | `crates/tracking` (302 tests), engine tests, eclipse simulations, goldens | real light (cloud, trees) only from fixtures |
| Guiding and calibration | good | closed-loop model, engine tests, `guiding-gives-up` and ledger goldens, eclipse jobs | the eclipse jobs skip a push to main |
| Meridian flip, flip search | good, slow | flip-search scenarios (2 to 5 min each, full suite only), goldens, `flip-timeline.spec.ts` | the browser test of the armed pill has failed on main five times in a week (desktop) |
| Mount drivers | good for protocols | mock serial tests (ZWO 31, Sky-Watcher 37, iOptron 22, OnStep 19, Celestron 14), stop and lease scenarios | the BlueZ side of Bluetooth (`crates/mount/src/ble/bluez.rs`, feature `ble`) is never built in CI; the transport itself is tested against a fake GATT; real-mount timing |
| Cameras | thin | the simulator; QHY and SVBONY against fake libraries on Linux | the ASI (19 tests) and ToupTek (17 tests plus the fake-library test, the new cooler code) driver tests are behind features that the Linux job does not turn on |
| Focuser, filter wheel, rotator, cover | thin | simulators and protocol tests (Gemini, QFocuser, QHY CFW3) | EAF, EFW, Player One wheel and CAA tests are behind features the Linux job does not turn on |
| Recording and storage | good | `crates/capture`, ledger goldens, `storage.rs`, file manager specs | FAT32/exFAT images only on macOS at releases; a pulled drive |
| Stacking | good | `crates/stack` (119), stack specs, smoke | |
| Deep sky: sequencer, plans, runs, recovery | good on the server | `seq_tests`, `sequence_resume_tests`, `runstore`, `planrun`, crash points under `cfg(test)`, 313 deep-sky browser runs | the process-level power-cut script described in `deep-sky/persistent-run-testing.md` (`scripts/sim/power-cut-night.sh`, `sim-faults` build) does not exist in the repository |
| Night planner, sky catalogue | good | `night.rs`, `plannight`, `crates/sky`, sky specs | different time zones and DST (CI is UTC) |
| Fleet | fair | `fleet_tests.rs`, `fleet.spec.ts` (serial), `scripts/sim/fleet.sh` (by hand) | two real boxes ([fleet two-box test](fleet-two-box-test.md)); the remote view's path scrubbing on Windows (see below) |
| Power-off when done | good | `poweroff_tests`, scenarios, `poweroff.spec.ts`, i18n specs | the browser reset does not put it back (see below) |
| Updates and rollback | good on Linux | `updates/`, the real-apt job, `updates.spec.ts`, desktop shell logic tests | the desktop updater end to end |
| Settings, security, access, Wi-Fi, remote | good | `crates/access`, `access_tests`, `wifi`, own Playwright projects with their own servers | |
| i18n | good | `check-i18n.mjs`, `i18n-unit`, French and Spanish specs | |
| Web pure logic | thin, but now a layer | Vitest (`npm run test:unit`, `web/unit/*.test.ts`, in the docs job): `calquality-unit`, `i18n-unit`, `sky-map-logic` | 134 `.ts` modules under `web/src`; most pure logic has no test yet |
| Desktop app (Tauri) | thin | 16 shell-logic tests, the install-and-record checks of the two app workflows | the page in WebKit (the Mac window), the Windows WebView2 |
| Windows server | thin | type-check, a start check, the crates and the platform components | the engine, scenarios and API tests never run on Windows |
| Safari and iPad | none | | see "Platforms" |

## Known gaps and mistakes found (2026-12-31)

Confirmed by reading the code or the CI history; not yet issues.

1. **No CI run by hand.** `ci.yml` has no `workflow_dispatch` trigger, although its comment says "the nightly run (or a run by hand)". A branch without a pull request cannot get the full suite; a pull request gets it with the label `ci:full`.
2. **(Fixed in PR B.) The fast gate did not run the `computer-*` projects.** The solar shards list `phone`, `secured-phone`, `wifi-phone`, `outputs-phone` and `remote-phone` (`ci.yml`, job *Which checks are needed*), not `computer-phone`. `computer.spec.ts` failed on main twice on 2026-12-30 after green pull requests.
3. **Most red runs on main are browser tests the fast gate does not run.** Of 16 failed runs on main and nightly between 2026-12-25 and 2026-12-31, 15 failed in browser shards and one in the unit tests. Most of the browser failures were on the desktop viewport or in a project the fast gate leaves out: `theme-red.spec.ts:169` desktop (3 runs), `flip-timeline.spec.ts:246` desktop (3, and a retry on 2026-12-31), `computer.spec.ts:168` (2), `polar-run.deepsky.spec.ts:180` deep sky (2); the others were `notice-tone.spec.ts` (3, both viewports), `ui.spec.ts` on the phone (2), `fleet.spec.ts` (1) and `updates.spec.ts` (1).
4. **(Fixed in PR B, except `ble`.) Driver tests behind features no Linux job turned on.** The unit job runs `--workspace` with default features and adds only `qhy` and `svbony`. The tests of `asi` (`crates/camera/src/asi.rs`), `toupcam` (`toupcam.rs`, `tests/toupcam_fake_library.rs`), `eaf` (`crates/focuser/src/eaf.rs`), `efw` and `playerone-wheel` (`crates/filterwheel`), `caa` (`crates/rotator/src/caa.rs`) run only on the Windows runner (nightly, not blocking) and on macOS at releases; the BlueZ test (`crates/mount/src/ble/bluez.rs`, feature `ble` on Linux) runs nowhere.
5. **(Fixed in PR A.) The remote view did not scrub Windows paths.** `crates/server/src/remoteview.rs:28` cuts a string at `/media/`, `/home/`, `/Users/` and the like; a Windows path (`C:\Users\<name>\...`) has none of them, so a managing computer would see the folder and the account name of a Windows box. No test covers a Windows path there.
6. **(Fixed in PR A.) A browser test could leave "power off when done" on.** `i18n-es.spec.ts:96`/`106`, `i18n-fr.spec.ts:117`/`124` and `poweroff.spec.ts:64`/`68` switch it on and off inside the test body, not in `afterEach`, and `resetSimulators` (`web/e2e/reset.ts:14`) does not switch it off. A failure between the two lines arms it for every later test on that server.
7. **(Fixed in PR A.) A process-wide environment variable in a parallel test.** `access_tests.rs:668` sets `SKYCTL_ALLOWED_HOSTS` and removes it two lines later; any other test that builds an `Access` in that window reads it. Low risk today (it only widens the allowed hosts), but it is the kind of hidden order dependency the rules forbid.
8. **(Fixed in PR D.) The time zone was never varied.** File and folder names are local time ([ADR 0031](../adr/0031-name-files-in-local-time.md)) and the night planner works in the box's time, but CI runs at UTC and the browser projects set a locale and no `timezoneId`. A difference between the box's and the browser's zone, or a DST change, is only met on contributors' machines.
9. **(Fixed in PR D, nightly.) No WebKit.** Safari on the iPhone and iPad and the Mac app's window are WebKit; every browser test is Chromium. Safari-only behaviour (the JIT on plain HTTP, scrolling, `dvh`, the WebSocket) is untested.
10. **(Script written in PR A, run nightly by PR D.) The power-cut script was missing.** `docs/project/deep-sky/persistent-run-testing.md` and `unattended-nights.md` describe `scripts/sim/power-cut-night.sh` on a `sim-faults` build; the script is not in the repository and no job builds with `sim-faults`. The crash points are exercised under `cfg(test)` only.
11. **`scripts/test-apt-pool-redirects.sh` runs nowhere.** `apt-repo.yml` calls `apt-pool-redirects.py selftest` directly, so the check is not lost, but the wrapper is dead.

### The load-sensitive polar test (found 2026-12-31, fixed in PR A)

`a_whole_run_finds_the_injected_error_and_the_live_loop_follows_the_screws` failed on loaded runners in two ways, and the test was right to fail both times:

* **The error was -26.7 arcminutes, not -30.** The simulated solver's noise (2 arcseconds) came from ONE random sequence shared by the whole process, so the numbers a run met depended on how many solves other engines (the other polar tests, running at once) had made before. With three pictures only 16 degrees apart the axis is about 70 times as sensitive to a picture's error as with 60 degrees, so 2 arcseconds is up to 3 arcminutes of axis. It was never load as such but the order and speed of the neighbours. The sequence is now per thread (an engine has its own), so a run always meets the same noise; the 1.5 arcminute tolerance stays (the result is -29.95 every time). Reproduced with 120 busy processes next to `cargo test polar_run`: failed 3 of 3 before, passes now.
* **"Live updates are on" was false.** The run's idle stop (`idle_stop_s = 15`) is wall-clock time; on a loaded machine the steps between the first live picture and the screws took longer, and the loop stopped by itself. It is now `15 * test_slack()`.

### The Files list drew a late answer over the folder the person was in (found 2026-12-31, fixed in PR C)

The job *Browser tests of the specs this pull request changes* of PR C ran 18 spec files on one server and failed 10 runs in `ui.spec.ts` (the Files tests), twice. Two causes, both old, both hidden until that combination met: (1) `FileManager.tsx` `useListing` let every answer set the list, so a list request for the top folder that was in flight when the person opened a day arrived later and drew the top over the day (the crumb said the day, the rows were the top's): only the newest request may set the list now; a real person who opens a folder quickly while a recording ends could see it. (2) The tests took "the first day row" of the top, but `collimation.spec.ts` leaves a `collimation` folder there, which counts as a day and sorts first: the tests skip it now and the collimation spec removes its folder. Neither showed in the full suite because the shards never put those two specs in one run, which is also why a test that leaves files behind is a bug.

### What the new lanes found on their first local run (PR D)

* **WebKit, the Sky sheet:** `sky-sheet.spec.ts` "the way in is a quiet row ..." fails on an iPhone 14 viewport in WebKit: the sheet's bottom edge is 620 px, the status bar's top 611.4 px (9 px of overlap); Chromium passes. It is not tagged `@webkit` until the sheet's height is fixed for Safari (issue #1404); the other four tests tagged and the new socket test pass.
* **WebKit, the status chip:** the "Online" chip of the page is not drawn while the connection is good (CSS), so a test looks at its class, not its visibility.

### The first run of the nightly lanes on CI (2026-12-31, run 53075271669 on main)

Passed at once: *Unit tests in another time zone* (five parts, `TZ=Pacific/Auckland`), *Browser tests in other time zones*, *Browser tests in WebKit, iPhone*, *A night of power cuts, on a sim-faults build*. Failed: *Scenario scripts on the simulators*, five of 40 scripts, the first time they ran anywhere but by hand. None was a product bug; four were the scripts having gone out of date, one depends on the clock:

* `stacker.sh`: `stat -f %m` is the file's modified time on macOS but the file SYSTEM's status on Linux (and exits 0), so "a second run does no work" compared two unrelated numbers; GNU `stat -c` goes first now.
* `lanes-stop.sh`: its last line, `grep -c "tracking lost"`, exits 1 when the count is 0, which is the good answer; it no longer decides the exit status.
* `fleet.sh`: the policy now lists the page's own socket after the peer (`connect-src 'self' <peer> ws://...;`), the script looked for `<peer>;`.
* `flip-focus.sh`: the flip's autofocus span is what the focuser learned (100 steps on the simulator) since 2026-12-27, so a start 150 steps off was past its edge and the autofocus kept the position; the script asks for a span of 300 now.
* `autoflip-moon.sh` (issue #1424): it places the site so that the Moon crosses the meridian in 0.6 minutes from the real clock and at the time of the run the Moon ended at -1 minute; it is listed as KNOWN in `scripts/sim/nightly.sh` (it runs, is printed, does not fail the run) until the scenario can fix its own sky.

## PHD2's guide logs (stage 1.3 of the PHD2 parity plan)

`crates/tracking/tests/phd2/logs/` holds PHD2's own 11 guide logs (gzipped, BSD-3-Clause, `LICENSE.phd2` beside them) and one `.expect.toml` per log. `phd2::log::import` reads them; `cargo test -p skyctl-tracking --test phd2_replay` replays each axis open loop through the guider's laws (one named test per fixture) and checks the expectations, today the baseline of the legacy guider per axis (the report of every run is written to `target/tmp/phd2-replay/`). A deliberate re-record: `PHD2_REPLAY_SCAFFOLD=<dir> cargo test ...` writes `<name>.expect.toml.new` files to review. The importer's fuzz corpus (`tests/phd2_log_fuzz.rs`) runs a smoke in the fast gate and thousands of mutations weekly (`phd2-log-fuzz.yml`).

## Notes on testing the star guider (research, not built)

Three dated notes describe how to prove the star guider behaves like PHD2 and how to test it from logs: [PHD2 port research](phd2-port-research-2026-12-14.md) (golden vectors from PHD2's own code, boundary vectors, replays of real guide logs), [round 2](phd2-port-research-2-2026-12-14.md) (calibration, pulse pipeline, flip, settle, the other algorithms) and [the guide log and test framework design](guide-log-and-test-framework-design-2026-12-14.md) (a log plus a file of expectations is a test). Each starts with what has been built since. The unguided deep-sky gap list of 2026-12-17 is [here](deep-sky-unguided-gaps-2026-12-17.md).

## Cost: where the time goes

* **The browser suite is the critical path.** A full run is the app build (about 4.5 min) plus the slowest browser shard (17.5 to 24.5 min); the shards are unbalanced by 7 minutes. About 74 runner-minutes in all: phone 27, desktop 24, deep sky desktop 15, everything else under 6.
* **Most browser tests are short; a few long ones cost the most.** 1,635 of 2,123 timed runs take under 2 s. The longest are flows that play in real time on the simulators: the guiding card (59 s), collimation (50 s, both viewports), the planet helper (40 s, both), eclipse (34 s, both), warm-up (31 s, both). 49 tests of 5 s or more run on both the phone and the desktop; their second copy is about 10.5 runner-minutes.
* **The server's unit tests are bound by the wall clock.** Each part spends about 1.5 min compiling and 13 min testing, most of it in the 147 engine tests that take `real_time_turn()` (at most two at once). The slowest 20 are 2 to 5 minutes each.
* **The stacker's tests run unoptimised.** `crates/stack/tests/live.rs` takes 146 s in the debug profile; `skyctl-tracking` and `argon2` already have `opt-level = 3` in `[profile.dev.package.*]` for this reason.
* **Pure logic in the browser (fixed in PR D).** `calquality-unit`, `i18n-unit` and `sky-map-logic` needed no page but ran under Playwright on two projects, behind a built server; they are Vitest tests now, in the docs job, in under a second.

## Decided 2026-12-31 (owner)

The owner accepted every recommendation of the review. Each item says where it stands; this list is kept current as the pull requests land (A: bugs found, B: fast-gate holes, C: speed, D: nightly coverage).

| # | State |
|---|---|
| 1 | done (#1385, `workflow_dispatch`) |
| 2 | in progress (PR B) |
| 3 | in progress (PR B) |
| 4 | done (PR C): `@one-viewport` on 36 tests (about 11 runner-minutes) |
| 5 | done (PR C): five shards placed by duration, `scripts/ci-browser-shards.py` |
| 6 | done (PR D): `webkit` project (`SKYCTL_WEBKIT=1`), five tests tagged `@webkit` (shell, recording bar, pad, Sky sheet, the socket), the nightly job *Browser tests in WebKit* |
| 7 | done (PR D): nightly *Unit tests in another time zone* (`TZ=Pacific/Auckland`) and *Browser tests in other time zones* (servers Auckland, pages Los Angeles, shard 1 of 4) |
| 8 | done (PR A) |
| 9 | done (PR C): `skyctl-stack`, `rustfft`, `realfft` at `opt-level = 3`: `tests/live.rs` 147 s to 11 s on a laptop |
| 10 | done (PR D): Vitest, `web/unit/`, the docs job |
| 11 | done (PR A wrote the power-cut script; PR D: the nightly jobs *Scenario scripts* (`scripts/sim/nightly.sh`) and *A night of power cuts*) |

Ranked by value for effort.

1. **Add `workflow_dispatch` to `ci.yml`** that runs the full suite (eclipse simulations too) on any branch: the "full CI on demand" after a long day, without a pull request or a label. A few lines; the `full true` path exists.
2. **Close the fast gate's two holes that keep turning main red:** add `computer-phone` to the solar shards, and run the spec files that the change's components touch on the desktop viewport too (or a small desktop set: `notice-tone`, `theme-red`, `flip-timeline`, `fixed-view`). About 1 to 3 runner-minutes a pull request.
3. **Run the feature-gated driver tests on Linux**: add `asi`, `toupcam`, `eaf`, `efw`, `playerone-wheel`, `caa` (and `ble`, which needs D-Bus headers) to the "other crates" job, as is done for `qhy` and `svbony`. Seconds of test time, a minute of compile.
4. **Run long behavioural browser tests on one viewport.** Keep layout and fixed-screen checks on both; a 30-second flow (collimation, warm-up, eclipse, planet helper, calibration quality) asserts behaviour, not layout. About 10 runner-minutes of the 74, and the shards get shorter.
5. **Balance the shards by time**, or go to five shards in the full suite: the slowest shard sets the wall time (24.5 vs 17.5 min).
6. **A nightly WebKit project** with a small tagged set (`@webkit`: the shell, the pad, the Sky sheet, the recording bar, the WebSocket reconnect) on the phone viewport (`devices['iPhone 14']`). Not blocking at first.
7. **A nightly job in another time zone**: one browser shard and the server tests with `TZ=Pacific/Auckland` (or a zone with a DST change that month) and a browser `timezoneId` different from the box's.
8. **Fix the two leaks above**: `resetSimulators` switches power-off-when-done off, and `remoteview::scrub` cuts Windows paths (a drive letter and `\Users\`), with a test each. Make the `SKYCTL_ALLOWED_HOSTS` test take a parameter instead of the environment.
9. **`[profile.dev.package.skyctl-stack] opt-level = 3`** (and its image dependencies): about 2 minutes off the "other crates" job.
10. **A node-level unit runner for `web/src` logic** (`node --test` with the TypeScript loader, or Vitest) in the docs job: seconds, no server, and the place to move pure checks out of Playwright.
11. **Run the simulator scenarios (`scripts/sim/`) nightly**, a few at a time, or write the missing power-cut script and run it nightly on a `sim-faults` build.

## Measuring again

```sh
# counts
for c in crates/*; do echo "$c $(grep -rE '^\s*#\[(tokio::)?test' $c --include=*.rs | wc -l)"; done
cd web && npx playwright test --list --reporter=json > /tmp/list.json        # every run, by project
# job times of a run
gh run view <run id> --json jobs --jq '.jobs[] | [.name, .conclusion, ((.completedAt|fromdate)-(.startedAt|fromdate))/60] | @tsv'
# the 20 slowest server tests: the summary of the job "CI passed" of a full run
# red runs on main and which jobs failed
gh run list --workflow ci.yml --branch main --limit 100 --json databaseId,conclusion --jq '.[] | select(.conclusion=="failure") | .databaseId'
```
