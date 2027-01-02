# tools/phd2-golden: PHD2's own numbers, for the star guider's equivalence tests

A developer and test tool (not shipped in any package). It compiles PHD2's guide-algorithm sources and prints what they
compute, so the Rust port of the star guider (`docs/project/phd2-parity-plan-2027-01-01.md`, stage 1 and 2) can be proven
identical to PHD2 instead of to our own idea of it.

**PHD2's source is never committed.** `fetch.sh` downloads it at run time, at the commit in `pin.txt`
(`9174a18034f2423a5365bffea421b282a08f280c`), into `.cache/` (ignored), and refuses any other commit, a dirty tree or a file
whose SHA-256 differs from `sources.sha256`. PHD2 is BSD-3-Clause (`LICENSE.phd2` at the repository root); this harness
links that code into a local executable that is not distributed. The shim, the harness and the scripts are SkyCtl's own (MIT).

## Use

```sh
tools/phd2-golden/run.sh             # fetch, build, regenerate every vector, compare with expected/
tools/phd2-golden/run.sh --update    # a deliberate act: rewrite expected/ (the diff is the review)
tools/phd2-golden/.cache/phd2-golden gen <dir>   # just write the vectors
tools/phd2-golden/.cache/phd2-golden run < scenario.txt   # one scenario
```

About 15 s on a laptop; needs `git` and a C++17 compiler (`CXX`, default `c++`). The manual workflow
`.github/workflows/phd2-golden.yml` (`workflow_dispatch` only, never part of `CI passed`) does the same on Ubuntu with clang.

## What is compiled, and how

- **Whole and unmodified** (copied byte for byte next to `shim/phd.h`, so that `#include "phd.h"` is ours):
  `guide_algorithm.cpp`, the Identity, Hysteresis, Resist Switch, LowPass, LowPass2 and ZFilter algorithms,
  `guiding_stats.cpp`, `zfilterfactory.cpp`. `shim/phd.h` gives them an in-memory profile, a captured `Debug` log and empty
  GUI stubs in place of wxWidgets.
- **Verbatim line ranges** (`ranges.txt`, cut by `extract.sh` with a `#line` directive; `ranges.sha256` notices a range that
  moved): the spiral dither (`myframe.cpp`), the calibration distance and step calculator (`calstep_dialog.cpp`), the
  calibration sanity checks (`scope.cpp` `SanityCheckCalibration`) with the structs they use (`mount.h`), the pixel scale
  (`myframe.h`) and `degrees`/`radians`/`norm_angle` (`image_math.h`). A different extract is a pin bump: update `pin.txt`,
  `sources.sha256`, `ranges.txt` and `ranges.sha256` and show the changed digests.
- Built with `-O2 -ffp-contract=off` (Rust never fuses a multiply-add). The harness reads the algorithms' private state
  (`#define private public`) to print their state traces.

## Vectors (`run.sh` writes them to `.cache/out/`)

| Name | What |
|---|---|
| `loop-<algorithm>-NNN` | 200 seeded closed-loop scenarios per algorithm (periodic error, drift, gusts, seeing, an optional Dec dead band, a reset every 400 frames, 5000 frames); scenario `s` uses parameter set `s % 8` |
| `boundary-<algorithm>-*` | inputs on 0.1 and 0.001 grids, exactly at min move, 3 x and 4 x min move and their next floats up and down, histories for Resist Switch, reject runs for LowPass2 (small, kept whole by stage 1.2) |
| `misc-smartmove*`, `misc-calstep` | the smart default min move and the calibration distance and step size at 20 image scales |
| `misc-hpf` | the Guiding Assistant's high-pass filter (1 s cutoff, `HighPassFilter` and the sigma of its output, `DescriptiveStats`) on a seeded series at five exposures (stage 4) |
| `misc-spiral-*` | the first 200 spiral dither steps, RA only and both axes |
| `misc-calcheck` | the calibration sanity checks at their edges (3 and 4 steps, 12.25 and 12.75 degrees, ratios 1.19 and 1.21, Dec 59.9 and 60.1, 0.79 and 0.81 against the previous calibration) |

Every scenario is generated with exact integer and `+ - * /` arithmetic only (no `sin`, `exp`), so the text, and therefore the
digest, is the same on every platform. `expected/digests.txt` holds the SHA-256 of each vector's text; the first 32 lines of the first two
closed-loop scenarios are in `.cache/out/heads/` for failure messages.

**ZFilter** designs its filter with complex arithmetic whose last bits depend on the C runtime, so its digests are kept per
platform (`expected/digests-zfilter-macos.txt`, `-linux.txt`; g++ and clang agree on Linux, and so do Linux arm64 and the GitHub runners' x86-64). glibc picks
FMA or non-FMA versions of its maths functions by CPU: an x86-64 CPU or emulator without FMA (for example qemu) differs in 75 of the
206 ZFilter vectors, so such a machine should run `run.sh --update` for itself and not commit the result. Measured difference between macOS and
Linux on the first scenario: 6.5e-15 relative (the plan's tolerance is 1e-12).

## ZFilter's own vectors (stage 2.3)

`misc-zfilter-coeffs` (the filter's gain and coefficients for eleven exposure factors, on both sides of the Butterworth / Bessel switch at
1.5) and `misc-zfilter-loops` (the first 500 frames of the closed loop of each of the eight parameter sets, whole, with their resets). The
Rust port derives its filter from the definition (`crates/tracking/src/phd2/zfilter_design.rs`), so it is compared with these by tolerance, not by
digest: the coefficients to 1e-10 and every output and the sum of the corrections to 1e-10 (measured 1e-11, and 2.6e-11 over all 200 closed-loop
scenarios), with the same decision (zero or not, and the sign) on every step. `cargo test -p skyctl-tracking --test phd2_golden -- --ignored
zfilter_follows_phd2_on_all` runs all 200 against the harness. Their digests are per platform like the other ZFilter ones.

## The output stage (PR 1.1b)

Also compiled from verbatim extracts of PHD2 (`ranges.txt`; the classes around them, `Mount`, `Scope`, `Guider` and the
Guiding Assistant window, are the shim's declarations in `shim/phd.h`; `vectors_output.h` drives them):

| Name | What |
|---|---|
| `output-transform-NNN` | `Mount::TransformCameraCoordinatesToMountCoordinates` and the reverse, 200 seeded calibrations of four kinds (perfectly orthogonal, reversed, and both with an orthogonality error), 25 points each, the axis points and the invalid point |
| `output-move-NNN` | 200 seeded runs of 60 frames through `Mount::MoveOffset` with real algorithms (Identity, Hysteresis, Resist Switch, LowPass, LowPass2, a deduced move), the Dec guide modes, caps per axis, a disabled guider, failing pulses, and the limit alert's rate limit and grace time |
| `output-rounding` | `floor(x + 0.5)` at every half step and its next floats up and down, no minimum pulse, the cap (a move over it is limited, a move at it is not), calibration and manual moves (no cap, no algorithm); the mount offset is given, so no trigonometry is involved |
| `output-limit-{ra,dec}-N` | `Scope::MoveAxis` and `AlertLimitReached`: caps 50 to 8000, five consecutive limited pulses in one direction, a flip of direction, the 30 s rate limit, the 120 s grace, with and without pulse guiding, and which of the three messages is raised |
| `output-lockreflect-NNN` | `Guider::MoveLockPosition`: the four reflections of a dither near an edge or corner, the farthest-from-edge fallback, fast re-centre, an uncalibrated mount and an invalid delta |
| `misc-minmove-NNN`, `misc-minmove-edges` | the Guiding Assistant's min-move recommendation (`GetMinMoveRecs`): short and long runs (144 s edge, sliding 2-minute windows), drift correction, multi-star, encoder mounts, the 1.5 and 1.25 arc-second edges, one or two samples, unknown optics |

The transforms use `cos`, `sin`, `atan2` and `hypot`, whose last bits depend on the C library. Everything that passes
through them is printed to 9 decimals, and the seeded inputs never sit on a rounding boundary, so these digests are identical on
macOS, Ubuntu arm64 and Ubuntu x86-64, g++ and clang (checked); the port compares these values with a tolerance of 1e-9. `m_xRate` is set as
`Mount::SetCalibration` sets it (an extract); the declination adjustment (`AdjustCalibrationForScopePointing`) is not part of
this harness, nor is backlash compensation (the pointer is null).

Closed-loop note (stage 1.1b): the loop generator used to call `result(0)` a second time after each frame and discard the
answer. PHD2 calls `result()` once per frame (`Mount::MoveOffset` is its only caller), and the extra call changed the state of
the stateful algorithms, so it is removed. Changed digests: `loop-hysteresis` (175 of 200; the other 25 were unchanged before the cap below), `loop-lowpass`, `loop-lowpass2`, `loop-resistswitch` and `loop-zfilter` (all 200 each). Unchanged: `loop-identity`,
every boundary vector, every `misc-*` vector of 1.1.
## The lockstep world (PR 1.4)

`world.cpp` builds a second program, `.cache/phd2-world`, that runs PHD2's Identity, Hysteresis, Resist Switch (and, from stage 2.2, Low-pass and Low-pass 2 on both axes) in a small pixel-space mount
model (an error per axis, PHD2's own output stage `Mount::MoveOffset` / `Scope::MoveAxis` from 1.1b for the pulse length, a dead band, a flip, a mount that ignores short pulses). The Rust test
`crates/tracking/tests/phd2_closed_loop.rs` writes the 60 scenarios (every disturbance and noise value is in the text), and `world.sh` checks
that PHD2's traces and the Rust world's agree to the last bit (Identity) and that today's guider differs where it should; `world.sh --update`
rewrites `crates/tracking/tests/phd2/world/`. Only the digests, the numbers and the pulse lists of 12 scenarios are committed.

The closed-loop scenario also caps the applied correction at 50 px per frame (the mount's maximum pulse): the 25 Hysteresis
scenarios of parameter set 4 (`hysteresis=0.9 aggression=2`, scenarios 4, 12, 20, ...) are unstable and used to run to infinity and
NaN, whose printed sign differs between C libraries (macOS `nan`, glibc `-nan`), so x86-64 Linux disagreed with macOS and arm64
Linux. With the cap they stay finite and all platforms agree (checked on macOS arm64, Linux arm64 and Linux amd64 with g++ and clang).
`phd2-golden loop <algorithm> <scenario>` prints one closed-loop scenario and `phd2-golden output move|transform|lock|minmove <n>` one output-stage vector.
The output-stage runs use Hysteresis set 3 where the closed loop uses set 4, for the same reason (an unstable state recursion makes the
printed digits depend on single bits of `cos` and `sin`).

## Not in this harness yet

Declination compensation of the rate, backlash compensation, the guide-step log (`GuideLog`), and the Guiding Assistant's
other recommendations (exposure, polar alignment) are not built.
