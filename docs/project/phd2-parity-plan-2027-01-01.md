# PHD2 parity plan: a star guider faithful to PHD2 (2027-01-01)

Status: plan, nothing built. The owner decided on 2027-01-01 to make the deep-sky star guider faithful to PHD2, in the **"Faithful core"** scope, in this order: the equivalence suite first; then PHD2-exact Hysteresis, Resist Switch, LowPass, LowPass2 and ZFilter; calibration sanity alerts; a min move that follows the image scale; PHD2's defaults where ours differ; spiral dither; subframes. Predictive PEC, comet lock, manual guide and fast recentre come later (stage L). The owner answered the decisions of section 13 on 2027-01-01 (recorded there): D1 to D4, D6 and D8 accepted, D5 and D7 not approved.

This plan concerns the **star guider only** (ADR 0083: `crates/tracking/src/{starguide,starcal,stardither,starwatch,guideassist,guidelog,simguide}.rs`, `crates/server/src/engine/{star_guide,star_calibrate,star_dither,guide_assist,star_log}.rs`). The solar, Moon and planet guider (`crates/tracking/src/guiding.rs`, `engine/guide.rs`) is not changed by any PR here.

**Inputs.** The audit of 2027-01-01 (section 3, the guider against PHD2, and its capability table; a local note). The two PHD2 port research notes, the guide-log and test-framework design and the unguided-gaps note of 2026-12-14 to 2026-12-17 (being put on main as `docs/project/phd2-port-research-2026-12-14.md`, `phd2-port-research-2-2026-12-14.md`, `guide-log-and-test-framework-design-2026-12-14.md`, `deep-sky-unguided-gaps-2026-12-17.md`). PHD2's public source at the pinned commit. The research's C++ harness and Rust prototype were local and **no longer exist on disk**: the numbers they produced are the targets here, the code is rebuilt in stage 1.

**PHD2 pin.** `OpenPHDGuiding/phd2` commit `9174a18034f2423a5365bffea421b282a08f280c` (2026-11-16, "Alpaca bool fix (#1484)", version `2.6.14dev1`). It is still the head of `master` on 2027-01-01. Every `file:line` below is at that commit. Bumping the pin is its own PR that re-runs the harness and shows the digest changes.

---

## 1. Licence finding

Checked on 2027-01-01 through the GitHub API at the pinned commit:

- **The repository is BSD-3-Clause** (`LICENSE.txt`: "Copyright (c) 2013-2019, Open PHD Guiding development team; Copyright (c) 2014-2015, Max Planck Society"; GitHub's licence detection says `BSD-3-Clause`).
- **Each source file carries its own BSD notice and holders.** The files we would port: `guide_algorithm_hysteresis.cpp`, `guide_algorithm_resistswitch.cpp`, `guide_algorithm_lowpass.cpp`, `guide_algorithm_lowpass2.cpp` ("2012 Bret McKee", "2006-2010 Craig Stark"); `guide_algorithm_zfilter.cpp`, `zfilterfactory.cpp` ("2018 Ken Self"); `guiding_stats.cpp` ("2018 Bruce Waddington"); `scope.cpp` ("2006-2010 Craig Stark"); `mount.cpp` (Bret McKee); `myframe.cpp` ("2006-2010 Craig Stark", "2012 Bret McKee"); `guide_algorithm.cpp` (the base class, the smart min move).
- **One caveat, ZFilter:** `zfilterfactory.cpp` says "Based on mkfilter by A.J. Fisher, University of York, September 1992". mkfilter itself carries no licence text that we know of; the file as published is under Ken Self's BSD notice. Porting it with that attribution is what every PHD2 redistributor already does. Decision D6 (2027-01-01): we port ZFilter's structure but compute the filter coefficients with our own code from the textbook formulas (bilinear transform, Bessel and Butterworth poles), with no mkfilter code, tested against PHD2's numbers.
- **The real guide logs** in `contributions/MPI_IS_gaussian_process/tests/gaussian_process/` (`dataset01-03.csv`, `performance_dataset01-08.txt`, logs of 2017 from HEQ5, AP, CGE2 and Gemini mounts) are part of the BSD repository (that subtree's code is "Copyright 2014-2017, Max Planck Society", BSD-3). They carry camera and mount model names and an equipment-profile name, **no site and no serial numbers**. We may commit them with the licence.

**Conclusion: a port is allowed.** A line-by-line port is a derivative work; BSD-3 asks three things, and this is how we meet each:

1. **Source notice.** Every ported Rust file starts with a header naming the PHD2 file(s) and lines it follows, the pinned commit, the holders of those files, and the BSD conditions and disclaimer (or a pointer to `LICENSE.phd2` plus the three conditions, as the Vidoxide files do with `LICENSE.vidoxide`).
2. **Binary notice.** A new `LICENSE.phd2` at the repository root (the text of PHD2's `LICENSE.txt` plus the per-file holders above), installed in `/usr/share/doc/skyctl/` by the same `assets` line that installs `LICENSE.vidoxide` (`crates/server/Cargo.toml`), and in the macOS and Windows bundles wherever `LICENSE.vidoxide` goes. The in-app *Version and acknowledgements* section lists PHD2 next to Vidoxide.
3. **No endorsement.** We say "a port of PHD2's guide algorithms" and "writes PHD2-format guide logs" (facts). We never say "PHD2-certified", "approved by PHD2" or use their logo. The on-screen names of the algorithms (Hysteresis, Resist Switch, LowPass2, Z-Filter) are descriptive and stay.

**What we port** (and only this in the faithful core): the five algorithms and the base-class hooks (`guide_algorithm*.cpp`, `guiding_stats.cpp`'s windowed statistics, `zfilterfactory.cpp`); the output stage (`mount.cpp:978-1106` `MoveOffset`, `:1135-1223` the camera/mount transforms, `scope.cpp:725-838` `MoveAxis` with the Dec mode, caps and the limit-reached count); the calibration sanity checks (`scope.cpp:890-1007`) and the calibration distance and step calculator (`calstep_dialog.cpp:208-240`); the Dec compensation limit (`mount.cpp:1375-1409`); the smart default min move (`guide_algorithm.cpp:64-69`) and the Guiding Assistant's min-move recommendation (`guiding_assistant.cpp:1144-1279`); the spiral dither and the lock-position reflections (`myframe.cpp:2017-2068`, `guider.cpp:838-929`); the subframe rule (`camera` subframe handling in `guider.cpp` / `guider_multistar.cpp`, specified before it is ported). NOTICE.md gets a section:

> ## PHD2 (BSD-3-Clause)
> <https://github.com/OpenPHDGuiding/phd2>, commit `9174a180`. Copyright (c) 2006-2010 Craig Stark; (c) 2012 Bret McKee; (c) 2013-2019 Open PHD Guiding development team; (c) 2013-2020 Bruce Waddington; (c) 2014-2017 Max Planck Society; (c) 2018 Ken Self. Licence text: `LICENSE.phd2`. The star guider's axis algorithms, output stage, calibration checks, smart min move, spiral dither and subframe rule in `crates/tracking/src/phd2/` are ported from PHD2's `src/guide_algorithm*.cpp`, `guiding_stats.cpp`, `zfilterfactory.cpp` (itself based on A. J. Fisher's mkfilter), `mount.cpp`, `scope.cpp`, `calstep_dialog.cpp`, `guiding_assistant.cpp`, `myframe.cpp` and `guider.cpp`. The test fixtures in `crates/tracking/tests/phd2/logs/` are guide logs from PHD2's repository. The golden-vector harness in `tools/phd2-golden/` compiles PHD2's files, fetched at that commit and never committed. SkyCtl is not affiliated with or endorsed by the PHD2 project.

The table in NOTICE.md lists each SkyCtl file and what it derives from, as the Vidoxide table does. We do not contact the PHD2 maintainers for now (D7, not approved).

---

## 2. What exists and what differs today

From the audit (section 3) and the code on main at `6e520f72`:

| Area | Ours today | PHD2 | Stage |
|---|---|---|---|
| Equivalence suite | none: every test checks our own formula on our own simulator (`simguide.rs`) | n/a | 1 |
| RA law | `AxisCorrector`: PHD2's Hysteresis formula, then a 5 px cap | Hysteresis, no px cap | 2 |
| Dec law | simplified Resist Switch (3 signs, fast switch at 3.0 px) | history of 10, fast switch at 3 x min move, signed count >= 3, "getting worse" test, overshot veto, reset on SetAggression | 2 |
| LowPass, LowPass2, ZFilter | absent | present | 2 |
| Image to axes | matrix inverse (`StarCalibration::to_axes`) | angle decomposition `cos(θ − xAngle)`, `sin(θ − xAngle − yErr)` | 2 |
| Pulse length | `-move/rate`, 20 ms minimum pulse, 2500 ms cap | `floor(|x|/rate + 0.5)`, no minimum pulse, cap per axis (default 2500), limit alert after 5 capped moves | 2 |
| Dec mode vs algorithm memory | the clipped move is remembered | the algorithm remembers its own unclipped output | 2 |
| Calibration checks | refusals only (no return, > 25° off perpendicular, too little, too noisy, lost) | advisory alerts: < 4 steps, > 12.5° off perpendicular, RA/Dec rate ratio against cos(dec) > 0.20, change against the previous calibration > 0.20, guide speed changed > 5 %, Dec > 60° | 3 |
| Calibration distance | always 25 px | `ceil(max(25, 20″/scale))` | 3 |
| Min move | 0.15 px both axes, scale ignored | 0.2, or `max(0.1515 + 0.1548/scale, 0.15)` | 4 |
| Guiding Assistant min move | 1.5 x the high-frequency motion | k = 1.28 (< 1.5″/px) or 1.65, RA = 0.65 x Dec, fallback above 1.25″ | 4 |
| Dec aggression | 0.7 (one aggression for both axes) | Resist Switch 1.0 (100 %) | 5 |
| Guiding SNR floor | tracked down to 4, corrected only from 6 | guides down to 3 | 5 |
| Dither | seeded walk in a disc (ADR 0077) | random uniform or square spiral, lock kept inside the frame, algorithms reset | 6 |
| Subframes | none | optional, a box around the star | 7 |
| PPEC, comet lock, manual guide, fast recentre | none | present | L |

What stays ours, above the faithful core (section 8): the calibration refusals, the divergence watchdog, the pier-side rule of ADR 0037, the two-clean-frames gate, the frame-after-pulse rule, the AM3 chunking, the stuck-pulse confirmation and the pulse policy by link.

---

## 3. Architecture of the change

- **A new module `crates/tracking/src/phd2/`** holds the ported code: `algo/{mod,hysteresis,resist_switch,lowpass,lowpass2,zfilter,identity}.rs`, `stats.rs` (the windowed running sums), `output.rs` (transform, `move_offset`, `move_axis`, limit counter), `calcheck.rs`, `smartmove.rs`, `dither.rs` (spiral and reflections). Pure, no clock, no I/O, PHD2's units at the boundary (pixels in, pixels out, integer ms). Each file carries the notice of section 1. It stays in `skyctl-tracking` (no new crate): the star guider is there and the layer map allows it.
- **`trait AxisAlgorithm { fn result(&mut self, input_px: f64) -> f64; fn reset(&mut self); fn min_move(&self) -> f64; fn set(&mut self, p: &AlgoParams) -> Result<(), ParamError>; fn trace(&self) -> AlgoTrace; }`**; `deduce()` only arrives with PPEC (stage L).
- **`StarGuide` keeps its public API** (`step(offset, dec_deg) -> GuideStep`). Inside, `AxisCorrector` is replaced by `Box<dyn AxisAlgorithm>` per axis and the output stage of `phd2::output`. `GuideStep` gains the algorithm trace (Resist Switch `side` and veto reason, Hysteresis `lastMove`) for the log and the tests.
- **A `Faithful` flag in `GuideParams`, tests only.** When set, every layer of section 8 that changes a pulse is off, so the core can be proven identical to PHD2. The engine never sets it; it is not a user setting (see D1).
- **Calibration stays ours** (step calibration with refusals, `starcal.rs`), converted to PHD2's form for the core: `xAngle = atan2(-ra_dir)`, `yAngle = atan2(dec_dir)`, `xRate = rate_1x x speed / 1000` px/ms, `yErr` from the two angles. A faithful port of PHD2's calibration state machine (research round 2 reproduced it byte for byte) is in stage L, not in the faithful core: the owner's list names the sanity alerts only.

---

## 4. Stage 1: the equivalence suite (first, before any guider change)

Goal: PHD2's own numbers as golden cases, real guide logs as replays, and a closed-loop comparison, all running in CI in seconds; today's guider measured against them, so every later stage shows its gain.

### 4.1 Golden vectors: how we get PHD2's exact outputs

**An offline C++ harness in `tools/phd2-golden/`**, the research's method rebuilt:

- `fetch.sh` clones PHD2 at the pinned commit into `tools/phd2-golden/.cache/` (ignored), refuses any other commit or a dirty tree, and checks `sources.sha256` (the 18 files). **PHD2's sources are never committed.**
- The algorithm files (`guide_algorithm_*.cpp`, `guiding_stats.cpp`, `zfilterfactory.cpp`) are compiled **whole and unmodified** against our `shim/phd.h` (about 130 lines: in-memory profile, captured `Debug.Write`, empty GUI stubs, a variadic `wxString::Format`). The mixed files (`scope.cpp`, `mount.cpp`, `myframe.cpp`, `calstep_dialog.cpp`, `guiding_assistant.cpp`) are used through **verbatim line-range extracts** (`extract.sh`, each range with a `#line` directive and its SHA-256 in `ranges.sha256`, so a moved range after a pin bump is noticed) against `shim_cal/phd.h`, which declares `Mount` and `Scope` by hand with `mount.h`'s member names.
- `harness.cpp` reads a scenario (header of parameters, one input per line, `RESET`, `SET k=v`) and prints `input,output,state...` with `%.17g`. Built with `-O2 -ffp-contract=off` (Rust never contracts). The shim and harness are ours (MIT); the README says the build links BSD code.
- **Where it runs:** on a developer machine (`tools/phd2-golden/run.sh`, about 70 s for everything) and in a new **manual workflow** `.github/workflows/phd2-golden.yml` (`workflow_dispatch` only, Ubuntu with clang) that regenerates the vectors and fails if a digest differs from the committed one. It never runs in the fast gate or on main. This makes the oracle reproducible by anyone, not only on the owner's Mac.

**Vectors** (in `crates/tracking/tests/phd2/golden/9174a180/`):

1. **Seeded closed-loop scenarios**, 200 per algorithm x 8 parameter sets (the research's generator: sinusoidal PE 0.5-6.5 px with period 200-600 s, seeing 0.05-0.85 px RMS, drift, 1 % gusts of 8 px, optional Dec backlash, an algorithm reset every 400 frames, 5,000 frames), plus parameter sweeps over PHD2's UI ranges.
2. **Boundary vectors**, because random floats miss boundary bugs (round 1: 0 of 100 mutants caught at `<=` vs `<`): inputs on 0.1 and 0.001 px grids, inputs exactly at min move, 3 x min move, 4 x min move (LowPass2) and their next floats up and down, Resist Switch histories built for `|d| = 3` and equal oldest and newest sums, LowPass2 reject runs of 3 and 4.
3. **State traces:** Resist Switch `side`, Hysteresis `lastMove`, LowPass2 window count and rejects, ZFilter `sumCorr`; the output stage's pulse ms, direction and limit counter.
4. **Output-stage and calibration-check scenarios:** offsets through `camera_to_mount` with non-orthogonal axes (yErr 0°, 5°, 12.25°, 12.75°, 30°) and mirrored cameras; the sanity checks at their edges (3 and 4 steps; 12.25° and 12.75°; ratios 1.19 and 1.21; Dec 59.9° and 60.1°); the calibration distance at 20 scales; the spiral dither's first 200 steps, RA only and both axes; the reflections at the four edges.

**Storage.** Inputs are regenerated in Rust from the committed seeds and parameters (a `Rng` shared with `simguide.rs`; the scenario file carries any noise values, so no RNG has to agree between languages). Per scenario we commit the SHA-256 of PHD2's output and its first 32 lines (for the failure message); the boundary vectors, which are small, are committed whole. Total under 1 MB. The Rust test recomputes, hashes, and on a mismatch prints the first differing line beside the committed head.

**Tolerances.** Hysteresis, Resist Switch, LowPass, LowPass2, the output stage: **bit-exact** (`f64::to_bits` equal). ZFilter: **|Δ| ≤ 1e-12 relative and identical decisions**, because its coefficients depend on the C runtime's complex division (round 2 found Apple's compiler-rt uses FMA there; the port must emulate `fma(a,c,b·d)/fma(c,c,d·d)`, and a GCC or MSVC build of PHD2 differs in the last bits). Anything using `atan2`/`sin`/`cos`: angles within 1e-12 rad, rates within 1e-12 relative, every step count, direction and pulse ms identical. "Identical decision" means zero or non-zero, sign, Resist Switch `side` and the pulse ms after `floor(x + 0.5)`, except where an input lies within 1e-9 of a threshold (listed, never silently skipped).

### 4.2 Real guide logs: which, and the replay harness

**Sources, in order of use:**

1. **PHD2's own 11 logs** (the 3 `dataset` CSVs and 8 `performance_dataset` texts): BSD-3, committed gzipped (about 300 kB) under `crates/tracking/tests/phd2/logs/` with `LICENSE.phd2` beside them. Most use Predictive PEC on RA, so **only their non-PPEC axes are replayable now** (the research replayed 14 axes of 9 logs, 29,800 steps); the PPEC axes wait for stage L. Each axis gets a `.expect.toml`.
2. **Our own PHD2-format logs from real sessions.** The star guider already writes PHD2's v2.5 format (`guidelog.rs`, `engine/star_log.rs`), but **it has never run on a real mount**, so none exists yet. The first come from the stage-H nights. They enter through `skyctl-guidelog fixture` (PR 1.4): cut to a window starting at a reset point; strip the equipment-profile name, camera and mount names if `--anon-names`, any serial number, lock and star positions are kept (they are pixels, not a place); times shifted to 2000-01-01 keeping the local hour; header lines checked against an allow-list (no latitude, longitude, site name, host name, address or token; the test refuses a fixture with a line outside the list). Under 200 kB each.
3. **A night of stock PHD2 on the owner's rig: not planned (D5, not approved, 2027-01-01).** There is no same-night stock-PHD2 baseline for now. If the owner later agrees, its anonymised logs enter as fixtures and give the on-sky gate a PHD2 comparison; until then the fixtures are PHD2's own 11 logs and our own logs (item 2), and the comparison with PHD2 is the golden vectors and the simulator comparison of 4.3.
4. **Public PHD2 logs from forums:** **not used** unless the uploader grants CC0 or BSD in writing; a log posted on a forum carries no licence. Listed as a later option only.

**The replay harness** (`crates/tracking/tests/phd2_replay.rs`, `harness = false` with `libtest-mimic`, so each fixture is a named test):

- `phd2::log::import(text) -> ImportedLog`: reads the v2.5 header per section (`xAngle`, `xRate` px/s, `yAngle`, `yRate`, algorithms and their parameters, max durations, Dec mode, BLC, pier side, declination), `Guiding parameter change` lines (percent values /100), `INFO: DITHER`, `SET LOCK POSITION`, `RESUME` (reset points), `DROP` rows (skipped), and each step row (`RARawDistance`, `DECRawDistance` in; `RAGuideDistance`, `DECGuideDistance`, `RADuration`, `RADirection`, `DECDuration`, `DECDirection` out).
- **Open loop (the default):** feed the raw distances to the algorithm built from the header, compare the outputs with the logged ones. Tolerance **0.0015 px** (the logs have 3 decimals) and **≥ 99.5 % decision agreement**, the pulse ms within the log's rounding. Every disagreeing step is listed with its cause (rounding at min move, a parameter change logged out of order, an old PHD2's recentre rows); the research's 0.27 % are the expected residue. A log is a regression and plausibility oracle, never the exact one (that is 4.1).
- **Transform check:** logged `dx, dy` through our `camera_to_mount` against the logged raw distances (research: 14,406 of 14,407).
- **Closed loop (counterfactual, `approx`):** the unguided error is the measured error plus the logged pulses' effect through the calibration; the new pulses are added back. For comparing tunings on real drift and PE; never a pass/fail gate.
- The `.expect.toml` vocabulary is the design note's section C.2, restricted at first to: `compare_logged`, `agreement`, `pulse_*_ms` at a step, `state` at a step, `no_pulse_when = "lost"`, RMS over a range. A fixture needs an `about` line and its `source`.

### 4.3 The simulator model for the closed-loop comparison

Two simulators, for two questions:

- **Lockstep world (equivalence of the loop).** A pixel-space mount model identical in C++ (the harness) and Rust (test code): `position = p0 + w x (net West ms) + n x (Dec gear output ms) + drift x frame + noise[frame]`, East pulses counted `eastScale` times, a Dec dead band of `blMs` ms, South counted `decScale` times, a flip that negates `w` (and `n` where the Dec output reverses). Noise values come from the scenario file. Both sides drive the same algorithm and output stage; their traces (every pulse ms, direction, state) must be **byte-identical**. Scenarios: 60 (calm, PE-dominated, seeing-dominated, gusts, Dec backlash with and without Resist Switch, cloud dropouts, a flip with and without Dec reversal, a wrong calibration sign, a mount that ignores pulses under 50 ms).
- **Image world (performance on our whole path).** The existing `SimGuideCamera` (seeded stars, centroiding, hot pixels, cloud), extended to PHD2's simulator defaults (`gear_simulator.cpp:111-198`) so the two speak the same units:
  - **Seeing:** Gaussian jitter of 2.0″ FWHM (σ = 0.85″), per frame, independent per axis; plus a wind mode of 1 % gusts of 8 px.
  - **Periodic error:** 5″ amplitude sine, period 480 s (PHD2's default worm), plus a second harmonic of 2″ at 240 s in the "custom" scenario.
  - **Backlash:** Dec dead band of 3″ (and 10″, 30″ scenarios), with stiction in one scenario.
  - **Dec drift:** 0.5″/min (polar error of about 7′ at the equator), and 2″/min in the "bad polar" scenario; RA drift 0.2″/min.
  - **Timing:** exposures of 1, 2 and 4 s; pulses take effect over their length (not at once as today: `simguide.rs` applies a pulse instantly, which hides the frame-after-pulse rule), guide speed 0.5x sidereal, image scale 1.2, 2.5 and 4″/px.
  - **Metrics per run** (10 minutes after a 60 s start): RA, Dec and total RMS in arcseconds, peak, pulses per minute, lost frames, settle time after a dither. Each scenario runs our old guider (the stage-1 baseline, kept as `legacy` in test code until stage 5 is merged) and the new core, same seed.

### 4.4 PRs of stage 1

| PR | Content | Tests | Size |
|---|---|---|---|
| **1.1** `tools/phd2-golden/` and the licence files | `fetch.sh`, `sources.sha256`, `extract.sh`, `ranges.sha256`, both shims, `harness.cpp` (algorithms, output stage, calibration checks, calstep, smart min move, GA min move, spiral, reflections), `run.sh`, `phd2-golden.yml` (manual), `LICENSE.phd2`, the NOTICE.md section (marked "in progress" until a ported file exists), README. No Rust. | the workflow run once on the PR branch, its artefact = the vectors | medium |
| **1.2** the vectors and the Rust golden runner | `crates/tracking/tests/phd2/golden/9174a180/` (seeds, parameters, digests, heads, boundary files); `tests/phd2_golden.rs` runs a `Candidate` per algorithm. Today only `legacy` (our `AxisCorrector`) exists: each golden test runs in **report mode** (writes agreement numbers to `target/phd2/report.json`, asserts nothing) until stage 2 turns it into an exact assertion per algorithm | the runner's own unit tests; a deliberately broken digest fails | medium |
| **1.3** the log importer and replay | `phd2::log::import`, open-loop and transform replay, `.expect.toml` subset, the 11 logs gzipped with `LICENSE.phd2`; the baseline of `legacy` recorded per axis (expected well under 99.5 % on Resist Switch axes) | one named test per fixture; importer fuzz corpus from the fixtures (weekly job, not the fast gate) | medium |
| **1.4** the image world and the anonymiser | `simguide.rs`: PHD2's defaults, pulses over time, the scenario table; `tests/phd2_closed_loop.rs` with the lockstep world (needs 1.1's C++ world for the traces) and the image world; `skyctl-guidelog fixture` (a `--bin` of the tracking crate or a script) with the allow-list check | the lockstep traces of `legacy` vs the harness running PHD2's algorithms show the expected differences; the anonymiser refuses a header with a site line | medium |

**Acceptance of stage 1:**
- `run.sh` rebuilds every digest from a clean clone on macOS and on the workflow's Ubuntu (identical digests except ZFilter, whose Linux digests are kept separately if they differ, with the difference measured and ≤ 1e-12 relative).
- The Rust suite runs in **under 5 s** of the fast gate; the boundary set holds at least one vector exactly on each threshold listed in 4.1.
- The harness itself agrees with the research's recorded results: Hysteresis and Resist Switch, 200 scenarios x 8 parameter sets, 1,000,200 steps generated; the 9 logs replay through the harness's algorithms with ≥ 99.5 % decision agreement and ≤ 0.0015 px.
- The baseline report for `legacy` is committed in the PR body (RMS per image-world scenario, agreement per log axis). No guider behaviour changes.

---

## 5. Stage 2: PHD2-exact algorithms and output stage

| PR | Content | Depends on |
|---|---|---|
| **2.1** the trait, Hysteresis, Resist Switch, output stage | `phd2/algo/{mod,hysteresis,resist_switch,identity}.rs`, `phd2/output.rs` (angle transform, `floor(x + 0.5)`, no minimum pulse, cap per axis in ms, the limit counter and its alert after 5 capped moves in one direction, Dec mode applied after the algorithm with the algorithm keeping its unclipped output); `StarGuide` uses them; `GuideStep` carries the trace; the guide log writes PHD2's exact `RAGuideDistance`/`DECGuideDistance`. The legacy 5 px cap and 20 ms minimum move to the safety layer (section 8). **Defaults unchanged in this PR** except where the algorithm needs them (stage 5 changes the numbers). | 1.2, 1.3 |
| **2.2** LowPass2 and LowPass (built: PR "PHD2 parity 2.2") | `stats.rs` with PHD2's running sums added and subtracted in PHD2's order (a recomputed fit differs in the last bits); LowPass's median of 11 | 2.1 |
| **2.3** ZFilter (built: PR "PHD2 parity 2.3"; the coefficients are derived, so the tolerances are 1e-10 and not 1e-12, see the PR) | `zfilter.rs` with the filter design (bilinear transform with pre-warp, Bessel or Butterworth by `4 x expFactor < 6`), the complex-division emulation, rebuilding and resetting on a parameter change | 2.1 |
| **2.4** algorithm choice per axis | settings v2 (section 9), the API (`PUT /api/guide/settings` accepts `ra.algorithm`, `dec.algorithm` and their parameters, PHD2's names and ranges), the engine wiring, `docs/reference/api.md`, api-shapes goldens; UI after the mockup (section 10) | 2.1 to 2.3, mockup M1 |

**Tests:** the golden runner asserts exactness per algorithm as each lands; 10 boundary mutants per algorithm (`<` vs `<=` at min move, the fast-switch factor 3.0 vs 3.01, `|d| < 3` vs `<= 3`, "not getting worse" `<=` vs `<`, LowPass2's `4 x minMove`, reject count `> 3` vs `>= 3`, ZFilter's corner 6, `floor(x + 0.5)` vs `round`, the cap `>` vs `>=`, the limit count 5) run as a test-only mutation check: each mutant must make at least one vector fail (a table in the test, the mutant applied through a test-only parameter, not by editing source); the lockstep world; the image world; every existing `starguide` and engine star-guide test still passes or is changed in the PR with the reason.

**Acceptance of stage 2:**
- Hysteresis, Resist Switch, LowPass, LowPass2 and the output stage **bit-exact** on all golden vectors (at least 1,000,000 steps per algorithm including the boundary sets); ZFilter within 1e-12 relative with identical decisions.
- Every mutant of the list is caught by at least one vector.
- The 11 logs: **≥ 99.5 % decision agreement and ≤ 0.0015 px** on every non-PPEC axis; transform 14,406 of 14,407 or better; every residue listed with its cause in the fixture's `.expect.toml`.
- Lockstep world: traces **byte-identical** to the harness on all 60 scenarios.
- Image world (safety layer on, as the engine runs): **total RMS not worse than the `legacy` baseline by more than 5 %** on any scenario, and better on the Dec-backlash and gust scenarios (the faithful Resist Switch's purpose). If a scenario is worse, the PR says why before it merges.

---

## 6. Stages 3 to 7

### Stage 3: calibration sanity alerts (PR 3.1, one PR; UI after mockup M2)

- **Port** `scope.cpp:890-1007` as `phd2/calcheck.rs`, fed with our calibration converted to PHD2's form: fewer than 4 RA steps or 0 < Dec steps < 4; axes more than 12.5° from perpendicular; with the declination known, |dec| ≤ 60° and Dec compensation on, `|cos(dec) − xRate x (decSpeed/raSpeed) / yRate| > 0.20`; otherwise against the previous calibration at the same scale with an xAngle within 5°, `|1 − oldYRate/newYRate| > 0.20`. At every guiding start (`mount.cpp:1253-1410`): guide speeds changed by more than 5 % since the calibration; a calibration made above 60° of Dec ("recalibration is needed", no compensation).
- **Calibration distance** `ceil(max(25, 20″/scale))` px and PHD2's step calculator as the suggested step (our step stays 0.5x sidereal sized to the distance; the calculator's number feeds the "< 4 steps" alert meaningfully).
- **Alerts are advice, as in PHD2.** They never refuse. **Our refusals stay** (no return, > 25° off perpendicular, too little, too noisy, lost) as the safety layer. An alert is an event (`guide_cal_alert` with a code and numbers), a status-bar message from `messages.en.json` (`notice.guide_cal_*`, en/es/fr), a line on the calibration in the Guiding card and the guide camera Inspector, and the `Last Cal Issue` of the guide log's header.
- Also closes the audit's **HIGH** gap (audit 3.1): `cmd_star_guide_start` compares `cal_info.side` with `pier_side_now()` and turns over the loaded calibration after a flip (or refuses, per ADR 0037), with an engine flip test with the guide camera. This is our rule, not PHD2's, and it belongs here because the alerts read the same side record. (If the overnight guiding batch fixes it first, this PR only adds the alert.)
- **Acceptance:** each alert fires on its edge vector and not on its twin (3/4 steps, 12.25°/12.75°, 1.19/1.21, 59.9°/60.1°, 4.9 %/5.1 %), with the same codes and numbers as the harness extract; no alert on the 20 clean simulator calibrations of `starcal`'s tests; the flip test guides the right way after a flip on the simulator.

### Stage 4: a min move that follows the image scale (PR 4.1)

- `phd2/smartmove.rs`: `max(0.1515 + 0.1548/scale, 0.15)` px, `scale` in ″/px of the guide camera (0.2 when the optics are unknown, as PHD2; our calibration already refuses without optics, so in practice the scale is known).
- **"Auto" is a state of the setting**, not a number copied once: a min move left on Auto follows the scale when the guide optics or binning change. A number the person typed stays. Shown as *Auto (0.28 px at 1.20″/px)* (mockup M1).
- **Guiding Assistant** recommendations become PHD2's: seeing = min(Dec σ, drift-corrected RMS) over sliding 2-minute windows, Dec = `max(round(seeing x k/0.05 + 0.5) x 0.05, 0.05)` with k = 1.28 below 1.5″/px else 1.65, RA = `max(0.1, 0.65 x Dec)`, both back to the smart default when `scale x Dec > 1.25″`; the high-frequency measure moves to PHD2's 1 s high-pass (`α = 1/(1 + max(1, exposure))`). The Assistant's backlash and Dec-mode advice stay ours (they are decided, 2026-12-23).
- **Acceptance:** the smart default bit-exact against the harness at 20 scales from 0.2 to 10″/px; the GA formula bit-exact on 50 synthetic measurement series (through the extract of `guiding_assistant.cpp:1144-1279` if it builds headless, otherwise against the transcribed spec and stated so); image world at 1.2, 2.5 and 4″/px: total RMS with Auto not worse than with the old 0.15 px by more than 3 %.

### Stage 5: PHD2's defaults (PR 5.1; migration in the same PR)

| Setting | Ours | PHD2 (`file:line` at the pin) | New default |
|---|---|---|---|
| RA algorithm | Hysteresis-like | Hysteresis (`scope.cpp:44-55`) | Hysteresis |
| RA aggression | 0.7 | 0.7 (`guide_algorithm_hysteresis.cpp:42-46`) | 0.7 |
| RA hysteresis | 0.1 | 0.1 | 0.1 |
| Dec algorithm | simplified Resist Switch | Resist Switch | Resist Switch |
| **Dec aggression** | **0.7** | **1.0** (`guide_algorithm_resistswitch.cpp:207-232`) | **1.0** |
| Resist Switch fast switch | at 3.0 px | on, at 3 x min move | on |
| **Min move** | **0.15 px** | **0.2, or the smart default** | **Auto** (stage 4) |
| Max move per frame | 5 px | none | off in the core; safety layer (D2) |
| Minimum pulse | 20 ms | none | none |
| Max RA and Dec duration | 2500 ms, one value | 2500 ms each (`scope.cpp:47-51`) | 2500 ms each, range 50-8000 (with the link policy of section 8 on top) |
| Dec mode | Auto | Auto | Auto |
| Dec compensation limit | cos clamped at 0.2 | off above 60° of calibration Dec (`scope.cpp:68`) | PHD2's, with the stage-3 alert |
| Guiding SNR floor | corrected from 6 | 3 (`star.cpp:366`) | 3 for correcting, 6 for choosing stars (D3) |
| Search region | fixed | 15 px (`guider.cpp:225-238`) | 15 px |
| Backlash compensation | off | off | off |
| Dither amount, mode | ADR 0077 walk | 1.0 x scale, random | stage 6 |
| Settle | 1.5 px, 10 s, 60 s | the caller's (NINA's 1.5, 10, 60) | unchanged |

- **Acceptance:** a test pins the defaults table above (with the `file:line` in a comment); the migration fixtures of section 9 give the expected v2 files; image world: total RMS with the new defaults not worse than stage 4's by more than 3 % on any scenario, and the Dec backlash scenario better (Dec aggression 1.0 with Resist Switch is PHD2's design).

### Stage 6: spiral dither (PRs 6.1, 6.2; UI after mockup M3)

- **6.1 the core** (built, PR 6.1; the engine takes the pattern as a command field, the choice and the UI are 6.2): `phd2/dither.rs` ports the square spiral (`myframe.cpp:2017-2068`: reset at every guiding start, the step `amount x (−1, 0 or 1)` per axis, turning when `x == y`, or `x > 0 && x == −y`, or `x <= 0 && y == 1 − x`; RA only gives 0, 1, −1, −2, 2, 3, ...), **in mount-axis pixels**, the amount times the dither scale. The lock position moves through PHD2's mount-to-camera transform (xAngle only, mirrored when |yErr| > 90°) and **tries the four reflections** (+,+), (−,+), (+,−), (−,−), taking the first that leaves the lock at least `searchRegion + 1` from every edge, else the one farthest from the edge. **The algorithms are reset on a dither** (PHD2's `NotifyGuidingDithered`), which we do not do today. The Dec-mode rule: a dither is RA only when the Dec mode is Off; with North or South and a settle requested, Dec dithers and the mode is Auto until the settle ends (`phdcontrol.cpp:174-196`).
- **6.2 the choice** (built, PR 6.2; the screenshots beside M3 are in `built-phd2-stage6-2027-01-02/`): dither mode *Walk* (ADR 0077, seeded, today's default), *Random* (PHD2's uniform, from our seeded RNG so it is reproducible and logged) and *Spiral*; in the plan's dither settings (Sequence) and the Guiding card; the plan document and `docs/guide/` updated; ADR 0077 gets an addendum.
- **Acceptance:** the first 200 spiral offsets, RA only and both axes, bit-exact against the harness; the reflections' choice identical on 40 edge vectors; engine test: a spiral dither during a plan moves the lock, the algorithms restart, the guider settles by measurement (1.5 px, 10 s) within 60 s on the simulator, and the walk and random modes replay the same seeds as before.

### Stage 7: subframes (PRs 7.1, 7.2; UI small, screenshots with M1's style)

- **7.1 the engine:** with *Use subframes* on, the guide camera reads a box around the lock position of side `2 x searchRegion + margin` (PHD2's rule, specified from `guider.cpp`/`guider_multistar.cpp` and the camera's subframe handling before porting), aligned to the driver's ROI limits (`RoiLimits`, `centred_roi` in `engine/guide_camera.rs`); the **full frame** is read when the star is lost, at the start, for calibration start, after a dither that moves the lock out of the box and for the guide picture every Nth frame (the picture in the Guiding card must not become a tiny box; N decided in M4). Multistar needs the full frame: with multistar on, subframes are greyed with the reason (PHD2 does the same). `SimGuideCamera` learns ROI reads.
- **7.2 the setting:** a switch under the guide camera's Advanced, greyed with its reason where the driver reports no ROI.
- **Acceptance (simulator):** total RMS with subframes within 2 % of full frame on 3 image-world scenarios; bytes read per frame down by at least 10x on a 1280x960 sensor; a lost star goes to full frame on the next frame and guiding resumes within 2 frames of the star's return; a dither to 3 px from the edge keeps the lock inside; the ROI is cleared when guiding stops. On hardware: the ROI change latency per driver (stage H).

---

## 7. Stage L: later (not in the faithful core)

Listed so nothing is lost; each needs the owner's go.

- **Predictive PEC** (the Gaussian-process guider, RA only): an Eigen-free GP in Rust (`nalgebra`), injected time, tolerance oracle (predictions within 1e-9 px, identical decisions away from min move), the harness extended with Eigen and a fake clock; unlocks the PPEC axes of PHD2's 11 logs.
- **Comet lock** (lock-position shift at a rate), **manual guide pulses**, **fast recentre** after a dither (recovery moves outside the algorithms, steps of 0.7 x search region until under 0.5 px).
- **Faithful calibration state machine** (`scope.cpp:1224-1806`: 750 ms steps, backlash clearing with 3 counted moves, NUDGE_SOUTH, parity): research round 2 reproduced it byte for byte; today we keep ours.
- **PHD2's adaptive backlash law** (`backlash_comp.cpp`, +10 % / −20 %, floor and ceiling, history of 10), **the mass checker** (45 s upper median, water marks), **the jump checker**, **the settle error smoothing** (`avg += 0.3 x (d − avg)`), PHD2's **Star::Find** (harnessed byte for byte in round 2) against ours.
- **Pulse cadence:** PHD2 exposes after the pulse; we skip frames that began before the pulse ended + 0.3 s (audit 3.1). To be measured on hardware before changing.

---

## 8. Keeping our rules

The faithful core is the algorithm and output stage. Around it sits **the safety layer**, on in the engine always, off only in the `Faithful` test mode. Each item, and what it does to PHD2's output:

| Rule | Where | Effect on the faithful output |
|---|---|---|
| **AM3: a guide command lasts 3 s at most** | the pulse path (`plan_pulses`, `Mount::guide_for`, `MAX_PULSE_CHUNK` 2.5 s) | none on the decision: a pulse up to the cap (2500 ms default, up to 8000 ms) is sent as re-issued chunks of at most 2.5 s; the algorithm's output is unchanged |
| **Stuck-pulse confirmation** (ZWO driver, 5 s window, `guide_pulse_stuck`) | driver, below the guider | none; never removed |
| **Pulse policy by link** (#540 / #1276, "Real-length pulses", merged in #1429 for the solar guider) | the star guider does **not** follow it yet: it sends up to 2.5 s over Bluetooth | stage 2.1 applies the decided policy to the star guider: **over Bluetooth, each axis's pulse is capped at 400 ms** (the limit counter counts it, so PHD2's "limit reached" alert tells a user whose mount needs longer pulses); over USB, real length. The cap is outside the algorithm, which keeps its unclipped output as PHD2 does with its own cap. D4 accepted |
| **Planet guiding** (#773) | solar guider, `Baseline::Planet` | untouched: no PR here edits `guiding.rs` or `engine/guide.rs` |
| **Never act on a single measurement** | the star guider's gates: 2 clean measured frames before the first pulse and after a loss; a frame whose exposure began before the pulse ended is not acted on; no pulse while lost; mass change rejection | kept. After the gate, PHD2's algorithms act on every frame, as our star guider already does; Resist Switch and Hysteresis are themselves the filter over single frames. The 5 px per-frame cap (`max_move_px`) is kept in the layer as an outlier guard unless the owner drops it (D2). The faithful-mode tests prove the core; the image-world tests run with the layer on |
| **Divergence watchdog, trend rule** | `starwatch.rs` | kept (PHD2 has none; it caught #304 on the solar side) |
| **Calibration refusals and the pier side (ADR 0037)** | `starcal.rs`, `star_calstore.rs` | kept; PHD2's alerts are added beside them (stage 3) |
| **Sun guard, limits, stops (ADR 0030)** | engine | untouched |

---

## 9. Migration of saved guide settings

Today `starsettings.rs` saves one `Settings` per (guide camera, mount) context in `config.json` (`dec_mode`, `backlash_ms`, `backlash_adjust`, `min_move_px {ra, dec}`, one `aggression`, `advanced {ra_hysteresis, dec_resist_switch, max_move_px}`, `dec_side`), with every field written, so a saved value cannot tell "chosen" from "the default at the time".

**Settings v2** (`"v": 2` in each entry): per axis `{ algorithm, params }` where every parameter is `Option` (absent = follow the current default, so a future default change reaches it), min move `"auto"` or a number, `max_ra_ms`, `max_dec_ms`, `dither_mode`, `subframes`. **Migration on first load, in memory, written back only when the person next saves** (the old entry stays readable by an older version for a rollback, ADR 0098):

| v1 field | v2 |
|---|---|
| `aggression` 0.7 (the old default) | RA aggression absent (0.7), Dec aggression absent (**1.0**) |
| `aggression` any other value | RA aggression = that value; Dec aggression = that value (the person chose it for both) |
| `advanced.dec_resist_switch` true | Dec algorithm Resist Switch |
| `advanced.dec_resist_switch` false | Dec algorithm Hysteresis, hysteresis 0, aggression as above |
| `advanced.ra_hysteresis` 0.1 / other | absent / that value |
| `min_move_px` 0.15 (the old default) | `"auto"` |
| `min_move_px` other | that number |
| `advanced.max_move_px` 5 / other | the safety layer's cap, absent / that value |
| `dec_mode`, `dec_side`, `backlash_ms`, `backlash_adjust` | unchanged |

- **The risk:** a person who typed exactly 0.7 or 0.15 on purpose is moved to the new default. It is the only way to tell, the old defaults were the starting values most people never touched, and the change is announced. This rule is **owner decision D1**.
- **Announcement:** one info line in the status bar the first time guiding starts after the update, *Guiding now uses PHD2's settings: Dec aggressiveness 100 %, min move Auto. Your own values were kept.* (a key with parameters), and the release notes. No nagging afterwards (owner rule).
- **No switch and no "PHD2 profile" (D1, accepted 2027-01-01).** PHD2's behaviour is simply the guider; the old laws are not kept as a user mode (they stay in test code as `legacy` until stage 5 merges, then are deleted), and there is no switch back. The per-axis algorithm choice is the only new choice, in Advanced, as in PHD2. The rollback of ADR 0098 remains the only way back.
- **API:** `PUT /api/guide/settings` accepts the v1 shape for one release (mapped as above, with a `deprecated` field in the answer) and the v2 shape; `GET` answers v2. No new route: PR 2.4 rewrites the route's description in `crates/server/data/api-routes.json` (today it gives `aggression` 0.1..1 and the v1 body; PHD2's Hysteresis takes 0..2), regenerates `docs/reference/openapi.json` (`UPDATE_OPENAPI=1 cargo test -p skyctl-server openapi`), and updates `docs/reference/api.md` and the api-shapes goldens.
- **Fixtures:** six v1 entries (all defaults; custom aggression; Resist Switch off; custom min move; custom max move; an entry with an unknown field) with their expected v2, in `starsettings.rs` tests.

---

## 10. UI changes and mockups

The design language is binding (DESIGN.md, `docs/project/design/deepsky.md`, ui-guidelines "Deep-sky UX rules"). **One docs PR of mockups (M1 to M4) comes before any UI PR** and waits for the owner's approval ([mockups-phd2-parity-2027-01-01/](mockups-phd2-parity-2027-01-01/README.md), issue #1445, drawn 2027-01-01, not yet approved); the built screens are then compared at 1180 x 820 in each UI PR, with every difference listed.

| Mockup | Screen | What changes | Needed before |
|---|---|---|---|
| **M1** | Guide camera Inspector, *Corrections* block (`deepsky/devices/GuideCorrections.tsx`, approved as [guiding-assistant/06](deep-sky/guiding-assistant/06-guide-settings.html)) | per axis: *Algorithm* (RA: Hysteresis, LowPass, LowPass2, Z-Filter; Dec: Resist Switch, Hysteresis, LowPass, LowPass2, Z-Filter) and only that algorithm's parameters with PHD2's names, ranges and units (percent for aggressiveness and hysteresis); min move with *Auto (0.28 px at 1.20″/px)*; max RA and max Dec duration; the subframes switch (stage 7). Default view unchanged in size: the algorithm rows sit in Advanced | PR 2.4, 4.1, 5.1, 7.2 |
| **M2** | Guiding card and the Inspector's calibration line | one alert line under the calibration (*Axes 14° from square*, *RA rate off by 24 % for this declination*), a shape and a word, never a colour alone; the status-bar message | PR 3.1 |
| **M3** | Sequence's dither settings and the Guiding card's *Dither now* | *Dither pattern*: Walk, Random, Spiral; RA only follows the Dec mode (greyed with its reason) | PR 6.2 |
| **M4** | Guiding card picture with subframes | how the picture looks when only a box is read (the last full frame with the box drawn, refreshed every Nth frame) | PR 7.1 |

All texts in en, es and fr with French typography; the tour and glossary get terms for *Resist Switch*, *min move (Auto)* and *Dither pattern* (`glossary.json`), `docs/guide/` pages updated. A phone shows none of these (the deep-sky phone is status only).

---

## 11. Order, dependencies and sizes

```
1.1 ─┬─ 1.2 ─┬─ 2.1 ─┬─ 2.2 ─┐
     │       │       ├─ 2.3 ─┼─ 2.4 (needs M1) ─┬─ 5.1 (needs 4.1) ─┬─ 6.1 ─ 6.2 (needs M3)
     ├─ 1.3 ─┘       ├─ 3.1 (needs M2)          │                  └─ 7.1 ─ 7.2 (needs M1, M4)
     └─ 1.4          └─ 4.1 ────────────────────┘
mockups M1-M4 (docs PR) in parallel with stage 1
```

- 1.2, 1.3 and 1.4 can be built in parallel after 1.1. 2.2, 2.3, 3.1 and 4.1 in parallel after 2.1. UI PRs are serial (the deep-sky layout rule: no parallel web work).
- 14 code PRs plus one mockup PR. Each is a fast-gate PR; 2.1 and 5.1 touch the engine's guide path and the pulse policy: label them `ci:full` (mount motion).
- Effort, from the research's revised estimates adjusted to this scope: stage 1 about 1.5 person-weeks, stage 2 about 1.5, stages 3 to 5 about 1.5 together, stage 6 about 0.5, stage 7 about 1, the mockups about 0.5. About **6.5 person-weeks** of agent work, weather excluded.

---

## 12. Hardware checks left at the end (stage H)

Added to `docs/project/hardware-checklist.md` in PR 5.1, run when the sky allows:

1. **The on-sky gate (plan-1.0 phase 5), our own criteria (D5 not approved):** with no same-night stock-PHD2 baseline, the gate is our own RMS criteria on the star guider: total RMS at or under the Guiding Assistant's predicted floor for the rig's seeing and scale plus 25 %, the Dec and RA RMS each within the image-world simulator's figure for the same scale and exposure (stage 1.4) plus 25 %, no lost star and no limit-reached alert in 30 minutes, and PHD2's 11 logs and our own logs as the replay references. **Pending a PHD2 comparison night:** if the owner later agrees to one (alternating 30 minutes of stock PHD2 and SkyCtl on the same target, SkyCtl's total RMS within 15 % of PHD2's, both logs kept as fixtures), it replaces these criteria. Fixed numbers are confirmed in the stage-H issue before the first night.
2. A calibration on a real mount with each alert's numbers read out; a calibration near Dec 60° and one after a guide-speed change.
3. The star guider over **USB and over Bluetooth on the AM3**: pulses per link as set, stuck pulses counted (baseline: about 0 over USB, 3 to 6 % over Bluetooth for the solar guider), the limit-reached alert over Bluetooth.
4. A meridian flip with the star calibration loaded: guiding resumes the right way on the AM3 (no pier side reported) and on a mount that reports one.
5. Resist Switch and Dec backlash on a real Dec gear with play; backlash compensation off and on.
6. A spiral dither series during a real plan: settle times, the lock staying in the frame.
7. Subframes on ZWO, ToupTek, QHY and Player One guide cameras: ROI change latency, frames lost on the switch to full frame and back.
8. The smart min move at the rig's real scale against the Guiding Assistant's recommendation on the same night.
9. Our own PHD2-format log opened in PHD2 Log Viewer (the audit: never tried).

---

## 13. Decisions for the owner

| # | Decision | Owner's answer (2027-01-01) and the recommendation it answered |
|---|---|---|
| **D1** | Migration rule: a saved value equal to the old default (0.7, 0.15, 0.1, 5 px) is treated as "not chosen" and moves to the new default; no user switch or profile back to the old laws | **Accepted.** No switch back (no "Reset to PHD2 defaults" button is owed by this decision; the ADR 0098 rollback stays). Was: Accept; add *Reset to PHD2 defaults*, rely on the ADR 0098 rollback for a way back |
| **D2** | Keep the 5 px per-frame cap as a safety-layer outlier guard (PHD2 has none) | **Accepted**, 10 px. Was: Keep it, raised to 10 px, as part of "never act on one measurement"; report it in the log when it cuts |
| **D3** | Guide on frames with SNR 3 to 6 (PHD2 guides down to 3; today we track them and never correct, silently) | **Accepted**, from SNR 3. Was: Correct from SNR 3 as PHD2, keep 6 for choosing stars, say so in the log |
| **D4** | Apply the #540 link policy to the star guider: 400 ms per axis over Bluetooth, real length over USB | **Accepted.** Was: Accept (it is the decided policy; today the star guider sends 2.5 s over Bluetooth) |
| **D5** | A night of stock PHD2 on the owner's rig, its logs committed anonymised as the first real fixtures | **Not approved (2027-01-01).** No night with stock PHD2 for now; the on-sky gate uses our own RMS criteria (section 12), marked pending a PHD2 comparison night if the owner later agrees |
| **D6** | ZFilter: port it, although its filter design derives from mkfilter, which has no licence text of its own | **Accepted in a changed form.** Port ZFilter's structure; compute its filter coefficients with our own code from the textbook formulas (no mkfilter code), tested against PHD2's numbers. Was: Port it with the attribution (it is published under Ken Self's BSD notice); or drop ZFilter from the core if the owner prefers zero doubt |
| **D7** | Tell the PHD2 maintainers about the port and the use of their logs | **Not approved (2027-01-01).** Do not contact the PHD2 maintainers |
| **D8** | Dither default: keep the ADR 0077 walk as the default, with Random and Spiral as choices | **Accepted.** The ADR 0077 walk stays the default; PHD2's spiral and random become options. Was: Keep the walk as default (it is decided and seeded); PHD2's Random is one click away |

---

## 14. Issues to open (one per stage; not created by this PR)

1. Star guider: PHD2 equivalence suite (golden vectors from PHD2's code, guide-log replay, closed-loop comparison)
2. Star guider: PHD2-exact Hysteresis, Resist Switch, LowPass, LowPass2, ZFilter and output stage
3. Star guider: PHD2's calibration sanity alerts and the flip check of the loaded calibration
4. Star guider: min move that follows the image scale, and PHD2's Guiding Assistant recommendations
5. Star guider: PHD2's defaults and the migration of saved guide settings
6. Star guider: spiral (and PHD2 random) dither, lock kept in the frame, algorithms reset
7. Star guider: subframes on the guide camera
8. Star guider: PHD2 parity mockups (Corrections, calibration alerts, dither pattern, subframes)
9. Star guider: later PHD2 features (Predictive PEC, comet lock, manual guide, fast recentre)
10. Star guider: PHD2 parity on real hardware (the on-sky gate within 15 % and the checks of stage H)
