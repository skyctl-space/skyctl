# Ephemeris data

Two text files the `ephemeris` module reads at start (`include_str!`, parsed once):

| File | What | Terms | Source |
|---|---|---|---|
| `vsop87a_earth.txt` | The Earth's heliocentric position, X Y Z in AU, dynamical ecliptic and equinox of J2000 | 917 of 3538 | VSOP87, version A, `VSOP87A.ear` |
| `elp2000_82b.txt` | The Moon's geocentric longitude, latitude and distance | 2282 of 37872 | ELP2000-82B, files `ELP1` to `ELP36` |

Both are truncated by amplitude. `scripts/gen-ephemeris-data.py` rebuilds them from the authors' full files (`--check` states the truncation error against the full series and against the authors' own check values); the numbers below are what it prints.

## Credit

These tables are the work of their authors, taken as the numeric tables distributed by IMCCE (Observatoire de Paris, Bureau des longitudes) on 2026-12-14:

* **VSOP87**, version A, the Earth (`VSOP87A.ear`): Bretagnon P., Francou G., *Planetary theories in rectangular and spherical variables: VSOP87 solution*, Astronomy and Astrophysics 202, 309, 1988. From `https://ftp.imcce.fr/pub/ephem/planets/vsop87/` (also catalogue VI/81 of the CDS). The full file reproduces the authors' check values (`vsop87.chk`, Earth at J2000.0) to 5 metres.
* **ELP2000-82B**, files `ELP1` to `ELP36`: Chapront-Touze M., Chapront J., *The lunar ephemeris ELP 2000*, Astronomy and Astrophysics 124, 50, 1983, and *ELP 2000-85: a semi-analytical lunar ephemeris adequate for historical times*, A&A 190, 342, 1988. From `https://ftp.imcce.fr/pub/ephem/moon/elp82b/` (also catalogue VI/79 of the CDS). Constants fitted to JPL's DE200.
* **The truncation we use**: terms of VSOP87A with an amplitude of at least 1e-8 AU (917 of 3538), terms of ELP2000-82B of at least 0.002 arcsecond in longitude and latitude or 0.0037 km in distance (2282 of 37872), with the constant corrections to the DE200 fit that the authors' notice prescribes applied to the main problem. The data files carry the same credit at their top.
* **Only the numbers were taken** (amplitudes, phases, integer multipliers of the fundamental arguments), reformatted. The code that uses them (`ephemeris.rs`, `scripts/gen-ephemeris-data.py`) is our own, written from the authors' notices and from Meeus' *Astronomical Algorithms* (chapters 11, 12, 21, 22); no program text was copied. The credit is also in `NOTICE.md` and in the app (More, Settings, Help and records, Version and acknowledgements).
* **Decision (2026-12-14, the owner):** the tables are public numeric tables of published theories; they are credited at the place they live and IMCCE is not contacted.
* Meeus' tables of chapter 47 (the 60 terms of the old Moon) stay in `lunar.rs` for the comparison; the book's worked examples are quoted in the tests as published numbers. NASA's Besselian elements in the tests are quoted with the acknowledgement NASA asks for: "Eclipse Predictions by Fred Espenak, NASA's GSFC". JPL's DE440 vectors in the tests (seven epochs) are from NAIF's `de440s.bsp`, read with the `jplephem` Python package; JPL publishes the ephemerides without restriction.

* **A source not used, and why.** ELP/MPP02 (Chapront and Francou 2002, fitted to DE405: a few milliarcseconds against DE440 where ELP2000-82B shows 0.2 to 0.3 arcsecond) is the better Moon, but the copy that could be reached was a reformatted one in a repository under the GPL (the code, not the data), and the authors' own server could not be reached from the build machine. Using it would be a swap of the data file and the argument constants, nothing else.
* Meeus' tables of chapter 47 (the 60 terms of the old Moon) stay in `lunar.rs` for the comparison; the book's worked examples are quoted in the tests as published numbers. NASA's Besselian elements in the tests are quoted with the acknowledgement NASA asks for: "Eclipse Predictions by Fred Espenak, NASA's GSFC". JPL's DE440 vectors in the tests (seven epochs) are from NAIF's `de440s.bsp`, read with the `jplephem` Python package; JPL publishes the ephemerides without restriction.

## Error budget

Against JPL DE440 (50 epochs from 2023 to 2028, geocentric Moon and heliocentric Earth, no frame step beyond the VSOP87 notice's rotation to FK5):

| | worst | mean |
|---|---|---|
| Sun (the Earth's direction) | 0.044 arcsecond | 0.028 arcsecond |
| Moon, direction | 0.28 arcsecond | 0.21 arcsecond |
| Moon, distance | 0.09 km | |

Of that, the truncation costs (40 random epochs 1970 to 2050): Sun 20 km, 0.03 arcsecond; Moon 0.05 arcsecond in longitude, 0.07 in latitude, 0.1 km in distance. The Moon's 0.2 arcsecond is a steady along-track offset of the theory (ELP2000-82B was fitted to DE200, not to the present ephemerides): 0.4 seconds of the eclipse's timing.

Not in the budget (they are in `docs/reference/eclipse-accuracy.md`): nutation is 4 terms of the 1980 theory (0.5 arcsecond in longitude; it moves the Sun and the Moon alike and cancels in their separation), UT1 is taken equal to UTC (at most 0.9 s of the Earth's rotation: 0.2 arcsecond of parallax), the site is at sea level, the lunar limb and the Sun's radius are conventions.
