# Development

## Layout

```
crates/     core camera focuser rotator filterwheel cover mount sky access tracking capture ring stack wifi-helper server
web/        React + Vite UI (src/, components/)
docs/       this documentation (guide/, reference/, project/); docs/adr/ decision records
packaging/  files of the .deb: systemd unit, udev rule, maintainer scripts, skyctl-user
scripts/    build-deb.sh, pi-deploy.sh, smoke.sh, local-playwright.sh, sim/ (scenario scripts), analysis/, pi-sampler.py, screenshots.cjs
.github/    CI (ci.yml) and release (release.yml) workflows
```

## Everyday commands

```sh
cargo test --workspace                       # unit tests (no hardware); includes the API description test (a route needs its entry in crates/server/data/api-routes.json; UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi rewrites docs/reference/openapi.json)
python3 scripts/test_skyctl_mcp.py        # the MCP server for agents, against a mock Pi
cargo build --release -p skyctl-server
scripts/smoke.sh ./target/release/skyctl-server ./data-smoke   # e2e on simulators

# cross-compile the packages on any machine: the Raspberry Pi's (arm64, the default) and an x86-64 Linux computer's (amd64):
#   rustup target add aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu
#   cargo install --locked cargo-zigbuild cargo-deb      (+ zig: https://ziglang.org/download/)
scripts/build-deb.sh                      # -> dist/skyctl_<version>-1_arm64.deb, the four skyctl-driver-<vendor>_<sdk version>-<rev>_arm64.deb (ADR 0090), skyctl-sky-colour_*_all.deb (ADR 0089), dist/SHA256SUMS (the app's only)
scripts/build-deb.sh --arch amd64         # -> dist/skyctl_<version>-1_amd64.deb (SHA256SUMS then covers both); glibc 2.35 for both
# the app DEPENDS on the driver and colour packages: install them in the SAME command (scripts/pi-deploy.sh does, copying only what the Pi lacks):
scp dist/skyctl_*_arm64.deb dist/skyctl-driver-*_arm64.deb dist/skyctl-sky-colour_*_all.deb pi@<pi>:/tmp/ && ssh pi@<pi> 'sudo apt install -y /tmp/skyctl_*_arm64.deb /tmp/skyctl-driver-*_arm64.deb /tmp/skyctl-sky-colour_*_all.deb'
SMOKE_URL=http://<pi>:8080 scripts/smoke.sh     # end-to-end test against the running Pi

cd web && npm install
npm run dev          # UI on :5173, proxies to a server on :8080 (SKYCTL_URL to change)
npm run build        # type-check + production build into web/dist
```

## Tests

The map of every kind of test (what each protects, its size and time, where it runs, on which platforms, and the known gaps) is [Testing](testing.md).

Pure logic is where the tests are: ZWO protocol (mock serial port), trackers (synthetic frames, including a partially visible disc),
calibration and guiding (closed loop against a physical model), H-alpha-like disc detection, SER layout, the asynchronous frame writer (buffering, FAT32 rollover, PNG folders, write errors), storage selection, flat-exposure convergence, simulator behaviour.
`scripts/smoke.sh` drives calibration, guiding, single/sequence/flats through the real HTTP API.
The web UI has about 120 Playwright spec files in `web/e2e/` with some 860 test definitions, several looped over viewports and fonts, most run in a phone and a desktop project (ten projects: the default pair, and pairs for deep sky, security, Wi-Fi and remote access with their own servers) against the simulators. Run them with the release server built: `cd web && npm ci && npx playwright install chromium && npx playwright test` (the config starts the server itself on port 18101, or on `E2E_PORT`, with `SKYCTL_TEST_ROUTES=1` because some tests use the simulator-only `/api/debug/sim-*` routes, which a normal run does not serve: [ADR 0057](../adr/0057-the-box-never-depends-on-a-connected-client.md); a server you start yourself for those tests needs the variable too, and `SKYCTL_TEST_NO_REMINDER=1` on the default test server only: an open box (no password) then reports `status.access.reminder: false`, so the "No password · Set one" chip, the gear's dot and the status-bar advice stay out of every other spec (the security specs start their own servers WITHOUT it, so they see the reminder); `E2E_URL=http://<pi>:8080 npx playwright test --grep @pi` runs the read-only checks against a real Pi). `scripts/sim/*.sh` run multi-step scenarios on the simulators (guiding in lane recordings, a Sun hidden for a minute, the automatic flip with a recording running), see [their README](https://github.com/skyctl-space/skyctl/blob/main/scripts/sim/README.md).
Not covered by automated tests: real cameras and mounts (the iOptron and OnStep drivers and the ZWO ASI driver also have mock or fake-SDK tests of their protocols). What has and has not been run on real equipment is in the [hardware checklist](hardware-checklist.md); debugging a real system is in [Debugging and logs](../reference/debugging.md).

Agents and new contributors: start with `AGENTS.md` and `CONTRIBUTING.md` at the repository root.

### The guided tour

`web/e2e/tour.spec.ts` walks every step of every guide on a phone and a desktop viewport and fails when a step's control is not on the screen, when a section it points at is not opened, or when a `[[term]]` has no glossary entry. The first-run choice would cover the screen in every other test, so `e2e/global-setup.ts` answers it once for the test server.

### Browser tests on a Mac or on Windows

The CI runs Linux. On a Mac or Windows server the box refuses what only a Linux box has (the Wi-Fi, the 12 V ports, power-off, the Tailscale page, direct writes, the Raspberry Pi's own settings: `crates/server/src/unsupported.rs`), and those specs skip with the reason (`skipOnDesktopApp`, `skipWhereUnsupported`) or see a Linux box (`asLinuxBox`), all in `web/e2e/reset.ts`. `skyctl-stack` is then not started beside the server in the tests (`SKYCTL_TEST_NO_STACKER`, set by `playwright.config.ts`), and `SKYCTL_STACK_BIN` names the stacker the Stacking spec runs when the build folder is not `target/`. A repository on an external drive makes the test data folder a mounted volume, which the box rightly does not take for its own disk: the one spec about that skips.

### Browser test rules

All browser tests share one server and one data folder, so each starts from `resetSimulators` and ends with `stopCapture` (`web/e2e/reset.ts`). A test must not depend on the time of day, the brightness of the simulated picture, or two live readings being equal; compare with a tolerance, or poll. CI retries a failed browser test once and the report marks the pass as flaky: a flaky test is a bug to fix, not a pass to ignore.

**Quarantine.** A test that is flaky for a reason that is not a bug in the app (it needs the machine's power-management service, it takes minutes of real time and times out on a slow runner, a pixel limit it grazes) is tagged so it stops blocking everyone, and a person or an agent looks at it later: a Playwright test gets `@quarantine` in its title, a Rust test `#[ignore = "quarantined: why"]` and a line in the job *Quarantined tests (not blocking)* in `.github/workflows/ci.yml`. That job runs them on every push to main and nightly and reports (not on pull requests: it never blocks, so it does not take a runner there); it is not part of *CI passed*. Fixing one means taking the tag off. What is quarantined, why, and who looks at it: [test quarantine](test-quarantine.md). The four tests that were (issue #231) had real causes, and are the examples of what to look for: the keep-awake test failed because the engine, with the simulated power hook cleared, tried the machine's real logind and then waited 30 s before trying again, so the next simulated hold was not taken (the hook now starts from nothing held and no wait); the eclipse rehearsal and the autofocus sweep play on the wall clock, and a busy runner saw too few frames inside a fixed window or took minutes (a slower rehearsal pace and a longer wait; the sweep result is checked on a 5-point, one-burst sweep); and the planet tracker test compared the centroid with the frame centre while the simulated sky drifts 0.5 px/s in real time (it compares with where the sky is).

### Flaky tests: the rules

A flaky test costs everyone a re-run, and a test that is re-run until it passes tells nobody anything. The rules, in the order to try them:

1. **Wait for a condition, never for a time.** A test that sleeps and then asserts is a guess about the speed of the machine. Wait for the thing itself, with a deadline that only exists to end a hung test, and let a pass return the moment the condition holds (a generous deadline costs nothing when it passes).
   - Rust (engine tests): `until(&h, secs, "what", |status| ...)` (every test module has one); its deadline is multiplied by `test_slack()` (4 by default, `SKYCTL_TEST_SLACK=1` for the plain number, which is how to see how long things really take). A test that has to count something over a period (the session log's lines, the frames of a recording) polls for the count, it does not sleep for the period. A sleep is allowed only to show that something does NOT happen (a camera that stays idle), and then after waiting for the thing that could still land (`exposing` false), never as the way to let something start.
   - Scenarios (`engine/scenarios/`): wait for the first picture with `s.first_picture()` (`picture_ready`), never for `camera.width > 0` (the size is known when the camera opens, before any picture exists). `Scn::finish` does not sleep to let the writer threads finish: it settles on the journal head, the two ledgers and the file tree (`settle()`), with its deadline scaled by `test_slack()`. A golden diff also prints the events the skeleton hides (`tracking_lost`, `frame_gap`, `engine_stalled`): read them before you suspect a golden.
   - Browser: `expect.poll(...)` and web-first `expect(locator)...`, never `waitForTimeout` before an assertion. A `page.goto` that changes only the hash keeps the page, its socket and what it has read: after a `page.route` or a `routeWebSocket` set, or a write through the API, on a page that is already open, `page.reload()`. A layout rule (a card inside the screen, a tab panel that does not scroll) is a poll too: a card is placed and may still be moving the first time it shows, and fonts arrive late. Make the poll return a sentence about what was measured, so a failure says "overflows by 12 px" and not "expected true".
2. **Take turns for the CPU.** The engine tests that play on the wall clock (a calibration, a flip, a recording, an eclipse rehearsal) need about 25 frames a second from the simulated camera, and CI has four cores for 360 tests. Such a test starts with `let _turn = crate::engine::real_time_turn().await;`: at most two of them run at once, whatever `--test-threads` is. Two things must hold: take the turn before any other lock a test takes (`SOLVE_TESTS`), and never keep a turn across tests.
3. **Own your state.** Browser tests share one server and one data folder. `resetSimulators` (`web/e2e/reset.ts`) stops the mount (a pad button still held when a page closed would say "the page stopped answering" a second later, in the next test's status bar), stops everything, puts the simulators and the profile back, sets the after-burst mode back to video and acknowledges every notice. A test that changes a setting it does not own puts it back in `afterEach`, not at the end of its body (a failed test never reaches the end of its body, and the next ten tests then fail for its reason). A test must not assume the data folder is empty or that no flat, dark or recording exists: other tests made them. Rust tests use their own folder (`std::env::temp_dir()` plus the process id and a counter) and their own engine.
4. **A test that fails on a loaded machine and not on a quiet one is telling you something.** Before you lengthen anything, ask which it is: a timing assumption in the test (fix the test), a state left by another test (fix the isolation), or a race in the app that the load makes visible (fix the app, or report it with a minimal way to repeat it, and keep the test as it is). The last is the valuable one. Never turn the second or third into the first by sleeping longer.
5. **Quarantine only what gives little for what it costs** (a pure duplicate of another test, a layout check that depends on the fonts of the runner): tag it, write it in [test quarantine](test-quarantine.md) with the reason and an issue to open, and never delete it.
6. **A scenario never depends on the real clock.** The engine reads the real time for where the Sun is (the Sun's altitude behind a Go to, the hour angle behind a flip), and a golden recorded at night is another run in the daytime. A scenario that sets a site (`SetSite`, `PUT /api/site`) computes its longitude from the clock so that the Sun is where the golden needs it, whatever the hour of the run (`site_with_the_sun_up`, `site_past_the_meridian`, the midnight site of the API shapes walk), never a fixed longitude. Before you record a golden, run its test again at another time of day (or with the longitude moved by 180 degrees) to see that it does not change.
7. **A browser test never depends on the time of day or the date.** The Sun, the Moon, the dark window and "tonight" are all worked out from the box's clock, so a test that passes at noon can fail in the evening. A test that needs the Sun or an object somewhere computes its site from the clock (as in rule 6), and also puts the **mount** where the test needs it: a flip is judged by the mount's hour angle, and a mount left where it was is past the meridian only at some hours. A test that needs a sky fact (an object above the horizon, a warning, a night) stubs that answer instead of hoping the real sky gives it. Nothing is chosen by the calendar ("the last night of this month") without handling the day on which it is today. To check: run the spec with the server's and the browser's clock moved to several hours (on macOS, a `DYLD_INSERT_LIBRARIES` library that interposes `clock_gettime` and `gettimeofday`; on Linux, `faketime`), with the time still running.
8. **Where a web test goes.** Logic with no page and no server (a formatter, the translation layer, map maths, a decision function in `web/src`) is a Vitest test in `web/unit/*.test.ts` (`cd web && npm run test:unit`, a second; the docs job runs it on every pull request), not a Playwright spec: Playwright needs a built server and runs every spec twice. A browser test is for what needs the page or the API. Every browser test that matters to Safari carries `@webkit` in its title (the shell, the pad, the Sky sheet, the recording bar, the socket: keep the set small and about behaviour that differs between engines); the nightly run plays those on an iPhone viewport in WebKit (`SKYCTL_WEBKIT=1 npx playwright test --project=webkit` runs them on your machine after `npx playwright install webkit`).
9. **Time zones.** CI runs in UTC, and a test that passes only there is wrong: never build an expected local time from `Date.UTC` or from the machine's zone. The nightly run plays the server's unit tests with `TZ=Pacific/Auckland` and one browser shard with the servers in `Pacific/Auckland` and the pages in `America/Los_Angeles` (`SKYCTL_TZ`, `SKYCTL_BROWSER_TZ` in `web/playwright.config.ts`); run the same on your machine to reproduce a night's failure.

10. **A long behavioural flow runs on one viewport.** A test that takes five seconds or more and asserts what happens (a calibration, an autofocus sweep, a warm-up, an eclipse rehearsal, a guide-pause setting, the shut down of the computer page) needs no second copy: put `@one-viewport` in its title and it runs on the phone for the solar app and the computer page and on the desktop for deep sky (`oneViewport` in `web/playwright.config.ts`; the second project of each pair skips it). A test about layout (the fixed screen, overflow, where a chip or a bar sits, the tour's anchors, wide fonts) never carries it: those run on both. Decide by what the test asserts, not by its length alone; 36 tests carry it now and saved about 11 runner-minutes of 81 in a full run.
11. **The shards are placed by time, not by count.** The full suite runs five browser shards; `scripts/ci-browser-shards.py` puts each spec file (with its seconds over every project, from `web/e2e/durations.json`) in the shard that is shortest so far, and the docs job proves that every spec file is in exactly one. A new file is placed with the median weight. After a full run has drifted the balance (`scripts/ci-browser-shards.py show`), refresh the table from that run's artifacts: `gh run download <run> -p 'playwright-report-*' -D /tmp/r && scripts/ci-browser-shards.py update /tmp/r`, and commit `durations.json`.

**How to prove a fix.** Rust: run the test in a loop with the machine busy (`yes > /dev/null &` once per core and a little more, or a second build) and count: `for i in $(seq 20); do cargo test -p skyctl-server <name> -- --nocapture || break; done`. Browser: `E2E_PORT=18123 SKYCTL_BIN=... npx playwright test <file> --repeat-each=10 --project=desktop`. Say how many passed before and after in the pull request.

**How to read the retry summary.** CI runs a failed browser test once more (Playwright calls a test that passed on the retry *flaky*) and runs a failed Rust test once more, alone, with `scripts/ci-rust-tests.sh`. A retry that passes does not turn the job red, and it is not silent: the job summary of the *Browser tests* shards (written by `web/scripts/flaky-summary.mjs` from the JSON report) and of *Unit tests* lists each test that needed it, and the log carries a warning for each. If a pull request's summary lists a test that its change cannot have touched, the test is flaky: open an issue for it (or fix it in the same pull request when it is a few lines), do not re-run the job and move on. A test that needs its retry on more than one pull request in a week is fixed or quarantined that week.

**Which checks a change runs**: see [CI tiers and the merge queue](#ci-tiers-and-the-merge-queue).

### CI tiers and the merge queue

The owner's decisions of 2026-12-23 and 2026-12-30 (the second after measuring the runs since 2026-12-28: a full run fanned out to about 20 jobs and took about an hour, the free plan runs about 20 jobs at once, so one full run filled the pool and every other pull request queued for 30 to 60 minutes; most pull requests touched camera or engine files and so started the full suite; 37 of 92 runs were cancelled by a newer push). The job *Which checks are needed* reads the changed files with `scripts/ci-scope.sh` (sample cases: `scripts/test-ci-scope.sh`, run by the job *Docs, translations and script checks*). A change of documents only builds nothing in either tier. When you add a file that a check reads, add it to the scope script and its test.

**A pull request runs the fast gate and nothing else, whatever files it changes** (the engine, the drivers, the packaging and the workflows no longer select the full suite). Two jobs join the gate by path only:

- the **eclipse simulations** and the slow unit scenarios (flip search, the profile matrix), when tracking, guiding, the simulators or the sun model change (`simpat` in `scripts/ci-scope.sh`);
- the **update helper against real apt** (`update-apt`, about 11 minutes), when `crates/update-helper`, the update code in the server, the packaging or the two scripts that test them change (`updatepat`).

| Lane | Fast gate (pull request) | Full suite (main, merge group, nightly, `ci:full`, a release tag) |
|---|---|---|
| Docs checks (and, for a change to the workflows or the scope script, that the workflows parse and the scope cases pass) | yes | yes |
| Unit tests (server in 4 parts, other crates in 1; the other crates' job also runs the driver tests behind the features `qhy`, `svbony`, `asi`, `toupcam`, `eaf`, `efw`, `playerone-wheel`, `caa` against fake libraries) | yes, without the slow scenarios unless the simulations run | all |
| App build, smoke test | when the change can affect them | yes |
| Browser tests | areas touched, one viewport per app (3 solar jobs on the phone, with the `computer-phone` project; 1 deep-sky job on the desktop), a small desktop set of the solar app (`theme-red`, `flip-timeline`, `notice-tone`, `fixed-view`: the specs that failed on main after green pull requests), plus changed specs on all projects | 4 shards, every project |
| Eclipse simulations | only on a path above | nightly, a release tag, `ci:full`; **not** on a push to main |
| Update helper against real apt | only on a path above | yes |
| Licence check, arm64 and amd64 packages | no | yes |
| Install tests (Debian 12, Ubuntu 22.04, Ubuntu 24.04, one job, in turn) | no | yes |
| Quarantined tests | no | main and nightly only |

**When the full suite runs.** On every push to main (once per push; a newer push replaces a run still waiting, and the diff rule below makes the next release cover it anyway), nightly (also the eclipse simulations; it opens an issue when it fails), in the merge queue, and on a pull request that carries the label `ci:full`. A broken main is acceptable (people pull releases); a release is not, see [Cutting a beta](#cutting-a-beta).

**Browser areas of the fast gate.** Changes only under `web/src/deepsky` (and its specs): the deep-sky specs on the desktop. `web/src/sky` or its specs: the sky specs on the phone and the deep-sky specs. Anything shared (shell, drawing, components, styles, any Rust or script file, the deep-sky modules the solar screen imports, which `scripts/check-ci-areas.py` keeps current): all areas, that is the solar app on the phone (with its security, Wi-Fi and remote-access projects) in 3 jobs and deep sky on the desktop in 1. The other viewport is caught by the full suite, except the small desktop set; when a spec fails on main after a green pull request on one viewport only, add it to that set (the shard `solar-desktop` in the job "Which checks are needed" of `ci.yml`) and say why in `docs/project/testing.md`. The jobs are few and long on purpose: each Playwright project shares one simulator server between its tests, so a shard runs its tests one at a time (`workers: 1`); more workers would need a server each.

**The lanes of the nightly run** (and of a run by hand, `scripts/ci-full.sh`; never a pull request or a push to main): the browser tests tagged `@webkit` on an iPhone viewport in WebKit; one browser shard and the server's unit tests in other time zones; the scenario scripts of `scripts/sim/` (`scripts/sim/nightly.sh`: a script fails on a non-zero exit or a server that panicked); and a night of power cuts on a `sim-faults` build (`scripts/sim/power-cut-night.sh`, seeded, the seed is printed). They are jobs of `ci.yml` and part of *CI passed*, so a failure opens the issue *The nightly CI run failed* (label `nightly-ci`, one at a time) like any other nightly job; the job name in the run says which lane. Reproduce one with the script named above, or `scripts/ci-full.sh <branch>`.

**The interface sizes.** The browser suite is pinned to Gloves (`web/e2e/gloves.ts`, `storageState` in `web/playwright.config.ts`: Automatic is the default for a new device and would otherwise test Standard or Compact). `web/e2e/ui-size.spec.ts` looks at Standard and Compact; the fast gate runs it only when a `.css` file, `components/ui.tsx`, `components/SizePicker.tsx` or `size.ts` changes (the step *specs this pull request changes* in `ci.yml`); the full suite always.

**The label `ci:full`** asks for the full suite, the eclipse simulations included, on a pull request; adding it starts a new run (and cancels the fast one). Other labels start a run whose jobs are all skipped and whose last job is called *Label ignored*, so it cannot stand in for *CI passed*. Add it only for real safety work (mount motion, the Sun guard, limits, stops, parking, power, recovery) or a change to the workflows and install tests, which the fast gate cannot run; see `AGENTS.md`. Agents batch small, low-risk fixes from one lane into one pull request.

**The full suite on a branch, on demand.** Besides the label, any branch can run the full suite (the eclipse simulations included) by hand, for example at the end of a long day: `scripts/ci-full.sh [branch]` (default: the current branch; it pushes nothing, so push first) runs `gh workflow run ci.yml --ref <branch>` and prints the run's address; the same from the Actions tab (CI, *Run workflow*). It is the `workflow_dispatch` trigger of `ci.yml`; the scope job treats it like the nightly run. The run has its own concurrency group (it neither cancels nor is cancelled by a pull request's run, and two runs by hand both run). It is not a `push` run, so the release's wait for CI and `scripts/ci-tag-covered.py` (both look at `event=push` runs of main) never count it; a run by hand on main is therefore only a check, not a cover for a tag. It builds the packages as a push does (the vendor files are required, not optional as in a pull request).

**Cancelling.** A newer push to a pull request cancels the run in progress. A run on main is never cancelled once it runs; a newer push only replaces the run still *waiting* behind it (those show as cancelled with no job started). A tag has its own run.

**The unit test split.** `scripts/ci-test-parts.sh run K 4` lists the server's tests and gives part K every fourth name of the sorted list, as exact filters to one `cargo test`, so the engine's `real_time_turn()` still limits the wall-clock tests (cargo-nextest runs one process per test and would lose that). Each part fails if it did not run exactly the tests it was given, and *CI passed* checks that the four lists add up to the whole list, none twice. Its job summary lists the 20 slowest server tests; each part's summary has its own.

**Times** (measured on the two runs of the pull request that made this, 2026-12-24 UTC, with a warm cache; both waited for runners behind other runs):

| | Fast gate (all areas) | Full suite |
|---|---|---|
| App build | 3.2 min | 2.5 min |
| Unit tests, each job | 7.1 to 10.7 | 7.6 to 16.5 |
| Browser tests, each job | 4.9 to 9.4 | 16.1 to 19.1 |
| Packages, installs, eclipse | none | 2.6 to 15.1 |
| Longest chain (checks, build, slowest browser job) | about 13 min | about 22 min |
| Wall time, waiting included | 27 min | 30.5 min |

A fast gate takes up to about 14 runners at once and a full run about 19 (of 20), so two pull requests at the same moment wait for each other; before, a pull request took about 6. Before: pull request median 24 minutes of wall time; of the last 41 runs on main, 16 passed, 9 failed, 15 were cancelled. The slowest server tests are the unattended flip-search scenarios (100 to 250 s each, full suite only).

#### Turning the merge queue on

The files `docs/project/ci/ruleset-main-without-queue.json` (the ruleset `Main`, id 28400737, as read on 2026-12-23) and `ruleset-main-with-queue.json` (the same plus the queue) are the whole request bodies. After this workflow is on main:

```sh
gh api repos/skyctl-space/skyctl/rulesets/28400737        # compare with the "without" file first: PUT replaces the rules
gh api -X PUT repos/skyctl-space/skyctl/rulesets/28400737 --input docs/project/ci/ruleset-main-with-queue.json
gh variable set CI_MAIN_TRUSTS_QUEUE --body true --repo skyctl-space/skyctl
```

`gh pr merge <n> --squash --auto` (or *Merge when ready*) then puts a pull request in the queue once *CI passed* is green.

| Setting | Value | Why |
|---|---|---|
| `max_entries_to_build` | 2 | at most two full runs at once. A full run alone can fill the 20 runners, so set 1 if pull requests wait for runners |
| `min_entries_to_merge`, `_wait_minutes` | 3, 15 | merge several together |
| `max_entries_to_merge` | 5 | |
| `grouping_strategy` | `HEADGREEN` | the last entry's run holds all the changes before it, so a flaky failure of an earlier one does not eject it |
| `check_response_timeout_minutes` | 90 | a full run that waits for runners |

**What batching does not do:** GitHub starts one `merge_group` run per queued pull request (each on main plus everything ahead of it). The merge limits only merge several together afterwards; they do not turn several runs into one.

**The same jobs twice.** The queue's run and the push to main would test the same commit. With `CI_MAIN_TRUSTS_QUEUE=true` the push finds the green `merge_group` run of that commit and builds nothing (the log says so; if it does not find one, it runs everything, the safe side). The cost: the Rust caches that pull requests restore are then written only by the nightly run and by pushes that bypassed the queue, so builds may get slower after a lockfile change. `gh variable delete CI_MAIN_TRUSTS_QUEUE` runs the suite on main again. Check on the first queued merge that the push run says *The merge queue passed the full suite*.

#### Is it worse? Measure after a week

```sh
# wall time of pull request runs, in minutes: median and slowest tenth (baseline 24 min median)
gh run list --workflow ci.yml --event pull_request --status success --limit 100 --json createdAt,updatedAt \
  --jq '[.[] | ((.updatedAt|fromdate) - (.createdAt|fromdate)) / 60] | sort | {median: .[length/2|floor], p90: .[length*9/10|floor]}'
# queue wait: minutes from entering the queue to the merge, last 50 merged pull requests
gh api graphql -f query='{repository(owner:"skyctl-space",name:"skyctl"){pullRequests(last:50,states:MERGED){nodes{number mergedAt timelineItems(last:1,itemTypes:ADDED_TO_MERGE_QUEUE_EVENT){nodes{... on AddedToMergeQueueEvent{createdAt}}}}}}}' \
  --jq '[.data.repository.pullRequests.nodes[] | select(.timelineItems.nodes[0]) | ((.mergedAt|fromdate) - (.timelineItems.nodes[0].createdAt|fromdate)) / 60] | sort | {n: length, median: .[length/2|floor], p90: .[length*9/10|floor]}'
# pass rate of main and of the queue (baseline on main: 16 passed, 9 failed, 15 cancelled of 41)
for e in push merge_group; do echo "$e"; gh run list --workflow ci.yml --event $e --limit 100 --json conclusion,headBranch --jq 'group_by(.conclusion) | map({(.[0].conclusion): length}) | add'; done
```

It is worse, and goes back, if over a week: the median queue wait is above 45 minutes, or pull request runs are slower than the baseline, or the first job of a run often starts more than 5 minutes late (runners starved), or main fails more often than before.

#### Fallback: back to the behaviour before

1. Turn the queue off (entries in it are removed, their pull requests stay open):
   ```sh
   gh api -X PUT repos/skyctl-space/skyctl/rulesets/28400737 --input docs/project/ci/ruleset-main-without-queue.json
   gh variable delete CI_MAIN_TRUSTS_QUEUE --repo skyctl-space/skyctl
   ```
   This alone restores merging as before. The fast gate stays; the full suite then runs on main after each merge, as it did.
2. To also restore the old pull request checks: revert the squash commit of the pull request that added this section (`git log --grep "two CI tiers" -1`, then `git revert <sha>` in a new pull request). Keep or delete the label `ci:full`; it then does nothing.

The ruleset as recorded before the queue (also in the "without" file): deletion and non-fast-forward blocked; pull request required with 0 approvals, merge, squash and rebase allowed; required status check `CI passed`, not strict; bypass for the repository role id 5 (admin), always; no merge queue.

**How long CI took before** (measured 2026-12-18 on 31 green runs): the eclipse simulations about 13 minutes, the engine scenarios 7 to 12, the unit tests 8 to 10, the browser shards 9 to 12, and waiting for runners on busy days on top.

### Browser tests on your own machine in a container

`scripts/local-playwright.sh` runs the browser tests (the same specs, the same five shards, the same `--grep-invert @quarantine` and one retry as CI's job *Browser tests, part N of 4*) on a Mac, inside a Linux arm64 container on [Colima](https://github.com/abiosoft/colima), against the real release `skyctl-server` cross-compiled for linux arm64 (simulators only, default features, like CI's build). Use it to see a pull request's browser failures in about ten minutes, before CI, and to re-run only the specs that failed.

```sh
brew install colima docker && colima start --cpu 4 --memory 8      # once; 4 CPUs leave the Mac usable
scripts/local-playwright.sh                        # all five shards, one after the other
scripts/local-playwright.sh --shard 3              # one shard (the one CI named)
scripts/local-playwright.sh e2e/journal.spec.ts e2e/box-page.spec.ts   # only these specs, phone and desktop projects
scripts/local-playwright.sh -g "rail" --project phone                  # anything else goes to `npx playwright test`
```

What it does: it builds the server with `cargo zigbuild --target aarch64-unknown-linux-gnu.2.35` (needs what `scripts/build-deb.sh` needs: the rustup target, zig, cargo-zigbuild; set `SKYCTL_PW_TARGET_DIR` for the cargo target folder) and caches it by a hash of the Rust inputs (`crates`, `Cargo.*`, `docs`, `web/public/devices`), so a web-only change does not rebuild it; `--server PATH` uses a binary you have. It starts a container from `mcr.microsoft.com/playwright:v<version>-noble`, the version read from `web/package-lock.json` so that the browsers are the ones that Playwright expects, sends the sources in as a tar (no folder of the Mac is mounted: Colima shares only the home folder, and virtiofs is slow), runs `npm ci` into a Docker volume named by the hash of the lock file (cached afterwards), builds the web app and runs the shards as a normal user. Reports (`list`, `html`, `json`, traces of failures) are copied to `$SKYCTL_PW_REPORTS/<time>/shard-N/` (default `~/.cache/skyctl-pw/reports`). The tests that needed a retry are listed per shard (`web/scripts/flaky-summary.mjs`, as in CI), and on a failure the script prints the command that runs only the failed spec files. The exit status is the tests'. `--retries N` changes the retry count.

Disk and load: the script refuses to start when the VM has less than 6 GB free (`PW_MIN_FREE_GB`) and says how to prune. Each run removes its container, its temporary folder, older `skyctl-pw-nm-*` volumes and older Playwright images (one image and one node_modules volume stay as the cache), and prints `docker system df` at the end. Run one shard at a time and look at `uptime` first: the VM takes 4 CPUs.

It is not CI: the container is arm64 (CI is amd64) and its fonts and browser build differ, so a pixel or text-width test can fail only here (or only in CI); a failure that shows in both is real, and CI stays the gate.

### Run all of CI before you push

`scripts/local-ci.sh` runs on the Mac what CI would start for the branch, side by side, so that a pull request goes to CI only when everything is already green and a failure is iterated on here, not by respinning CI for minutes. It reads the diff against `origin/main` (the merge base, plus uncommitted and new files) through `scripts/ci-scope.sh`, exactly as the job *Which checks are needed* does, and runs only those lanes: a documents-only change runs the docs checks only.

```sh
scripts/local-ci.sh                          # the lanes this diff needs, three host lanes at a time, the browser tests in Colima beside them
scripts/local-ci.sh --list                   # only say which lanes
scripts/local-ci.sh --only rust              # one lane (repeat --only); --skip fmt --skip clippy leaves a lane out
scripts/local-ci.sh --rerun-failed           # only what failed last time; the browser tests: only the failed spec files
scripts/local-ci.sh --shards 1,3 --watch-ci 812   # two browser shards, and the checks of pull request 812 shown while it runs
```

Lanes: `docs` (the docs job: guide pages, translations, HTML sinks, time format, theme contrast, the old name, the script tests), `licences`, `rust` and `scen` (CI's two unit-test jobs: everything else plus the QHY tests, and the engine scenarios; a pull request skips the slow scenarios as CI does), `web` (`npm ci`, type-check, build, lint), `smoke`, `pw` (the browser shards, each in its own container through `scripts/local-playwright.sh`, side by side), and `slow` (only with `--slow`: what a push to main adds, the eclipse simulations). `--lint` adds `fmt` and `clippy`, which CI does not run and main does not pass today. `smoke` and `pw` wait for `web`. Each lane writes its own log (`<main checkout>/.local/local-ci/logs/<time>/<lane>.log`, a `pw-shard-N.log` each), the terminal shows one line when a lane starts or ends (and the last line of every running lane every 20 seconds), and the end is a table of pass, fail or flaky with the time of each lane in seconds and its share of the wall clock (where the time goes), and the exit status. A lane that passed only on a retry shows as `flaky`: fix it, as in the rules above. The state of the last run (which lanes failed, which spec files) is kept per branch for `--rerun-failed`. `scripts/local-ci.sh --ci-risks` prints which CI lanes a pull request does not run and what each one catches.

Timing on an Apple-silicon Mac with 10 cores and a 4-CPU Colima (2026-12-18, a cold build the first time): docs 50 s, web 25 s, smoke 1.5 min, rust 6 to 9 min, scen 9 to 10 min, the browser shards about 15 minutes for two side by side (about 14 minutes each when run alone, in turn), so a full run of a change that touches Rust and the web is about 25 to 30 minutes with all four shards, and a web-only one about 20. Do not expect it to beat a free CI; it is for iterating on one lane (`--only`, `--rerun-failed`) while the rest finish, and for not spending CI runs on what a local run would have caught.

Everything it writes (the cargo target, the npm cache, the browser-test caches and reports, the logs) goes under `<main checkout>/.local` (`SKYCTL_LOCAL_DIR`), and `CARGO_TARGET_DIR` is honoured. If Colima is stopped it is started (`COLIMA_HOME` defaults to `.local/colima-home`); it is never stopped. Not reproducible here: the arm64 and amd64 package builds and the install tests in the Debian and Ubuntu containers, and the merge queue; the script says so when the diff needs them. On macOS the test `skyapi::tests::fifty_clients_asking_the_sky_do_not_delay_the_engine_or_the_frames` fails (a recording answers 503 to more requests than it expects) and passes on Linux CI, so the `rust` lane skips it there and says so. `scripts/test-local-ci.sh` holds its sample cases.

### Moving code out of the engine (the split of `engine.rs`, ADR 0068)

The split is done by moves first (no line of code changes), then by seams. Three tools, all in `scripts/`, tested by `python3 scripts/test_refactor_tools.py` (a step of the docs checks in CI):

- `scripts/refactor/move.py <target file under crates/server/src/engine/> <fn names...>` cuts the functions (with their `///` lines and attributes) out of `engine.rs` into a second `impl Engine { }` block of the target file, adds `mod <name>;`, widens a private `fn` to `pub(super) fn` and prints what moved. It refuses a dirty tree and does nothing when run twice. Run it again on the new main instead of resolving a conflict.
- `scripts/check-move.sh <base>` (for example `origin/main`) proves the change only moved code: the multiset of code lines of `engine.rs` and `engine/**` (whitespace-normalised, comments included) at the base and in the working tree must be equal, except `use` and `mod x;` lines, a changed visibility and the `impl Engine {` / `}` wrapper. It prints each line that differs with its file and line, and names a `std::fs::write` or `thread::sleep` that appears more often than before. `--body` is for the pull requests that turn the arms of `handle()` into functions (plan Track C): only the header of a `fn cmd_<name>(` and an arm head of the form `Command::X { .. } => {` or `=> self.cmd_x(..),` are ignored on both sides (any other `fn` or `Command::` line is compared, so an edited one-line arm is caught), the lone `}` rule still holds (an arm's `}` is paid for by its function's), and every body line must still match. `scripts/refactor/arms_to_fns.py <file-stem> <Variant>...` does the transformation. A pull request of moves must pass it; run it before you push and put its output in the description.
- `scripts/refactor/move_items.py <target file> <items...>` does the same for the top-level items that are not methods of `impl Engine` (a struct, an enum, a constant, a free function, `"impl Name"`): cut with their `///` lines and attributes, widened to `pub(super)` (also the fields of a struct and the methods of an inherent `impl`), `mod x;` and `pub use x::*;` added, so `crate::engine::Command` and the like stay as they are.
- `scripts/refactor/where.py <fn>` prints `path:line` of the file that holds a function now.

**Merge discipline.** One refactor pull request is open at a time, and each names its step (`P4.4: PR 9+10 ...`). The move window is closed (2026-12-16; confirmed by the owner 2026-12-22): feature and fix pull requests may edit `crates/server/src/engine*` under the normal review rules. A refactor pull request that is open is still generated again on top of what merged first. A branch that was open across a move: rebase, take main's side for `engine.rs`, and re-apply the hunk in the file `scripts/refactor/where.py <fn>` names. A refactor pull request enters the merge queue alone, and says "tested on simulators only" or names the session on the Pi.

### Engine-window exceptions (history)

The move window of ADR 0068 closed on 2026-12-16 (the owner confirmed it on 2026-12-22), so a feature pull request on `crates/server/src/engine*` needs no exception any more and follows the normal review rules. The owner's per-lane exceptions given while it applied (the stopgap retake #835, the calibration wiring #858, S3 #856, S4 #861, S6, G3 #872 and the guiding lane L7) are history only.

### Golden files of the engine

The engine refactor (stage 1) is held in place by scenarios: tests in `crates/server/src/engine/scenarios/` (`cases.rs`, the harness in `harness.rs`) that drive the real engine on the simulators and compare what it DID with recorded files under `crates/server/tests/golden/<scenario>/`. A step that is meant to change no behaviour (a move, a seam) must leave every golden as it is.

What one scenario records, one file each:

- `events.txt`: the decisions of the event journal, in order, one line per event (kind, severity, the guide, capture and tracking state at that moment, and the detail with numbers, times, paths and ids masked; a repeated decision gets a trailing `+`). Events that measure the machine or repeat for as long as something runs (`frame_gap`, `guide_correction`, `exposure`, ...) are one line `~ kind kind` between two decisions, whatever their number.
- `mount.txt`: what the engine sent to the mount, in order (`goto`, `set_tracking true`, `slew Primary +`, `stop`, `stop_again`, ...), by a recording wrapper around the simulated or mock mount. Reads are not entered; a run of guide pulses is `guide*`.
- `camera.txt`: what the engine did to the camera (open, binning, region, read mode, cooler, a run of control changes as `set_control* ids`); the frames are not entered.
- `files.txt`: the tree the scenario wrote (times in names masked, the key set of each JSON note).
- `status-<name>.json`: the shape of `/api/status` at a named checkpoint: strings, enums, booleans, option-ness and short arrays stay; numbers become their kind (a float is "float"); times, `perf`, `seq` and the like are dropped.

Run them with `cargo test -p skyctl-server scenarios_` (they are in the ordinary unit tests; each takes its `real_time_turn()`). They play on the wall clock, so they wait for conditions and the files hold only what does not depend on the speed of the machine. Under load a scenario must pass every time: run it in a loop (`for i in $(seq 20); do cargo test -p skyctl-server scenarios_guide || break; done`).

**The frame ledger** (`scenarios/ledger.rs`, scenarios `scenarios_ledger_*`): for the recording paths (bursts, lanes with guiding, darks and flats, a prominence pair, a lane recording through the filter wheel) the golden is `frames.txt` alone: what happened to every frame the camera delivered. The simulated camera numbers its frames (`Frame.seq`) and stamps the exposure and gain it took each at (`Frame.meta`; both are 0/None for every other camera); a few one-line `#[cfg(test)]` hooks in `step_capture`, `step_flats`, `step_darks_inner` and `step_prominence` report each frame's fate (`skipped: lane change`, `skipped: wheel turning`, `skipped: wheel settling`, `skipped: exposure change`, `pushed`, `written`, `kept`, `dropped: buffer full`, `not recording: waiting`). `finish` asserts two properties for such a scenario: **every frame that was used was exposed with the settings of its lane (flat, dark)**, and **the sequence numbers of the frames of one burst are an unbroken run** (skipped, dropped and used frames together), besides that no frame the camera delivered went missing before the job and every frame that reached a recording has a fate. The summary in `frames.txt` has the counts the rules fix (two frames skipped at a lane change, two after a wheel turn), never the frames that waited between bursts or for a wheel. The simulated camera has no frames in flight: its settings take effect on the next frame, so the ledger proves the engine's bookkeeping (skip counts, order, the settings it asks for), not the latency of a real camera. A hook is one line; a new place that takes a frame out of a recording needs one, or `check` reports a frame with no fate.

**Re-recording.** `RECORD_GOLDENS=1 cargo test -p skyctl-server scenarios_` rewrites the files of every scenario that runs (the folder of a scenario is emptied first, so a file that is no longer produced goes away). Then `git diff crates/server/tests/golden` is the review. **The review rule: a golden changes only with a stated reason in the pull request** (for example "the flip now also searches in the dark: line 12 of `flip-*/events.txt`"). A refactor pull request that moves code, introduces a seam or renames a field changes none. A failing run prints a line diff of each file that differs, and a golden that does not exist yet prints what it would be.

**Adding a scenario**: a `#[tokio::test]` in `cases.rs` starting with `Scn::start("name")`, steps through `s.ok(Command..)`, `s.until(..)` and `s.checkpoint(..)`, ending with `s.finish().await`. Every command also asserts that `status.seq` grew before the reply. Record, read the files, and loop it before opening the pull request. The recording hooks are test-only: the mount through `stopwatch::test_support::put`, the camera through one `#[cfg(test)]` line in `Engine::open_camera`.

**For an agent doing the engine split (or any change that must not change behaviour).** Run `cargo test -p skyctl-server scenarios_` on a clean checkout of the base first (it must pass: if it does not, stop and report, the net is red before you start), then after each move or seam and before you push. A move (`scripts/refactor/move.py`, `check-move.sh`) or a rename that changes ANY golden is wrong until proven otherwise: read the diff the failure prints (the changed lines with one line of context), find the line of your change that caused it and fix the code, not the file. `RECORD_GOLDENS=1` is for a change that is MEANT to alter what the engine does (a feature, a fix, a status field added by another pull request that has merged): re-record, read `git diff crates/server/tests/golden`, and put in the pull request what changed and why, line by line. Never re-record to make a red test green, and never in a refactor pull request. When a scenario fails once and passes on a re-run, it is a flaky normaliser: fix `harness.rs` (what it masks), then re-record and say so, as a separate commit.

**The API contract (N4).** Two more families of tests in the same folder, with their goldens under `crates/server/tests/golden/`:

- `api-shapes/` (test `api_shapes_every_route_has_its_shape`): one file per route of `crates/server/data/api-routes.json`: the request that was sent, the status code, the content type and the SHAPE of the answer (keys and types, never values; an array is the merge of its elements' shapes, a key missing from some elements is `key?`, a field null in some and not in others is `{"or_null": ..}`). Every route is called once, through the real router (`api::router`, real middleware, real engine), on one fixed simulator state (camera, mount, focuser, filter wheel, rotator and flat cover open, nothing running): the GET routes first, then the others with the body `request_for` gives them, then the routes that close a device. A route whose answer comes from the machine (host name, clock, drives, USB, serial ports) is listed in `HOST` with its reason and records only the status class and the top-level keys; `/api/status` goes through the net's own `host_free`; nothing else is dropped. A route added to `api-routes.json` without a file fails the test with the shape it would have.
- `refusals/` (tests `refusals_<state>`, `refusals_do_not_depend_on_the_profile`): the guarded commands (the mount's moves, the camera's open, close and settings, the guider, the tracker, the recordings, the focuser, and `Stop motion`) against the states of the engine, one file per state: the status code and the message KEY of each refusal (never the English text). Inside a state, a command that was accepted changes it, so the state is built again before the next command. `Stop motion` must be refused by no state except no device (#481); `STOP_REFUSED_TODAY` in `refusals.rs` lists the states where it is refused today (a known gap that the fix empties). The same commands give the same answers under the five profiles (I18).

Re-record with `RECORD_GOLDENS=1 cargo test -p skyctl-server api_shapes` or `... refusals_`, and read `git diff crates/server/tests/golden`: a changed shape or refusal is an API change and needs its reason in the pull request.

**Not covered**: real cameras and mounts, the frame ledger (which lane's setting each frame had: its own step), the web client, the lost-target and dead-reckoning paths, power-off, a parked mount and a recording that is draining (the matrix cannot reach them on the simulators).

**Branch protection.** Once the repository has moved to the `skyctl-space` organization, the `Main` ruleset is to require the check *CI passed* and a merge queue; the workflow already runs on the `merge_group` event so that is possible. Until then "CI passed" is checked by habit.

**The old name.** SkyCtl was called RustFlare up to 0.24 (ADR 0059). The compatibility (the `RUSTFLARE_*` names, the copy of `rustflare.json`, the `rustflare-*` command links, the transitional package, the old hotspot profile, the `postinst` migration and the CI job that tested it) was removed in 0.27. What is left says the old name on purpose, each place marked `rustflare-legacy` (a line, a block between `rustflare-legacy:begin` and `rustflare-legacy:end`, or a file): the capture folder `<mount>/rustflare` that a drive keeps (`storage::capture_folder`, for good), a `preinst` that refuses to install over a RustFlare 0.24 or older, the historical ADRs and reports, and the lines of the manual that say where an old box goes. `scripts/rename-to-skyctl.sh --check` lists anything else that still says it.

## Windows

[ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md) is the policy. From macOS or Linux, with zig, `cargo-zigbuild` and `rustup target add x86_64-pc-windows-gnu`:

```sh
scripts/build-windows.sh check   # the workspace, tests included, still type-checks for Windows
scripts/build-windows.sh         # skyctl-server.exe and skyctl-stack.exe
```

What a person reads is [SkyCtl on Windows](../guide/windows.md): a change to what works there changes that page. The workflow `windows.yml` does the same on pull requests (not part of `CI passed`) and, nightly, at tags and on the label `windows`, runs the planetary workflow on a Windows runner (`scripts/windows-start-check.sh`: record, stack from memory and from disk) and the tests of the crates and of the server's Windows components. A new Unix-only call in shared code needs a `cfg(windows)` branch: a component in `crates/server/src/platform/` (or an `*_windows.rs` file) that behaves as the Linux one, or a clear "not available". The maker's Windows libraries are looked for in `lib\` beside `skyctl-server.exe` (ZWO, Player One, ToupTek, QHY, SVBONY); they are not in the repository: `desktop/shell/vendor-dlls.json` names each with its version and sha256, and `scripts/fetch-windows-vendor-dlls.py` fetches and checks them. `EFW_filter.dll` and `CAA_SRC.dll` need the Visual C++ 2008 Redistributable and `SVBCameraSDK.dll` needs the 2015 or later one; neither is shipped.

**The installer** is the Tauri shell in `desktop/shell/` (its own Cargo workspace), built only on a Windows runner by `windows-app.yml`: after each successful Release, on a pull request that changes the app, and by hand. It installs the built app and records and stacks on the simulators, then attaches the installer and its README to the release. It is apart from `release.yml`, so a Windows failure never blocks the Linux release. It is not code signed. **The update key** (Tauri's own signature, not Windows code signing) is two repository secrets and one variable; how to make, back up and set it is in [The Windows app](windows-app.md#the-update-key-the-owners). Never commit the private key. Volunteers follow the [volunteer checklist](windows-volunteer-checklist.md).

## macOS

The components are in `crates/server/src/platform/macos/` ([ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md)); a change to what works there changes [SkyCtl on macOS](../guide/macos.md). The app is built with `scripts/build-macos-app.sh` on an Apple silicon Mac ([The macOS app](macos-app.md)). The macOS workflows run for releases and by hand only and are not part of `CI passed`. The makers' libraries are not in the repository: `vendor/macos-libs.json` pins each, `scripts/fetch-macos-vendor-libs.py` fetches and checks them.

## Releasing

1. Bump `version` under `[workspace.package]` in `Cargo.toml` (and `Cargo.lock`, and `"version"` in `docs/reference/openapi.json`: `UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi`), and write the release notes in `docs/release-notes/vX.Y.Z.md`: all in one pull request "Release X.Y.Z". `release.yml` uses that file as the release's notes when it exists and GitHub's generated list when it does not.
2. `git tag vX.Y.Z && git push origin vX.Y.Z` (a beta: [Cutting a beta](#cutting-a-beta)). `release.yml` checks the tag equals the Cargo version and has a shape `scripts/version.py` accepts, builds the arm64 and the amd64 packages, publishes the colour picture release (`sky-colour-<version>`) and each vendor driver release (`driver-<vendor>-<version>`) when its tag does not exist yet, and then publishes the app release with one `SHA256SUMS`. It also publishes the colour sky picture package (`skyctl-sky-colour`, ADR 0089) as the asset of its own release `sky-colour-<version>`, **only if that release does not exist yet** (a normal app release finds it and leaves it alone; a bump of `vendor/sky-colour-manifest.json` makes the next one create it). Check after the run: the app's release has two packages and `SHA256SUMS`; `gh release view sky-colour-<version>` has the colour package; the *Site* run that follows lists it in `Packages`. It also publishes each vendor's driver packages (`skyctl-driver-zwo`, `-toupcam`, `-qhy`, `-playerone`, ADR 0090: arm64 and amd64 in one release `driver-<vendor>-<version>`, version = the SDK's plus the package revision from `vendor/sdk-manifest.json`), **only if that release does not exist yet**, the same way. Check after the run: `gh release list | grep driver-` has the four; the *Site* run lists them in both `Packages` files; the Cloudflare driver rule of `docs/project/apt-repository.md` is in place (otherwise `apt update` works and the first `apt install skyctl` fails on the redirect). **Changing a vendor library:** `scripts/update-vendor-sdks.sh` rewrites the manifest (and the package revision), the owner uploads the assets to the vendor release, and the next app release publishes the new driver package; raise `package_min` (manifest and `crates/server/Cargo.toml`'s `depends`, `scripts/build-deb.sh` checks they agree) only when the app's code needs the newer library.
3. On the Pi or the Linux computer: download the new `.deb` for the architecture and `SHA256SUMS`, then `sudo apt install ./skyctl_*_$(dpkg --print-architecture).deb`, or `sudo apt upgrade` when it uses the signed apt repository.

### Cutting a beta

A beta is a release like any other (the tag's CI run is its gate, below), with `X.Y.Z-betaN` as its version (`1.0.0-beta1`; also `-alphaN` and `-rcN`). Steps 1 and 2 above, unchanged, with that text everywhere: `Cargo.toml`, `openapi.json`, `docs/release-notes/v1.0.0-beta1.md`, the tag `v1.0.0-beta1`.

- **The tag's full run is the gate.** The tag push starts `ci.yml` (and `release.yml`, whose first job *Wait for the CI run of this tag* polls that run and fails the release when it does not pass; the packages are built and published only after it). The CI run of a tag does not repeat what main already passed (owner's decision of 2026-12-30): `scripts/ci-tag-covered.py find` looks for the newest commit at or before the tag whose CI run on main (a push) succeeded with the full set of jobs (unit tests, app, browser, both packages, install); `decide` diffs it against the tag. When every changed file is on the allowlist (`docs/`, any Markdown file, the version line of `Cargo.toml`, the version of our own `skyctl*` crates in `Cargo.lock` and nothing else in it, the version field of `web/package.json`, its lock and a `tauri.conf.json`), main's pass covers the tag and **only the jobs main skips run: the eclipse simulations**. Anything else changed (or no such run: missing, failed, replaced by a newer push), and the tag runs the complete suite, the eclipse simulations included. The job summary of *Which checks are needed* says which path was taken, the base commit and the changed files; *CI passed* is the result of whichever ran. A usual release commit (version, `openapi.json`, release notes) is covered; a bump with a code change is not. Samples: `scripts/test-ci-tag-covered.sh`. So cut the release from a commit whose main run is green: wait for it, or expect the full run (about an hour).
- **The notes start with `## In short`** (ADR 0098, from 1.0.0-beta5 on): the first `## ` heading of `docs/release-notes/vX.Y.Z-betaN.md` is `## In short`, one to three lines, and when updating needs a warning (a settings section whose format changes, so that going back resets it to the copy) the second is `## Before you update`. The page Settings > Updates shows exactly these two parts. `scripts/check-release-notes.py` checks every note from beta5 on (CI, job *Docs*), and `release.yml` stops a tag whose note is missing or has the wrong shape.
- **Never delete a release from 1.0.0 on.** The Updates page offers every version from 1.0.0 on, and apt installs them from the release assets (`apt.skyctl.app/pool/...` answers 302 to them). The Site workflow pages through every release (not the first 300) and fails when a release that has notes under `docs/release-notes/` from 1.0.0-beta1 on is missing from the pool (`scripts/check-pool-keeps-versions.py`).
- **N is 1 to 9.** The apps' updaters compare as SemVer, which sorts `beta10` before `beta2`. After beta9 comes rc1. No dot (`beta.1`).
- **Never tick "pre-release" on GitHub.** `releases/latest`, the updaters (`latest.json`, `latest-macos.json`) and the manual skip a pre-release. So a published beta is offered to everybody: apt (`apt upgrade`), the Windows app and the macOS app. There is no separate beta channel; do not tag a beta you would not hand to every user.
- **What is written differently**, all from `scripts/version.py` (tests: `scripts/test_version.py`, and `version_order` in `desktop/shell/logic`): the Debian package version is `1.0.0~beta1-1`, which dpkg sorts before `1.0.0-1`; the package's file and asset name is `skyctl_1.0.0-beta1-1_<arch>.deb` (GitHub rewrites `~` in asset names; the apt redirect takes the tag from the name); the macOS `CFBundleVersion` is `1.0.0`; the Windows installer's numeric file version is `1.0.0.0`. The app itself, the installers' file names and the updater files say `1.0.0-beta1`.
- **Trying it without releasing:** push a branch with the version bumped and run *Windows app* and *macOS app* by hand on it, without a tag (they build, install, check and rehearse the update signature, and publish nothing).

**Local builds and releases are different things.** `scripts/pi-deploy.sh user@host` builds the package from your checkout (`scripts/build-deb.sh`, version `X.Y.Z+dev<date>.<commit>`, which sorts above the release it is based on) and installs it, and refuses while the Pi is recording unless `--force`. A local build shows `X.Y.Z (local <commit>)` at the right of the status bar (`status.version`); a release built by `release.yml` shows the plain version. Only a pushed tag makes a release; nobody should release from a local build.


## The skyview component (the sky map's code, milestone I5)

The sky map is skyview's code archive (`skyview_wasm_bg.wasm`, `skyview_wasm.js`, `sky-view.js`, `sky-view.d.ts`, the font, the licence texts), pinned like the vendor SDK libraries ([ADR 0043](../adr/0043-bundle-zwo-sdk-libraries.md)) and not in the repository. The data pack is a separate pin (`vendor/sky-pack-manifest.json`, `scripts/fetch-sky-pack.sh`, [ADR 0072](../adr/0072-the-sky-pack-and-the-sky-pool.md)).

- `vendor/skyview-manifest.json`: skyview version and commit, the release's base URL, the sha256 and size of `skyview-artifact.json` and of the archive `skyview-X.Y.Z.tgz`, and every code file with sha256, size and SPDX licence. The pinned release is the one named in the manifest's `version`; `"released": false` would mean placeholder pins (`UNPINNED`), which the fetch script refuses.
- `scripts/fetch-skyview.sh` downloads the archive, checks it, the artifact list and every extracted file against the manifest, and keeps the files in `vendor/.cache/skyview/<version>/` (idempotent; a file that fails is never kept). Exit 0 ok, 1 mismatch (never tolerated), 3 placeholders or source not reachable. `SKYCTL_SKYVIEW_SRC=<folder>` copies the files from a local build (skyview's `examples/pkg/`) instead, still checking each one.
- `scripts/build-deb.sh` stages the files as `<version>/` and the package installs them in `/opt/skyctl/sky/skyview/<version>/` (arm64 and amd64). `SKYCTL_SKYVIEW_OPTIONAL=1` (CI sets it on pull requests only) lets a build go on without them when the exit is 3 (the package then holds `/opt/skyctl/sky/skyview/NOT-BUNDLED.txt`); main and tags need real pins and fail without. CI caches `vendor/.cache/skyview` by the manifest's hash, and the install job checks that the installed files are exactly the manifest's.
- The server serves them read-only at `/sky/skyview/<version>/<file>` (`crates/server/src/skyview.rs`): `application/wasm` for the wasm, a year's `immutable` cache (the version is in the path), `nosniff` and the page's policy (`script-src 'self' 'wasm-unsafe-eval'`, no wildcard) as on every answer. Any other path under `/sky/`, an unknown version or file, a link or a folder is `404`.
- **Pin a release** (on the owner's word): check the download first (`sha256sum --check SHA256SUMS` and `gh attestation verify <file> --repo skyctl-space/skyview`, skyview's `docs/releasing.md`), then `scripts/update-skyview-pin.sh X.Y.Z` reads `skyview-artifact.json`, `SHA256SUMS` and the archive from the release, checks the three against each other, and rewrites the manifest with `"released": true`; review the diff, run `scripts/test-fetch-skyview.sh` and open a pull request that names the skyview commit. `SKYCTL_SKYVIEW_RELEASE_DIR=<folder>` does the same from a local release folder.
- **Provenance and the bump rule** (issue #657): main and tag builds also run `gh attestation verify` on the downloaded archive (`SKYCTL_SKYVIEW_ATTEST`; a cache hit was verified when the cache was filled), pull requests check the sha256 only. A bump of any skyview pin is a pull request that names the skyview tag and commit and says the attestation check passed; the owner reviews it. A downloadable sky pack, if one is ever added, is trusted only through a pack index shipped inside the `.deb` (its sha256 per pack); nothing the box downloads names its own pin.
- Local work: build skyview (`scripts/assemble.sh` there), then `SKYCTL_SKYVIEW_SRC=<skyview>/examples/pkg` with a manifest written by `update-skyview-pin.sh` into a scratch file (`SKYCTL_SKYVIEW_MANIFEST=<file>`), or `SKYCTL_SKYVIEW_DIR=<folder with <version>/ folders>` to make a running server serve them.
- **Colour tiles**: the DSS2 colour pictures are a separate 86 MB archive of the same release, pinned in `vendor/sky-colour-manifest.json` and fetched and verified by `scripts/fetch-sky-colour.sh` (exit 3 when unreachable; `SKYCTL_SKY_COLOUR_OPTIONAL=1` in pull requests, `SKYCTL_SKY_COLOUR=0` leaves them out of a small local build). They are NOT in the app's package: `scripts/build-colour-deb.py` makes the separate package `skyctl-sky-colour` (`Architecture: all`, about 83 MB, version `0.1.0~beta.5-1` from the pack version, ADR 0089) that installs them in `/opt/skyctl/sky/colour/<version>/`, and the app depends on it (ADR 0089, amended 2026-12-22). The server serves them at `/sky/colour/<version>/`, `GET /api/sky/setup` says whether a version is installed (`colour`), and the box never downloads a tile. The package is rebuilt and published (release `sky-colour-<version>`, made by `release.yml` only when it does not exist) when the pin changes, never for an app release; the manifest's `package_min` (the first package version that held the pictures) is what `depends` in `crates/server/Cargo.toml` names, and `scripts/build-deb.sh` checks that the two agree; a pin bump does not change it.
- **Deep stars**: skyview's optional second pack (stars of magnitude 9 to 12 within 5 degrees of the ecliptic and 2 degrees of the framing targets, 4.7 MB, ESA, non-commercial) is pinned in `vendor/sky-deep-manifest.json` (the archive's sha256 and the sha256 of its `manifest.json`, which hashes every other file) and fetched and verified by `scripts/fetch-sky-deep.sh` (exit 3 when unreachable; `SKYCTL_SKY_DEEP_OPTIONAL=1` in pull requests, `SKYCTL_SKY_DEEP=0` leaves it out). The package carries it in `/opt/skyctl/sky/deep/<version>/` (about 4 MB more) and the server serves the files its manifest lists at `/sky/deep/<version>/`; the page sets the element's `pack-deep` attribute only when the box has it, and the component reads it once, the first time the field is under 3 degrees.
- Tests: `scripts/test-fetch-skyview.sh` (CI, no network: placeholders, pin script, changed file, changed archive, missing file), `cargo test -p skyctl-server skyview` (the route and its headers) and `web/e2e/csp.spec.ts`.

## Licences

The whole project is MIT, the web interface included ([ADR 0086](../adr/0086-the-whole-project-is-mit.md)); what is not MIT (the vendor SDK libraries, the sky data, the product photos) is listed in [NOTICE.md](../../NOTICE.md) and must never be called MIT. The policy below is for dependencies, and is the same for Rust and for the web interface.

`node scripts/check-licences.mjs` (CI job "Licences", run on a push to main, on a tag and nightly, not on a pull request) fails closed on three things: (a) every Rust dependency (`cargo metadata`) and (b) every npm production dependency of `web/` (`package-lock.json`) must have a licence expression that `scripts/licences.json` allows (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, MPL-2.0, Unicode-3.0, CC0-1.0, Unlicense, 0BSD; for `A OR B` one is enough, for `A AND B` both), or an entry under `exceptions` for that package and that exact text, with a reason; (c) every file under `crates/*/data`, `vendor/` and `web/public/devices` needs a `data` entry (a file or a folder, with licence and source), and every library in `vendor/sdk-manifest.json` must name vendor, version, source, sha256 and licence (their licences are not judged again here, ADR 0043). A missing licence field, an unknown licence, an unlisted file or an entry that points at nothing fails. An entry with `"status": "needs-owner-decision"` passes and is printed as a warning on every run until the owner decides. `node scripts/check-licences.mjs --self-test` runs the checker against bad fixtures. A new dependency with a licence outside the list: add it to `exceptions` with the reason, and to `NOTICE.md` if the licence asks for a credit; a new data file: add the entry and, if it came from somebody else, the credit to `NOTICE.md`.

## Conventions

- New cross-cutting decisions get an ADR.
- Hardware access only through the engine thread.
- Driver features with native dependencies go behind Cargo features; the default build must work with the simulator alone.
- Keep upstream attribution current in `NOTICE.md` when porting more Vidoxide code.

## Building on a machine with a small system disk

The toolchain can live anywhere: set `RUSTUP_HOME` / `CARGO_HOME` (and `npm_config_cache`) to a folder on a large disk before installing. Zig and the Chrome profile (if you take headless screenshots) can live there too.

## Real-data regression fixtures (session log)

*Settings > Help and records > Session log* records, once a second, what the software saw and did (camera level, detected Sun, tracking and guiding state, guide pulses) plus a small grayscale picture every N seconds, into `<capture drive>/logs/<date>/session_<time>.jsonl` and `..._f00001.png`. Nothing identifying is logged and it stops at 200 MB.

To use a real session as a regression test: copy the `logs` folder off the drive and run

```
SKYCTL_FIXTURES=/absolute/path/to/logs cargo test -p skyctl-server replay_real -- --nocapture
```

It runs the Sun detector over every logged picture (at its thumbnail scale) and fails if a Sun that was found during the session is lost now or its centre moved by more than 12 full-resolution pixels. Keep real recordings out of the repository (they show your site and equipment); commit only synthetic or deliberately anonymised, small fixtures.

## Adding a camera or mount

1. Implement `skyctl_core::{CameraDriver, Camera}` (or `Mount`) in a new file under `crates/camera/src/` (or `crates/mount/src/`).
2. Register it in `skyctl_camera::drivers()` / `skyctl_mount::connect()`, behind a Cargo feature if it needs native libraries.
3. Report settings as `ControlDesc`s; use the standard ids (`exposure_us`, `gain`, `offset`, `high_bit_depth`) where they apply so flats and the UI work unchanged.
4. Add a simulator-style or mock-I/O test. The UI needs no change: it renders whatever controls the driver returns.

## Documentation

The docs are MkDocs (`mkdocs.yml`, `docs/`), published to GitHub Pages at `/manual/` by `.github/workflows/apt-repo.yml`. The navigation has three parts: user guide (`docs/guide/`), reference (`docs/reference/`) and developer and project material (`docs/project/`, `docs/adr/`). Keep planning, status and process notes out of the first two. Build locally with `python3 -m mkdocs build --strict -d /tmp/site`.

**No committed picture shows the machine it was made on.** The repository is public: start any server you take screenshots of with `SKYCTL_HOSTNAME=skybox` (the Playwright config does it for its own servers, and the shot scripts in `web/e2e` refuse a server that does not say `skybox`), keep the data folder where the drive's name does not show, and look at every picture before it goes into git.

The screenshots in `docs/img/manual/` are produced from the simulator by `web/e2e/manual-shots.mjs` (`node e2e/manual-shots.mjs ../docs/img/manual`).

The signed apt repository is set up by the maintainer once: see [Apt repository setup](apt-repository.md).

## The page is compressed when the package is built

`scripts/build-deb.sh` runs `web/scripts/precompress.mjs` on `web/dist` and on the staged skyview component: every script, style, page, wasm and font over 1 KiB gets a `.br` and a `.gz` beside it (about 1.6 MB more in the package for 3.2 MB of files; the wire shrinks to about a quarter). The server sends them to a browser that takes the encoding (`ServeDir::precompressed_*` for the page, `skyview.rs` for the component) with the same type and the same Content-Security-Policy, and compresses nothing on the box. A development server has no such files and sends the plain ones.
