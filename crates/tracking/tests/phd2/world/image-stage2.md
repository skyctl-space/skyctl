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

## Stage 2.2: Low-pass and Low-pass 2 in the same world

Same seed, same 600 s, the same scenarios, with PHD2's Low-pass (minimum move 0.15 px, slope weight 5) or Low-pass 2 (minimum move 0.15 px, aggressiveness 80 %) on both axes instead of the standard pair (Hysteresis on RA, Resist Switch on Dec), so each difference is the algorithm's. Made by `cargo test --release -p skyctl-tracking --test phd2_closed_loop image_world_lowpass -- --ignored --nocapture` (`PHD2_BASELINE_OUT=<file>`); report mode, no pass mark. Tested on simulators only; one seed, so differences of a few percent are inside the noise. Nothing in the product selects these algorithms yet (stage 2.4).

| scenario | standard total RMS " | Low-pass total RMS " | Low-pass 2 total RMS " | standard RA / Dec " | Low-pass RA / Dec " | Low-pass 2 RA / Dec " | standard pulses/min | Low-pass pulses/min | Low-pass 2 pulses/min | unguided total RMS " |
|---|---|---|---|---|---|---|---|---|---|---|
| default | 1.67 | 1.77 | 1.72 | 1.10 / 1.26 | 1.24 / 1.27 | 1.18 / 1.25 | 35.6 | 36.3 | 32.1 | 5.14 |
| exposure-1s | 1.53 | 1.65 | 1.54 | 0.98 / 1.18 | 1.11 / 1.22 | 1.03 / 1.15 | 68.8 | 70.1 | 60.4 | 5.13 |
| exposure-4s | 1.73 | 1.95 | 1.80 | 1.16 / 1.28 | 1.31 / 1.44 | 1.23 / 1.31 | 18.4 | 20.4 | 18.1 | 5.14 |
| scale-1.2 | 1.52 | 1.72 | 1.58 | 1.00 / 1.14 | 1.17 / 1.26 | 1.05 / 1.19 | 44.6 | 43.1 | 43.6 | 5.14 |
| scale-4 | 1.74 | 1.90 | 1.77 | 1.25 / 1.21 | 1.38 / 1.30 | 1.31 / 1.19 | 25.9 | 29.3 | 23.0 | 5.14 |
| wind | 5.96 | 5.65 | 6.06 | 2.66 / 5.33 | 2.50 / 5.07 | 2.71 / 5.41 | 36.4 | 37.2 | 33.9 | 5.14 |
| custom-pe | 1.67 | 1.77 | 1.68 | 1.12 / 1.25 | 1.28 / 1.21 | 1.21 / 1.17 | 36.3 | 34.3 | 32.8 | 5.41 |
| no-backlash | 1.68 | 1.82 | 1.68 | 1.10 / 1.27 | 1.30 / 1.28 | 1.18 / 1.20 | 31.5 | 36.4 | 32.0 | 5.14 |
| backlash-10 | 1.63 | 1.84 | 1.79 | 1.10 / 1.20 | 1.19 / 1.40 | 1.18 / 1.34 | 34.9 | 32.6 | 32.1 | 5.14 |
| backlash-30 | 1.75 | 2.07 | 2.20 | 1.10 / 1.36 | 1.26 / 1.64 | 1.14 / 1.88 | 38.1 | 37.8 | 33.1 | 5.14 |
| stiction-50ms | 1.67 | 1.75 | 1.67 | 1.10 / 1.25 | 1.19 / 1.28 | 1.19 / 1.17 | 34.6 | 37.3 | 32.5 | 5.14 |
| bad-polar | 1.73 | 1.88 | 1.76 | 1.10 / 1.33 | 1.26 / 1.40 | 1.17 / 1.31 | 36.6 | 36.1 | 33.5 | 13.83 |

## Stage 2.3: ZFilter in the same world

Same seed and scenarios, ZFilter (minimum move 0.15 px, exposure factor 2: a Bessel filter of corner period 8 frames) on both axes beside the standard pair. Made by `cargo test --release -p skyctl-tracking --test phd2_closed_loop image_world_zfilter -- --ignored --nocapture` (`PHD2_BASELINE_OUT=<file>`); report mode, one seed, tested on simulators only. ZFilter sends about half the pulses, and is a little worse on total RMS where the disturbance is fast (the filter delays its answer); nothing in the product selects it yet (stage 2.4).

| scenario | standard total RMS " | ZFilter total RMS " | standard RA / Dec " | ZFilter RA / Dec " | standard pulses/min | ZFilter pulses/min | unguided total RMS " |
|---|---|---|---|---|---|---|---|
| default | 1.67 | 1.77 | 1.10 / 1.26 | 1.17 / 1.33 | 35.6 | 16.0 | 5.14 |
| exposure-1s | 1.53 | 1.57 | 0.98 / 1.18 | 1.02 / 1.19 | 68.8 | 26.6 | 5.13 |
| exposure-4s | 1.73 | 2.10 | 1.16 / 1.28 | 1.50 / 1.48 | 18.4 | 10.3 | 5.14 |
| scale-1.2 | 1.52 | 1.61 | 1.00 / 1.14 | 0.97 / 1.29 | 44.6 | 29.3 | 5.14 |
| scale-4 | 1.74 | 1.94 | 1.25 / 1.21 | 1.47 / 1.27 | 25.9 | 9.5 | 5.14 |
| wind | 5.96 | 5.74 | 2.66 / 5.33 | 2.61 / 5.11 | 36.4 | 21.2 | 5.14 |
| custom-pe | 1.67 | 1.77 | 1.12 / 1.25 | 1.28 / 1.22 | 36.3 | 16.8 | 5.41 |
| no-backlash | 1.68 | 1.62 | 1.10 / 1.27 | 1.17 / 1.13 | 31.5 | 15.8 | 5.14 |
| backlash-10 | 1.63 | 1.91 | 1.10 / 1.20 | 1.17 / 1.51 | 34.9 | 17.7 | 5.14 |
| backlash-30 | 1.75 | 2.40 | 1.10 / 1.36 | 1.16 / 2.10 | 38.1 | 21.5 | 5.14 |
| stiction-50ms | 1.67 | 1.77 | 1.10 / 1.25 | 1.17 / 1.33 | 34.6 | 16.0 | 5.14 |
| bad-polar | 1.73 | 1.95 | 1.10 / 1.33 | 1.17 / 1.56 | 36.6 | 19.1 | 13.83 |
