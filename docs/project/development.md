# Development

## Layout

```
crates/     core camera mount tracking capture ring stack server
web/        React + Vite UI (src/, components/)
docs/       this documentation (guide/, reference/, project/); docs/adr/ decision records
packaging/  files of the .deb: systemd unit, udev rule, maintainer scripts, rustflare-user
scripts/    build-deb.sh, pi-deploy.sh, smoke.sh, sim/ (scenario scripts), analysis/, pi-sampler.py, screenshots.cjs
.github/    CI (ci.yml) and release (release.yml) workflows
```

## Everyday commands

```sh
cargo test --workspace                       # unit tests (no hardware); includes the API description test (a route needs its entry in crates/server/data/api-routes.json; UPDATE_OPENAPI=1 cargo test -p rustflare-server openapi rewrites docs/reference/openapi.json)
python3 scripts/test_rustflare_mcp.py        # the MCP server for agents, against a mock Pi
cargo build --release -p rustflare-server
scripts/smoke.sh ./target/release/rustflare-server ./data-smoke   # e2e on simulators

# cross-compile the packages on any machine: the Raspberry Pi's (arm64, the default) and an x86-64 Linux computer's (amd64):
#   rustup target add aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu
#   cargo install --locked cargo-zigbuild cargo-deb      (+ zig: https://ziglang.org/download/)
scripts/build-deb.sh                      # -> dist/rustflare_<version>-1_arm64.deb, dist/SHA256SUMS
scripts/build-deb.sh --arch amd64         # -> dist/rustflare_<version>-1_amd64.deb (SHA256SUMS then covers both); glibc 2.35 for both
scp dist/rustflare_*_arm64.deb pi@<pi>:/tmp/ && ssh pi@<pi> 'sudo apt install -y /tmp/rustflare_*_arm64.deb'
SMOKE_URL=http://<pi>:8080 scripts/smoke.sh     # end-to-end test against the running Pi

cd web && npm install
npm run dev          # UI on :5173, proxies to a server on :8080 (RUSTFLARE_URL to change)
npm run build        # type-check + production build into web/dist
```

## Tests

Pure logic is where the tests are: ZWO protocol (mock serial port), trackers (synthetic frames, including a partially visible disc),
calibration and guiding (closed loop against a physical model), H-alpha-like disc detection, SER layout, the asynchronous frame writer (buffering, FAT32 rollover, PNG folders, write errors), storage selection, flat-exposure convergence, simulator behaviour.
`scripts/smoke.sh` drives calibration, guiding, single/sequence/flats through the real HTTP API.
The web UI has about 120 Playwright test definitions in `web/e2e/` (`ui.spec.ts`, `round2.spec.ts`, `round3.spec.ts`, `contrast.spec.ts`), several looped over viewports and fonts, each run in a phone and a desktop project (about 320 runs in all, unverified count) against the simulators. Run them with the release server built: `cd web && npm ci && npx playwright install chromium && npx playwright test` (the config starts the server itself on port 18101, or on `E2E_PORT`, with `RUSTFLARE_TEST_ROUTES=1` because some tests use the simulator-only `/api/debug/sim-*` routes, which a normal run does not serve: [ADR 0057](../adr/0057-the-box-never-depends-on-a-connected-client.md); a server you start yourself for those tests needs the variable too; `E2E_URL=http://<pi>:8080 npx playwright test --grep @pi` runs the read-only checks against a real Pi). `scripts/sim/*.sh` run multi-step scenarios on the simulators (guiding in lane recordings, a Sun hidden for a minute, the automatic flip with a recording running), see [their README](https://github.com/ddompe/rustflare/blob/main/scripts/sim/README.md).
Not covered by automated tests: real cameras and mounts (the iOptron and OnStep drivers and the ZWO ASI driver also have mock or fake-SDK tests of their protocols). What has and has not been run on real equipment is in the [hardware checklist](hardware-checklist.md); debugging a real system is in [Debugging and logs](../reference/debugging.md).

Agents and new contributors: start with `AGENTS.md` and `CONTRIBUTING.md` at the repository root.

### The guided tour

`web/e2e/tour.spec.ts` walks every step of every guide on a phone and a desktop viewport and fails when a step's control is not on the screen, when a section it points at is not opened, or when a `[[term]]` has no glossary entry. The first-run choice would cover the screen in every other test, so `e2e/global-setup.ts` answers it once for the test server.

### Browser test rules

All browser tests share one server and one data folder, so each starts from `resetSimulators` and ends with `stopCapture` (`web/e2e/reset.ts`). A test must not depend on the time of day, the brightness of the simulated picture, or two live readings being equal; compare with a tolerance, or poll. CI retries a failed browser test once and the report marks the pass as flaky: a flaky test is a bug to fix, not a pass to ignore.

**Quarantine.** A test that is flaky for a reason that is not a bug in the app (it needs the machine's power-management service, it takes minutes of real time and times out on a slow runner, a pixel limit it grazes) is tagged so it stops blocking everyone, and a person or an agent looks at it later: a Playwright test gets `@quarantine` in its title, a Rust test `#[ignore = "quarantined: why"]` and a line in the job *Quarantined tests (not blocking)* in `.github/workflows/ci.yml`. That job runs them on every push and reports; it is not part of *CI passed*. Fixing one means taking the tag off. Nothing is quarantined at the moment. The four tests that were (issue #231) had real causes, and are the examples of what to look for: the keep-awake test failed because the engine, with the simulated power hook cleared, tried the machine's real logind and then waited 30 s before trying again, so the next simulated hold was not taken (the hook now starts from nothing held and no wait); the eclipse rehearsal and the autofocus sweep play on the wall clock, and a busy runner saw too few frames inside a fixed window or took minutes (a slower rehearsal pace and a longer wait; the sweep result is checked on a 5-point, one-burst sweep); and the planet tracker test compared the centroid with the frame centre while the simulated sky drifts 0.5 px/s in real time (it compares with where the sky is).

## Releasing

1. Bump `version` under `[workspace.package]` in `Cargo.toml`, commit.
2. `git tag vX.Y.Z && git push origin vX.Y.Z`. `release.yml` checks the tag equals the Cargo version, builds the arm64 and the amd64 packages and publishes the release with one `SHA256SUMS`.
3. On the Pi or the Linux computer: download the new `.deb` for the architecture and `SHA256SUMS`, then `sudo apt install ./rustflare_*_$(dpkg --print-architecture).deb`, or `sudo apt upgrade` when it uses the signed apt repository.

**Local builds and releases are different things.** `scripts/pi-deploy.sh user@host` builds the package from your checkout (`scripts/build-deb.sh`, version `X.Y.Z+dev<date>.<commit>`, which sorts above the release it is based on) and installs it, and refuses while the Pi is recording unless `--force`. A local build shows `X.Y.Z (local <commit>)` at the right of the status bar (`status.version`); a release built by `release.yml` shows the plain version. Only a pushed tag makes a release; nobody should release from a local build.


## Conventions

- New cross-cutting decisions get an ADR.
- Hardware access only through the engine thread.
- Driver features with native dependencies go behind Cargo features; the default build must work with the simulator alone.
- Keep upstream attribution current in `NOTICE.md` when porting more Vidoxide code.

## Building on a machine with a small system disk

The toolchain can live anywhere: set `RUSTUP_HOME` / `CARGO_HOME` (and `npm_config_cache`) to a folder on a large disk before installing. Zig and the Chrome profile (if you take headless screenshots) can live there too.

## Real-data regression fixtures (session log)

*More > Session log* records, once a second, what the software saw and did (camera level, detected Sun, tracking and guiding state, guide pulses) plus a small grayscale picture every N seconds, into `<capture drive>/logs/<date>/session_<time>.jsonl` and `..._f00001.png`. Nothing identifying is logged and it stops at 200 MB.

To use a real session as a regression test: copy the `logs` folder off the drive and run

```
RUSTFLARE_FIXTURES=/absolute/path/to/logs cargo test -p rustflare-server replay_real -- --nocapture
```

It runs the Sun detector over every logged picture (at its thumbnail scale) and fails if a Sun that was found during the session is lost now or its centre moved by more than 12 full-resolution pixels. Keep real recordings out of the repository (they show your site and equipment); commit only synthetic or deliberately anonymised, small fixtures.

## Adding a camera or mount

1. Implement `rustflare_core::{CameraDriver, Camera}` (or `Mount`) in a new file under `crates/camera/src/` (or `crates/mount/src/`).
2. Register it in `rustflare_camera::drivers()` / `rustflare_mount::connect()`, behind a Cargo feature if it needs native libraries.
3. Report settings as `ControlDesc`s; use the standard ids (`exposure_us`, `gain`, `offset`, `high_bit_depth`) where they apply so flats and the UI work unchanged.
4. Add a simulator-style or mock-I/O test. The UI needs no change: it renders whatever controls the driver returns.

## Documentation

The docs are MkDocs (`mkdocs.yml`, `docs/`), published to GitHub Pages at `/manual/` by `.github/workflows/apt-repo.yml`. The navigation has three parts: user guide (`docs/guide/`), reference (`docs/reference/`) and developer and project material (`docs/project/`, `docs/adr/`). Keep planning, status and process notes out of the first two. Build locally with `python3 -m mkdocs build --strict -d /tmp/site`.

The screenshots in `docs/img/manual/` are produced from the simulator by `web/e2e/manual-shots.mjs` (`node e2e/manual-shots.mjs ../docs/img/manual`).

The signed apt repository is set up by the maintainer once: see [Apt repository setup](apt-repository.md).
