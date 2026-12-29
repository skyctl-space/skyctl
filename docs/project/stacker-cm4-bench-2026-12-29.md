# Stacker benchmark on an ASIAIR Plus (CM4), 2026-12-29

Question: how do the stacker's inner loops and a whole 100-frame burst run on the Raspberry Pi CM4 inside an ASIAIR Plus, next to the Pi 5 numbers of the [NEON and GPU spike](stacker-simd-gpu-spike-2026-11-22.md)? Same programs, cross-compiled the way the arm64 package is (`cargo zigbuild`, glibc 2.35 target), run on the box. Median of 3 runs for every number.

## The machine and the conditions

- An ASIAIR Plus (CM4): 4 x Cortex-A72 at up to 1.5 GHz, 3.8 GB of RAM, eMMC, SkyCtl OS (Debian 13, aarch64, kernel 6.18). The Pi 5 has 4 x Cortex-A76 at 2.4 GHz.
- The box was idle for every run (capture idle, the stacker service idle; checked before each run, and the service's own stacking of three earlier recordings was waited out first). Nothing else was started or changed.
- CPU governor `ondemand` (it could not be changed without root). CPU temperature 55 to 60 C before and after every run, `vcgencmd get_throttled` was `0x0` (no under-voltage, no throttling, no frequency cap) at all 84 readings. The frequency read 1.5 GHz at the start of the long runs; readings taken the moment a run ended can be lower (1.1 to 1.4 GHz) because `ondemand` had already stepped down. The case never ran hot.

## Input, and how it differs from the Pi 5's

- Kernels and FFTs: the same programs and synthetic data as the Pi 5 (`crates/stack/examples/simd_spike.rs`, 1944x1472 frames; `spikes/fft-shootout`, 480x360 and 80x80), one core each. The shoot-out's PFFFT row is built from the C source as before.
- End to end: there is no synthetic burst generator in the repository, and the Pi 5's bursts were real field bursts of 1944x1472 (Player One camera) that are not on this box. Here the input is the **first 100 frames of three real 1000-frame bursts** recorded on the box on 2026-12-29 with an ASI462MM (H-alpha Sun, **1936x1096**, 16 bits, 2 ms, gain 200), cut with a header edit and no re-encoding. A frame has **75 % of the pixels** of the Pi 5's, and the content is different (so the time per frame is not exactly comparable; dividing by 0.75 gives a rough equivalent at 1944x1472). Command: `skyctl-stack stack <file.ser> --threads N` (default settings: keep 25 %, multi-point alignment, no flat, no dark), recording read from the eMMC after one warm-up run, so from the page cache.

## Results

### Kernels (one core, 1944x1472, ms per frame)

| What | Pi 5 | CM4 |
|---|---|---|
| First pass, the code we had | 18.46 | 62.8 |
| fused, portable (written for the compiler) | 3.57 | 19.3 |
| explicit NEON | 2.70 | 19.6 |
| Shifted bilinear accumulate, the code we had | 14.07 | 19.7 |
| explicit NEON | 3.58 | 23.9 |

The three runs vary much more than on the Pi 5 (NEON first pass 16.3, 19.6, 20.5 ms; NEON accumulate 17.6, 23.9, 25.8 ms), probably the 4 MB L2 shared by four small cores and the memory bus. The CM4 numbers are 4 to 7 times the Pi 5's. What changes is the picture: the NEON kernels are **no faster than the portable ones** on the A72 (the first pass 1.0x over the fused code, the accumulate 0.8x, i.e. not better than the code we had), and only the first pass gains (3.2x over the old code, against 6.8x on the Pi 5). On this core the work is limited by memory, not by instructions. The kernels are still not worse overall, so nothing needs changing, but a CM4 owner gets less from the NEON work than a Pi 5 owner.

### FFT, one 2D forward transform (ms)

| | 480x360 Pi 5 | 480x360 CM4 | 80x80 Pi 5 | 80x80 CM4 |
|---|---|---|---|---|
| A `rustfft`, complex, plain transpose | 3.74 | 20.0 | 0.098 | 0.343 |
| B tiled transpose | 2.88 | 16.1 (1.24x) | 0.095 | 0.290 (1.18x) |
| **C `realfft` (what the stacker uses)** | **1.52** | **8.37 (2.39x)** | **0.052** | **0.142 (2.42x)** |
| D PFFFT, complex | 2.53 | 18.8 (1.06x) | 0.055 | 0.188 (1.82x) |

`realfft` is the best on the CM4 too, by the same factor as on the Pi 5; PFFFT's NEON barely beats plain `rustfft` at 480x360 here. The CM4 is 5.5 times slower at 480x360 and 2.7 times at 80x80.

### End to end, 100 frames, warm cache

| Burst (100 frames) | 2 threads | 4 threads |
|---|---|---|
| b001 | 24.13 s | 21.30 s |
| b002 | 24.01 s | 21.43 s |
| b003 | 23.99 s | 21.69 s |
| **median** | **24.0 s** | **21.4 s** |
| Pi 5, disc burst (1944x1472) | 5.0 s | 4.4 s |
| Pi 5, prominence burst | 4.4 s | |
| CM4 / Pi 5 | **4.8x** (about 6.4x per pixel) | **4.9x** (about 6.5x per pixel) |

(The runs of each burst are within 0.3 s of each other; the individual times are 24.04 to 24.20, 23.90 to 24.12, 23.87 to 24.07 s at 2 threads and 21.27 to 21.36, 21.21 to 21.61, 21.05 to 21.92 s at 4.) Going from 2 to 4 threads gains only 11 % (12 % on the Pi 5): the four cores are not the limit, memory and the serial parts are.

## What it means

- A 100-frame burst takes about **24 s** on the CM4 against 5 s on the Pi 5, with a smaller frame. Extrapolated linearly (not measured), a recording of 1000 frames (4.2 GB here) takes about four minutes, which is probably short next to the time between bursts, but a recording of many thousand frames keeps the stacker busy for many minutes, so it should run between bursts and not during one.
- The stacker service's CPU affinity (cores 2 and 3) and its nice level matter more here than on the Pi 5: while it works, the other two cores are what the recorder and the engine have.
- The picture does not change the earlier conclusion: the GPU is not worth it (not measured here), and what is left of the time is in the FFTs and in memory traffic.

## Reproduce

```sh
cargo zigbuild --release -p skyctl-stack --target aarch64-unknown-linux-gnu.2.35 --bins --examples
(cd spikes/fft-shootout && PFFFT_SRC=<dir with pffft.c, fftpack.c> cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.35)
# on the box: ./simd_spike ; ./fft-shootout ; ./skyctl-stack stack burst.ser --threads 2
```
