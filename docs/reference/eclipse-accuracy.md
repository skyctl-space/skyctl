# How accurate the eclipse times are

The eclipse support (More, Eclipse: the next eclipse at your site, the chip on the picture, the rehearsal's contact times) rests on the position of the Sun and the Moon. Since 2026-12 these come from **VSOP87** (Bretagnon and Francou, 1988) for the Earth and **ELP2000-82B** (Chapront-Touze and Chapront, 1983 and 1988) for the Moon, both truncated, with light time, aberration, precession, nutation, the observer on the WGS84 ellipsoid and the parallax of the Sun as well as the Moon ([ADR 0058](../adr/0058-the-sun-from-vsop87-and-the-moon-from-elp2000-82b.md)). The data, its sources and the credit to their authors and IMCCE are in `crates/tracking/data/README.md`.

**The short answer:** if the Pi's clock is right to a second and the site is right to a kilometre, the contact times come out within about **3 seconds** of NASA's, and usually within one. The API says so in `accuracy_s` of `GET /api/eclipse/next`. Totality's start and end carry something no ephemeris knows, the Moon's mountains and valleys (a few seconds); for the exact moment at your spot, look at the beads, not at a table.

All the numbers below are measured by tests in the repository (`cargo test -p rustflare-tracking`); "old" is the Sun from Meeus chapter 25 and the Moon from the 60 terms of chapter 47 that the app used before, kept as `eclipse::Model::Meeus` for this comparison.

## The ephemeris against JPL's DE440

50 epochs from 2023 to 2028; the geocentric Moon and the Earth's direction from the Sun.

| | new, worst | new, mean | old, against the new |
|---|---|---|---|
| Sun | 0.044 arcsecond | 0.028 arcsecond | 30 arcseconds worst, 9.5 mean |
| Moon | 0.28 arcsecond | 0.21 arcsecond | 7.1 arcseconds worst, 3.5 mean |

(The old series were not run against DE440 directly; the last column is their difference from the new ones, which are within the first two columns of the truth.) The Moon moves 0.55 arcsecond a second against the Sun, so 0.28 arcsecond is half a second of contact time.

## The Besselian elements against NASA's

NASA publishes the polynomial Besselian elements of every eclipse (Espenak, <https://eclipse.gsfc.nasa.gov/SEbeselm/SEbeselm2001/>; the numbers in the tests are acknowledged "Eclipse Predictions by Fred Espenak, NASA's GSFC"). The shadow axis' place in the fundamental plane (x, y, in Earth radii) is the sharpest test of the Sun and the Moon together. Worst distance over six hours around the eclipse, five instants:

| Eclipse | new | old |
|---|---|---|
| 2024 April 8, total | 0.000040 Earth radii: 0.14 arcsecond, 0.25 s | 0.0029: 9.9 arcseconds, 18 s |
| 2027 February 6, annular | 0.000029: 0.10 arcsecond, 0.21 s | 0.00047: 1.6 arcseconds, 3.3 s |
| 2027 August 2, total | 0.000065: 0.22 arcsecond, 0.40 s | 0.00077: 2.6 arcseconds, 4.8 s |

The declination of the axis is within 0.0003 degree, the ephemeris hour angle within 0.0005 degree, the instant of greatest eclipse within 2 seconds and gamma within 0.001 of NASA's in all three.

## The contact times at Dallas, 2024-04-08

Published times (CDT = UTC - 5; whole seconds, from NASA's Delta T of 70.6 s where the real value was about 69.2) against `next_eclipse` at 32.777 N 96.797 W:

| | published | new | old |
|---|---|---|---|
| First contact | 12:23:18 | +0.1 s | +47.9 s |
| Totality begins | 13:40:43 | -0.1 s | +68.3 s |
| Maximum | 13:42:39 | -0.5 s | +51.1 s |
| Totality ends | 13:44:34 | 0.0 s | +34.9 s |
| Last contact | 15:02:41 | +0.1 s | +53.0 s |
| Totality lasts | 231 s | 231.1 s | about 198 s |

## The 2027 eclipses at NASA's greatest-eclipse points

| Eclipse and place | published | new |
|---|---|---|
| 2027 August 2 at 25 30.3 N 33 11.0 E: instant of the middle | 10:07:49.4 TDT = 10:06:40.2 UTC | +1.7 s |
| totality there | 6 min 22.6 s | 6 min 22.5 s |
| 2027 February 6 (annular) at 31 18.2 S 48 28.1 W: the middle | 16:00:47.3 TDT = 15:59:38.1 UTC | +1.3 s |
| the ring there | 7 min 50.9 s | 7 min 50.7 s |

(The site's position is only given to 0.1 arcminute, 185 m: that alone is a fraction of a second. NASA's own UT column for these, 10:06:37.7 and 15:59:35.7, uses a predicted Delta T of 71.7 and 71.6 seconds; UTC is TT - 69.184 s since the last leap second of 2017, which is what the app uses. The "10:07:50 UT" of the original issue is the TDT.)

## What the numbers do not include

These are the real limits, larger than the ephemeris' own error:

* **The clock.** Contact times are in UTC and are as right as the Pi's clock (the checklist tests it). The Earth's rotation (UT1) is taken equal to UTC; the difference is at most 0.9 s of rotation and moves the Moon's parallax by 0.2 arcsecond, 0.4 s.
* **A leap second.** Time is TT = UTC + 69.184 s as long as no leap second is added (none since 2017; the IERS plans none after 2035). One more would put every time off by a second until the table in `ephemeris.rs` has it.
* **The site.** One kilometre along the shadow's track is about a second; the app takes sea level (a kilometre of height is under a second).
* **The lunar limb.** The ephemeris gives the centre of mass; the edge has mountains and valleys of 1 to 2 arcseconds. NASA uses two radii, k = 0.272488 (the mean limb, for the outer contacts) and 0.272281 (the valleys, for totality); the app uses the IAU 0.2725076 for first and last contact and the magnitude, and 0.272281 for the inner contacts. The actual start and end of totality are the beads: expect a few seconds from the table.
* **The Sun's radius.** 959.63 arcseconds at 1 AU. Other authors use values 0.4 arcsecond apart: 0.8 s on first and last contact.
* **Nutation** is four terms of the 1980 theory (0.5 arcsecond in longitude), which moves the Sun and the Moon alike and cancels in their separation; it matters only for the absolute right ascension and declination, which the mount does not need to that precision.
* **ELP2000-82B** is fitted to DE200, so the Moon carries a steady 0.2 arcsecond along-track offset against DE440 (0.4 s). A newer solution (ELP/MPP02) would remove it; see the data README.

## How to reproduce

```
cargo test -p rustflare-tracking ephemeris eclipse -- --nocapture
python3 scripts/gen-ephemeris-data.py <folder with the authors' files> --check   # the truncation error, and the authors' own check values
```
