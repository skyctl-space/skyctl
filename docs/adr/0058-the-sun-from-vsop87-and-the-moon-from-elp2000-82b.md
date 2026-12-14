# 0058. The Sun from VSOP87 and the Moon from ELP2000-82B

- Status: Accepted (simulators, unit tests and NASA's published numbers; no real eclipse yet)
- Date: 2026-12-14

## Context

Eclipse support is the project's differentiator and a total eclipse has no second chance (epic #141). The ephemeris of ADR 0026 (the Sun from Meeus chapter 25, the Moon from the 60 terms of chapter 47, a spherical Earth, no parallax of the Sun, a Delta T polynomial) put every contact at Dallas on 2024-04-08 35 to 68 seconds late (#144) and the 2027 times unknown. The Moon moves 0.55 arcsecond a second against the Sun, so a second of contact time needs the Sun and the Moon to about half an arcsecond.

## Decision

1. **The Sun from VSOP87 (version A, the Earth), the Moon from ELP2000-82B**, both truncated by amplitude and embedded as two text files (`crates/tracking/data/`, 917 and 2282 terms, 137 KB), parsed once at first use. `scripts/gen-ephemeris-data.py` rebuilds them from the authors' full files and states the truncation error. Against JPL's DE440 (2023 to 2028) the Sun is within 0.044 arcsecond and the Moon within 0.28 arcsecond.
2. **The apparent place for an observer**: light time (the Moon at the retarded instant), the aberration of the Earth's motion for the Sun, precession (IAU 1976), nutation (four terms), the observer on the WGS84 ellipsoid with the sidereal time from UT1 taken as UTC, and the Sun's own parallax (8.8 arcseconds, 16 seconds of contact time that the old model left out).
3. **Time is TT = UTC + 69.184 s**, from the table of leap seconds, not a Delta T polynomial (the old one was 6 seconds too large in 2026). A leap second added later must be put in `tai_minus_utc`.
4. **Two lunar radii**: the IAU mean (k = 0.2725076) for first and last contact, the magnitude and the obscuration; 0.272281 (NASA's umbral value, the limb's valleys) for the inner contacts and for deciding total from annular.
5. **The accuracy is stated as a measurement** (`docs/reference/eclipse-accuracy.md`, every number from a test): within about 3 seconds of NASA's contact times when the clock and the site are right; `GET /api/eclipse/next` reports `accuracy_s` 3 (it said 60). The old series stay as `eclipse::Model::Meeus` for the regression comparison and nothing else.
6. **What the ephemeris still never is: the authority** (ADR 0026, decision 3). It is a gate, a prior and a table; the picture decides what is on the Sun. A better ephemeris changes how early the app knows, not whether it believes the picture.

## Alternatives considered

- **ELP/MPP02** (fitted to DE405: a few milliarcseconds where ELP2000-82B shows 0.2 to 0.3 arcsecond): the better Moon, a swap of the data file and the argument constants. The authors' server could not be reached from the build machine and the copy that could be (a reformatted one inside a GPL repository) had an unclear status; not used. The 0.4 seconds it would remove is smaller than every input the app does not know (the lunar limb, the site, UT1).
- **A planetary ephemeris file (DE440, 32 MB)** and a reader: the most exact, a large file on a Pi that must work offline, for a gain far below the limits above.
- **Keep Meeus and improve its parts** (the Sun's planetary perturbations): the series would have grown to be VSOP87 anyway.

## Consequences

- **The data is credited, not licensed.** The IMCCE files are public numeric tables of published theories (Bretagnon and Francou 1988; Chapront-Touze and Chapront 1983). Only the numbers were taken and the code is our own. Decision of the owner, 2026-12-14: credit the authors and IMCCE where the data lives (the README in `crates/tracking/data/`, the top of each data file, `NOTICE.md`, More, Settings, Help and records, Version and acknowledgements) and do not contact IMCCE.
- `solar::sun_equatorial` is now VSOP87 (one call is about 85 microseconds in a debug build; the answer of the last whole second is reused, because the engine asks many times a second and the Sun moves 0.04 arcsecond in one) and `bodies` and `lunar` use ELP2000-82B. `forecast` keeps the last second too (the engine asks every frame); `next_eclipse` uses the exact-in-time `forecast_with`, and scans the weeks between eclipses with the cheap old series, which are good to 0.01 degree and far inside the margins there.
- A site's height is not known to the app and is taken as sea level (under a second per kilometre).
- Not proven on a real sky: only NASA's predictions (made with VSOP87 and ELP2000-85, the same family) and JPL's ephemeris are matched. The eclipses of 2027 are the test; the eclipse trace (ADR 0026) is how to learn from it.
