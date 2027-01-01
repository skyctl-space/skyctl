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
| `misc-spiral-*` | the first 200 spiral dither steps, RA only and both axes |
| `misc-calcheck` | the calibration sanity checks at their edges (3 and 4 steps, 12.25 and 12.75 degrees, ratios 1.19 and 1.21, Dec 59.9 and 60.1, 0.79 and 0.81 against the previous calibration) |

Every scenario is generated with exact integer and `+ - * /` arithmetic only (no `sin`, `exp`), so the text, and therefore the
digest, is the same on every platform. `expected/digests.txt` holds the SHA-256 of each vector's text; the first 32 lines of the first two
closed-loop scenarios are in `.cache/out/heads/` for failure messages.

**ZFilter** designs its filter with complex arithmetic whose last bits depend on the C runtime, so its digests are kept per
platform (`expected/digests-zfilter-macos.txt`, `-linux.txt`; g++ and clang agree on Linux). Measured difference between macOS and
Linux on the first scenario: 6.5e-15 relative (the plan's tolerance is 1e-12).

## The lockstep world (PR 1.4)

`world.cpp` builds a second program, `.cache/phd2-world`, that runs PHD2's Identity, Hysteresis and Resist Switch in a small pixel-space mount
model (an error per axis, PHD2's `floor(|x| / rate + 0.5)` pulse length, a dead band, a flip, a mount that ignores short pulses). The Rust test
`crates/tracking/tests/phd2_closed_loop.rs` writes the 60 scenarios (every disturbance and noise value is in the text), and `world.sh` checks
that PHD2's traces and the Rust world's agree to the last bit (Identity) and that today's guider differs where it should; `world.sh --update`
rewrites `crates/tracking/tests/phd2/world/`. Only the digests, the numbers and the pulse lists of 12 scenarios are committed.

## Not in this harness yet

The output stage (`mount.cpp` `MoveOffset`, the camera/mount transforms, `scope.cpp` `MoveAxis`), the lock-position
reflections (`guider.cpp`) and the Guiding Assistant's min-move recommendation (`guiding_assistant.cpp`) are listed in the plan
(section 4.1) and not built yet; they need larger extracts of PHD2's `Mount` and `Scope` classes.
