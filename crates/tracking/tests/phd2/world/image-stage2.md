# The image world after stage 2: the legacy guider against the ported one

Seed 1, 600 s after a 60 s start, a dither of 3 px at 60 % of the run, PHD2's simulator defaults (scenario table of `simguide::phd2_scenarios`). Made by `cargo test --release -p skyctl-tracking --test phd2_closed_loop image_world_against -- --ignored --nocapture` (`PHD2_BASELINE_OUT=<file>`); the test fails if any scenario is more than 5 % worse than the legacy guider. Tested on simulators only. One seed: the differences of a few percent are inside the noise of a single run.

| scenario | legacy total RMS " | ported total RMS " | change | legacy RA / Dec " | ported RA / Dec " | legacy pulses/min | ported pulses/min | ported settle s | unguided total RMS " |
|---|---|---|---|---|---|---|---|---|---|
| default | 1.64 | 1.67 | +1.9 % | 1.09 / 1.23 | 1.10 / 1.26 | 32.4 | 35.6 | 10 | 5.14 |
| exposure-1s | 1.57 | 1.53 | -2.6 % | 0.99 / 1.22 | 0.98 / 1.18 | 63.8 | 68.8 | 4 | 5.13 |
| exposure-4s | 1.76 | 1.73 | -1.9 % | 1.17 / 1.32 | 1.16 / 1.28 | 17.2 | 18.4 | 15 | 5.14 |
| scale-1.2 | 1.58 | 1.52 | -4.0 % | 0.99 / 1.23 | 1.00 / 1.14 | 37.4 | 44.6 | 106 | 5.14 |
| scale-4 | 1.75 | 1.74 | -0.7 % | 1.25 / 1.22 | 1.25 / 1.21 | 27.1 | 25.9 | 8 | 5.14 |
| wind | 6.24 | 5.96 | -4.5 % | 2.65 / 5.65 | 2.66 / 5.33 | 34.5 | 36.4 | 57 | 5.14 |
| custom-pe | 1.66 | 1.67 | +0.9 % | 1.11 / 1.23 | 1.12 / 1.25 | 32.7 | 36.3 | 10 | 5.41 |
| no-backlash | 1.67 | 1.68 | +0.7 % | 1.08 / 1.27 | 1.10 / 1.27 | 29.3 | 31.5 | 10 | 5.14 |
| backlash-10 | 1.60 | 1.63 | +1.5 % | 1.09 / 1.18 | 1.10 / 1.20 | 33.9 | 34.9 | 21 | 5.14 |
| backlash-30 | 1.81 | 1.75 | -3.0 % | 1.10 / 1.43 | 1.10 / 1.36 | 38.3 | 38.1 | 20 | 5.14 |
| stiction-50ms | 1.63 | 1.67 | +2.8 % | 1.09 / 1.20 | 1.10 / 1.25 | 32.6 | 34.6 | 10 | 5.14 |
| bad-polar | 1.66 | 1.73 | +4.0 % | 1.09 / 1.25 | 1.10 / 1.33 | 33.8 | 36.6 | 10 | 13.83 |
