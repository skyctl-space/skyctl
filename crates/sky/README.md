# skyctl-sky

Sky maths for the planetarium (spike S3 of the planetarium plan): where an object is, when it is up, when the sky is dark. Pure functions of a Unix time and a site. No I/O, no clock, no network. MIT, like the rest of the workspace.

```rust
use skyctl_sky::*;
let site = Site::new(40.0, -100.0);                          // latitude north, longitude EAST positive
let t0 = skyctl_sky::time::local_noon(unix_utc, site.lon_east_deg);
let m31 = Target::fixed(0.7123, 41.269);                      // J2000, RA in HOURS
let ev = rise_transit_set(m31, site, t0, 30.0);               // first rise / transit / set in the 24 h from t0, at 30 degrees
let dark = dark_windows(m31, site, t0, t0 + 86400.0, 30.0, -18.0);
```

## What the server does with it (milestone I1)

Besides the maths, the crate holds what `/api/sky/*` is made of, all pure: `pack` reads skyview's data pack (manifest, objects, star names, stars; size and sha256 checked first, damaged input is an error), `catalogue` builds the search (ids `dso:`, `star:`, `body:`, ranking with the catalogue's exact designation ahead of any person's copy, misspellings for 3 to 32 characters, never for a designation), `visibility` is one object's night (`night_start`, `report`), `setup` is the field of view from the optics and the camera angle's source, and `testpack` writes a small synthetic pack for tests. Nothing here reads a file but `Pack::load_dir`, a clock, the network or the status. Tests: `tests/catalogue.rs` (and, when `scripts/fetch-sky-pack.sh` has put the real pack in `vendor/.cache`, a test against it).

## Conventions

| What | Convention |
|---|---|
| Right ascension | **hours**, 0 to 24 (as `skyctl-tracking`, `platesolve.rs` and the mount code). The fixtures are in degrees and are divided by 15 |
| Declination, altitude, azimuth, hour angle, latitude, longitude, separation | **degrees** |
| Azimuth | from north through east, 0 to 360 |
| Hour angle | -180 to 180, positive west of the meridian (the object has transited) |
| Longitude | **east positive** (the Americas are negative) |
| Time | Unix seconds, UTC, leap seconds not counted (POSIX), as in `skyctl-tracking`. UT1 = UTC (error at most 0.9 s = 0.004 degree). TT = UTC + 32.184 s + (TAI - UTC) |
| Apparent place | true equator and equinox of date, the equinox the body Go to already sends to the mount |
| Altitude | geometric: **no refraction** (34 arcminutes at the horizon, 1 arcminute at 45 degrees). Rise and set use the conventional limit of -0.57 degree for a star or planet, -0.833 for the Sun |
| Rise, transit, set | the first of each in the 24 hours from `t0`, or `None`. `Visibility::AlwaysAbove` (circumpolar for that limit) and `NeverRises` say why there is none. Start `t0` at `time::local_noon` for the night that follows |
| Limit | set by the user, default 30 degrees (`DEFAULT_LIMIT_DEG`) |
| Dark window | the object above its limit while the Sun is below -18 (`dark_windows`); empty in a polar summer: that is "no astronomical night" (`sun_limit(.., -18)` says `AlwaysAbove`) |

## What is computed, and how

- **Apparent place** (`apparent.rs`): J2000 RA/Dec to the true equator and equinox of date: IAU 2006 precession with the frame bias (Fukushima-Williams angles), IAU 1980 nutation (63 terms, `nutation.rs`), light deflection by the Sun, annual aberration in the relativistic form with the Earth's velocity from the VSOP87 series in `skyctl-tracking`. Build an `Epoch` once per instant and place any number of objects with it.
- **Sidereal time** (`time.rs`): GMST of IAU 2006 (Earth rotation angle plus polynomial), GAST = GMST plus the equation of the equinoxes.
- **Rise, transit and set of a fixed object** (`events.rs`): closed form, `cos H0 = (sin h0 - sin(lat) sin(dec)) / (cos(lat) cos(dec))`, with the apparent place taken once for the middle of the window (it drifts by under 0.2 arcsecond in 12 hours) and the hour angle solved on the sidereal clock. The pole, the pole of the sky and the circumpolar and never-rising cases are handled.
- **The Sun, the Moon and the planets**: the existing `skyctl_tracking::solar::sun_equatorial` and `bodies::equatorial` (topocentric Moon). There is no second estimator here. Their rise, set, transit and the twilights are found by sampling the altitude every 5 minutes and bisecting to 10 ms.
- **Twilight** (`twilight.rs`): sunset/sunrise at -0.833, civil -6, nautical -12, astronomical -18, from the Sun's centre.
- **Separation** (`separation.rs`): the arc-tangent form (exact at one arcsecond), from an object to the Sun or the Moon, for the Sun guard.
- **Altitude curve** (`curve.rs`): `n` evenly spaced points.

## Accuracy: measured against ERFA

The reference is **ERFA** (pyerfa 2.0.1.5, the library astropy is built on; IAU 2006/2000A, `atci13`, `atco13`, `epv00`, `pnm06a`, `gmst06`, `gst06a`, `moon98`), driven by `tools/gen_fixtures.py`, run ONCE; the output is `tests/fixtures/reference.json` (100 KB). Sites are synthetic (40 N 100 W 1000 m; 35 S 150 E; 70 N 20 E; the equator; 17 S 179.9 E), 40 objects spread over the sky (including both poles of the sky and objects at the Sun's place on the equinox), dates from 2000 to 2050 including the solstices, the equinoxes, 2028-02-29 and a polar-summer night. `tests/accuracy.rs` reads it with fixed times. Run `cargo test -p skyctl-sky --test accuracy -- --nocapture` to print the numbers.

| Quantity | Pass criterion | Measured (max over the cases) | Cases |
|---|---|---|---|
| Apparent RA/Dec of date | 1 arcsecond | **0.020 arcsecond** | 320 |
| Altitude, geometric | 0.01 degree | **0.0001 degree** | 600 |
| Azimuth (on the sky, `dAz cos(alt)`) | 0.01 degree | **0.0001 degree** (0.0015 raw, near the zenith) | 600 |
| GMST, GAST | (inside the above) | 0.0002, 0.008 arcsecond | 11 |
| Transit | 30 s | **2.5 s** (Polaris at the equator; see below), under 0.1 s elsewhere | 782 |
| Rise and set at -0.57 and at 30 degrees | 1 minute | **0.6 s** | 782 (524 crossing, 76 circumpolar, 182 never up) |
| Twilight (sunset, civil, nautical, astronomical), dusk and dawn | 2 minutes | **0.05 s**; the polar summer and polar night classified right | 120 (8 sun never below the limit, 1 never above) |
| Sun apparent place | (informational) | 0.22 arcsecond | 3 |
| Separation from the Sun (formula, from the reference's Sun) | 1 arcsecond | **0.014 arcsecond** | 120 |
| Separation from the Sun (the whole chain with our Sun) | 1 arcsecond | **0.24 arcsecond** | 120 |
| Moon altitude against ERFA `moon98` | (informational, 0.02 degree) | 0.0014 degree | 25 |

All pass. Notes on the residuals:

- **The missing term that mattered was the light deflection by the Sun**: before it was added, an object at the Sun's place on the equinox was 0.99 arcsecond off (the criterion's edge). With it every case is under 0.02 arcsecond.- **The transit of an object at the pole of the sky** is ill-conditioned: Polaris at 89.26 degrees has a hour angle that changes 77 times faster than the sky turns, so the 0.3 arcsecond of **diurnal aberration**, which the reference applies and this crate does not, is 2.5 seconds of transit. Every other transit agrees to the fixtures' precision.
- The reference uses UT1 = UTC and no polar motion too, so Earth orientation data is not part of the comparison; in real life `UT1 - UTC` (up to 0.9 s) and polar motion (0.3 arcsecond) add what is said below.
- The Moon's check is loose on purpose: `moon98` is a coarser series than the app's ELP2000-82B, so the number measures the chain (parallax, sidereal time), not the Moon.

## What is not modelled (and its size)

| Left out | Size |
|---|---|
| Atmospheric refraction | 34 arcminutes at the horizon, about 1 arcminute at 45 degrees; rise and set use the conventional -0.57 / -0.833 limits |
| UT1 - UTC (taken as 0) | up to 0.9 s: 13.5 arcseconds of Earth rotation, 0.004 degree |
| Polar motion | 0.3 arcsecond |
| Diurnal aberration | 0.32 arcsecond at the equator |
| Proper motion and parallax of stars | none for deep-sky objects; under 10 arcseconds a year for the fastest stars (the pack may carry them later) |
| Light deflection by planets | under a milliarcsecond (the Sun's is included) |
| The Sun's motion about the barycentre in the aberration | up to 11 milliarcseconds |
| IAU 1980 nutation against IAU 2000A | up to about 30 milliarcseconds |
| The Sun's and the planets' parallax (geocentric Sun used for the twilight) | 8.8 arcseconds for the Sun |
| Height of the site | not used (stars: nothing; the Moon: under an arcsecond) |
| The horizon of the site (trees, hills) | not here: a later chapter of the plan |
| Dates before 1972 or after the next unknown leap second | the table in `skyctl-tracking` ends at 2017: `TT - UTC` is then 69.184 s (a missing leap second is one second of time) |

## Dependencies

- **`skyctl-tracking`** (path): the Sun, the Moon and the planets and the leap second table. The direction is clean: `skyctl-sky` depends on `skyctl-tracking`, which depends on `skyctl-core`; nothing in those depends on `skyctl-sky`, and the server and, later, the engine depend on all three.
- **`skyctl-core` without its `native` feature:** `skyctl-sky` and `skyctl-tracking` take `skyctl-core` with `default-features = false`, so the serial port (`serialport`, ADR 0052), `libc` (`dlopen` of the vendor libraries) and the macOS USB helper are not compiled. The sky maths therefore build for WebAssembly (`cargo check -p skyctl-sky --target wasm32-unknown-unknown`, which CI runs in the job "Unit tests (the other crates)"), so a browser or an online sky service can reuse them. Every other crate, and the server, turn `native` on. `libc` still appears in `cargo tree` on Linux and macOS through `sha2`'s CPU-feature detection; that one is target-gated and is not built for WebAssembly. Do not add a dependency here that is platform-bound.
- `serde_json` and `serde` only in the tests. No other dependency; the maths are written from Meeus' "Astronomical Algorithms" (chapters 12, 22 and 23's tables) and the published IAU 2006 / SOFA-ERFA documentation (formulas and the numeric constants of the published models, not copied code). pyerfa is used only by the generator script, only offline.

## Regenerating the fixtures

```sh
python3 -m venv .local/venv-astropy && .local/venv-astropy/bin/pip install astropy numpy
.local/venv-astropy/bin/python crates/sky/tools/gen_fixtures.py crates/sky/tests/fixtures/reference.json
```

The fixtures are committed so that the tests need neither Python nor the network. Regenerate only to change the cases.
