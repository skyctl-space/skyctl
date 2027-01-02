# Scenario scripts (simulators, no hardware)

Each script starts its own server on the simulators, drives it through the real HTTP API and prints what happened. They exist because the interesting bugs (shadows, clouds, lane recordings, flips) only show up when several parts run together over time. Build first:

```sh
cargo build --release -p skyctl-server
(cd web && npm ci && npm run build)
scripts/sim/<name>.sh
```

| Script | What it shows |
|---|---|
| `lost-target.sh` | the Sun leaves the frame while guiding: guiding pauses, resumes when the limb is back, the lost frame is saved |
| `dead-reckoning.sh` | guiding learns the drift, the Sun is hidden for 50 s, the framing is still within a few pixels afterwards |
| `lanes.sh`, `lanes-stop.sh` | HDR / prominence lanes: folders, exposure restored, stopping at any moment leaves the camera as it was |
| `lanes-guide.sh` | guiding while a lane recording runs: the Sun stays near the target (it drifted away before the lane-mode guider) |
| `lane-follow.sh` | the Sun model follows the Sun while the mount moves during a lane recording |
| `altaz-planet.sh` | an alt-az mount (`SKYCTL_SIM_MOUNT_ALTAZ=1`) on a planet-sized session: no flip, the calibration keeps its altitude and no pier side, guiding holds. Exits non-zero on a wrong answer |
| `flip.sh` | the meridian flip assist: record, GoTo, re-centre |
| `autoflip-moon.sh` | the automatic flip on the Moon profile: follows the Moon's meridian, records the Moon as the target, restores the lunar tracking rate |
| `autoflip.sh`, `autoflip-resume.sh` | the automatic flip, with guiding (recalibrates) and with a running lane recording (pauses, then resumes) |
| `flip-focus.sh` | focus after the flip: with a focuser 150 steps off focus, Flip and re-centre with guiding re-centres, recalibrates, then autofocuses (baseline, sweep, check) and ends near the best focus; with no focuser nothing runs. Exits non-zero on a wrong order or result |
| `disc-mask.sh` | prominence lane with the coronagraph: frames stay raw, disc positions are saved, the stacker finds the disc in the stack and draws the black disc only if asked, Re-stack remakes a stack |
| `focus.sh` | focus assist: sharp scores higher than defocused |
| `plan-run-control.sh` | a plan run is paused and resumed (frames kept), a target skipped, the night ended and the mount parked |
| `claude-connector.py [server]` | the packaged Claude connector: every tool over MCP against three simulators, the questions before a move, refusals in words, what is off stays off. Exits non-zero on a wrong answer or a tool never run |
| `nightly.sh` | all the scripts above one after the other as the nightly run plays them: a script fails on a non-zero exit or a server that panicked (`ONLY="flip focus"` runs some) |
| `power-cut-night.sh` | a night of power cuts on the real binary (built with `--features sim-faults`, never the package): a seed picks crash points, the process aborts there, restarts on the same folder, Resume is pressed when the run waits, and the folder is checked (no `.part` left, journals parse, no frame twice, none more than planned). Prints the seed; `SEED=<n>` repeats it. Exits non-zero on a wrong answer |
| `mask.sh` | the coronagraph mask only affects the prominence lane |

The simulators (`skyctl-core::sim`, `skyctl-camera::simulator`, `skyctl-mount::simulator`) have tunable drift and a defocus and zoom control; the mock-I/O tests for the real protocols are in the mount crate.
