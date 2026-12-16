#!/usr/bin/env python3
"""Generate the accuracy fixtures of skyctl-sky from an INDEPENDENT reference: ERFA (pyerfa), the library astropy is built on.

Run ONCE (the output is committed), with a venv that has astropy and numpy:

    python3 -m venv .local/venv-astropy && .local/venv-astropy/bin/pip install astropy numpy
    .local/venv-astropy/bin/python crates/sky/tools/gen_fixtures.py crates/sky/tests/fixtures/reference.json

Nothing here reads the Rust code and the Rust code reads nothing of this: the two only meet in the JSON.

What the reference computes (all with UT1 = UTC, polar motion zero, so that the only differences are in the maths, not in Earth orientation data):
  * apparent place of date of a J2000 star: `atci13` (aberration, light deflection by the Sun) minus the equation of the origins -> RA/Dec of the
    true equator and equinox of date (IAU 2006/2000A);
  * alt/az: `atco13` with zero pressure (geometric, no refraction); it adds the diurnal aberration (0.3 arcsecond) the Rust side leaves out;
  * rise / transit / set of a star: scanning `atco13` once a minute and bisecting to 0.01 s;
  * the Sun: `epv00` (SOFA's own Earth ephemeris) with light time and aberration, rotated by `pnm06a`; twilight times from it;
  * the Moon: `moon98` (a different, shorter series than the app's ELP2000-82B), with parallax;
  * sidereal times: `gmst06` and `gst06a`.
The site coordinates are SYNTHETIC (round numbers), not anyone's.
"""
import calendar
import json
import sys
import warnings

import erfa
import numpy as np

warnings.simplefilter("ignore", erfa.ErfaWarning)

C_AU_DAY = 173.1446326846693
AU_M = 149597870700.0

SITES = [  # name, latitude deg, longitude deg EAST, height m
    ("mid-north", 40.0, -100.0, 1000.0),
    ("south", -35.0, 150.0, 100.0),
    ("polar-70N", 70.0, 20.0, 0.0),
    ("equator", 0.0, 30.0, 0.0),
    ("date-line", -17.0, 179.9, 10.0),
]

# (RA hours J2000, Dec degrees J2000): spread over the sky, with poles, the ecliptic, and the well known ones.
OBJECTS = [
    (0.0, 0.0), (1.5, 20.0), (3.0, -15.0), (4.5, 45.0), (6.0, -30.0), (7.5, 10.0), (9.0, 60.0), (10.5, -5.0),
    (12.0, 30.0), (13.5, -45.0), (15.0, 75.0), (16.5, 5.0), (18.0, -60.0), (19.5, 38.0), (21.0, -20.0), (22.5, 55.0),
    (23.5, -75.0), (2.5303, 89.264), (21.146, -88.956), (5.0, 85.0), (17.0, -85.0), (0.712, 41.27), (5.588, -5.39),
    (3.79, 24.1), (6.752, -16.716), (18.615, 38.78), (16.49, -26.43), (6.399, -52.696), (14.66, -60.83), (5.919, 7.407),
    (20.69, 45.28), (22.96, -29.62), (14.261, 19.18), (10.139, 11.967), (13.42, -11.16), (7.755, 28.03), (19.846, 8.87),
    (5.39, -69.75), (10.75, -59.68), (16.695, 36.46),
]

# UTC instants for the apparent place: the year 2000 to 2050, a leap day, the solstices and equinoxes
APPARENT_TIMES = [(2000, 1, 1, 12, 0, 0), (2026, 3, 20, 12, 0, 0), (2026, 6, 21, 12, 0, 0), (2026, 9, 23, 12, 0, 0),
                  (2026, 12, 21, 12, 0, 0), (2028, 2, 29, 12, 0, 0), (2040, 6, 1, 0, 0, 0), (2050, 1, 1, 0, 0, 0)]
ALTAZ_TIMES = [(2026, 3, 20, 3, 17, 41), (2026, 6, 21, 22, 5, 0), (2028, 2, 29, 9, 30, 30)]
# the days of the rise/transit/set and twilight windows (each window is 24 h from local noon)
EVENT_DAYS = [(2026, 6, 21), (2026, 12, 21)]
TWILIGHT_DAYS = [(2026, 3, 20), (2026, 6, 21), (2026, 9, 23), (2026, 12, 21), (2028, 2, 29), (2026, 5, 20)]
LIMITS = [-0.57, 30.0]
SUN_LIMITS = [-0.833, -6.0, -12.0, -18.0]
SEP_TIMES = [(2026, 3, 20, 12, 0, 0), (2026, 6, 21, 12, 0, 0), (2026, 12, 21, 12, 0, 0)]
MOON_TIMES = [(2026, 3, 20, 3, 17, 41), (2026, 6, 21, 22, 5, 0), (2026, 12, 21, 9, 0, 0), (2028, 2, 29, 9, 30, 30), (2026, 10, 1, 0, 0, 0)]


def unix(t):
    return float(calendar.timegm(t))


def dates(u):
    """(utc1, utc2, tt1, tt2, ut1_1, ut1_2) for unix seconds (scalars or arrays)."""
    u = np.asarray(u, dtype=float)
    d = np.floor(u / 86400.0)
    u1, u2 = 2440587.5 + d, (u - d * 86400.0) / 86400.0
    a1, a2 = erfa.utctai(u1, u2)
    t1, t2 = erfa.taitt(a1, a2)
    v1, v2 = erfa.utcut1(u1, u2, 0.0)
    return u1, u2, t1, t2, v1, v2


def apparent_of_date(ra, dec, tt1, tt2):
    """J2000 ra/dec (rad) -> RA/Dec of the true equator and equinox of date (rad)."""
    ri, di, eo = erfa.atci13(ra, dec, 0.0, 0.0, 0.0, 0.0, tt1, tt2)
    return np.mod(ri - eo, 2 * np.pi), di


def sun_apparent(tt1, tt2):
    """Apparent geocentric Sun, true equator and equinox of date: (ra, dec, unit vector)."""
    tt1, tt2 = np.broadcast_arrays(np.asarray(tt1, float), np.asarray(tt2, float))
    pvh, pvb = erfa.epv00(tt1, tt2)
    eb = pvb["p"]
    vel = pvb["v"] / C_AU_DAY
    sun0 = eb - pvh["p"]  # Sun's barycentric position now
    tau = np.linalg.norm(sun0 - eb, axis=-1) / C_AU_DAY
    pvh2, pvb2 = erfa.epv00(tt1, tt2 - tau)
    sun = pvb2["p"] - pvh2["p"]
    d = sun - eb
    s = np.linalg.norm(d, axis=-1)
    p = d / s[..., None]
    p = erfa.ab(p, vel, s, np.sqrt(1.0 - np.sum(vel * vel, axis=-1)))
    m = erfa.pnm06a(tt1, tt2)
    q = np.einsum("...ij,...j->...i", m, p)
    return np.mod(np.arctan2(q[..., 1], q[..., 0]), 2 * np.pi), np.arcsin(q[..., 2]), q


def alt_of(ra_app, dec_app, gast, lon, lat):
    ha = gast + lon - ra_app
    return np.arcsin(np.sin(lat) * np.sin(dec_app) + np.cos(lat) * np.cos(dec_app) * np.cos(ha))


def bisect(f, a, b, tol=0.005):
    fa = f(a)
    while b - a > tol:
        m = 0.5 * (a + b)
        fm = f(m)
        if (fm > 0) == (fa > 0):
            a, fa = m, fm
        else:
            b = m
    return 0.5 * (a + b)


def star_observer(ra, dec, site):
    _, lat, lon, h = site
    rl, ll = np.radians(lon), np.radians(lat)

    def f(u):
        u1, u2, *_ = dates(u)
        aob, zob, hob, dob, rob, eo = erfa.atco13(ra, dec, 0.0, 0.0, 0.0, 0.0, u1, u2, 0.0, rl, ll, h, 0.0, 0.0, 0.0, 15.0, 0.5, 0.55)
        return aob, zob, hob

    return f


def window_events(ra, dec, site, t0):
    """First rise / transit / set after t0 within 24 h, for both limits; None where there is none. Returns rows or None when grazing."""
    f = star_observer(ra, dec, site)
    ts = t0 + np.arange(0, 1441) * 60.0
    az, zen, ha = f(ts)
    alt = 90.0 - np.degrees(zen)
    out = []
    # transit: hour angle crossing zero upwards
    tr = None
    for i in range(len(ts) - 1):
        if ha[i] < 0 <= ha[i + 1] and ha[i + 1] - ha[i] < 0.01:
            tr = bisect(lambda u: float(f(u)[2]), ts[i], ts[i + 1])
            break
    for lim in LIMITS:
        if abs(alt.max() - lim) < 0.5 or abs(alt.min() - lim) < 0.5:
            out.append(None)
            continue
        if alt.min() > lim:
            out.append(("above", None, tr, None))
            continue
        if alt.max() < lim:
            out.append(("below", None, tr, None))
            continue
        rise = sett = None
        for i in range(len(ts) - 1):
            a, b = alt[i] - lim, alt[i + 1] - lim
            g = lambda u: 90.0 - np.degrees(float(f(u)[1])) - lim
            if a < 0 <= b and rise is None:
                rise = bisect(g, ts[i], ts[i + 1])
            if a >= 0 > b and sett is None:
                sett = bisect(g, ts[i], ts[i + 1])
        out.append(("normal", rise, tr, sett))
    return out


def r(x, n=2):
    return None if x is None else round(float(x), n)


def main(path):
    fx = {
        "meta": {
            "generator": "crates/sky/tools/gen_fixtures.py",
            "reference": "pyerfa %s (ERFA, the library astropy %s uses); IAU 2006/2000A; UT1 = UTC; no polar motion; geometric (zero pressure)"
            % (erfa.__version__, __import__("astropy").__version__),
            "units": "angles in degrees, RA in DEGREES (0 to 360), times in unix seconds (UTC), site longitude EAST positive",
            "note": "synthetic sites; rows are arrays, see the field lists",
        },
        "sites": [{"name": n, "lat": la, "lon": lo, "height_m": h} for n, la, lo, h in SITES],
        "objects": [{"ra_deg": round(ra * 15.0, 6), "dec_deg": d} for ra, d in OBJECTS],
        "limits": LIMITS,
        "sun_limits": SUN_LIMITS,
    }
    ras = np.radians([o["ra_deg"] for o in fx["objects"]])
    decs = np.radians([o["dec_deg"] for o in fx["objects"]])

    # sidereal times
    sid = []
    for t in APPARENT_TIMES + ALTAZ_TIMES:
        u = unix(t)
        u1, u2, t1, t2, v1, v2 = dates(u)
        sid.append([u, round(float(np.degrees(erfa.gmst06(v1, v2, t1, t2))), 9), round(float(np.degrees(erfa.gst06a(v1, v2, t1, t2))), 9)])
    fx["sidereal_fields"] = ["t", "gmst_deg", "gast_deg"]
    fx["sidereal"] = sid

    # apparent place
    rows = []
    for t in APPARENT_TIMES:
        u = unix(t)
        _, _, t1, t2, _, _ = dates(u)
        ra_a, dec_a = apparent_of_date(ras, decs, t1, t2)
        for i in range(len(OBJECTS)):
            rows.append([i, u, round(float(np.degrees(ra_a[i])), 9), round(float(np.degrees(dec_a[i])), 9)])
    fx["apparent_fields"] = ["obj", "t", "ra_deg", "dec_deg"]
    fx["apparent"] = rows

    # alt/az
    rows = []
    for t in ALTAZ_TIMES:
        u = unix(t)
        u1, u2, *_ = dates(u)
        for si, (n, la, lo, h) in enumerate(SITES):
            aob, zob, hob, dob, rob, eo = erfa.atco13(ras, decs, 0.0, 0.0, 0.0, 0.0, u1, u2, 0.0, np.radians(lo), np.radians(la), h, 0.0, 0.0, 0.0, 15.0, 0.5, 0.55)
            for i in range(len(OBJECTS)):
                alt = 90.0 - np.degrees(zob[i])
                az = np.degrees(aob[i])
                rows.append([si, i, u, round(float(alt), 7), round(float(az), 7) if abs(alt) < 89.0 else None])
    fx["altaz_fields"] = ["site", "obj", "t", "alt_deg", "az_deg_from_north_through_east (null near the zenith)"]
    fx["altaz"] = rows

    # rise / transit / set windows
    rows = []
    for day in EVENT_DAYS:
        for si, site in enumerate(SITES):
            t0 = unix(day + (12, 0, 0)) - site[2] / 15.0 * 3600.0
            t0 = round(t0)
            for i, (ra, dec) in enumerate(zip(ras, decs)):
                res = window_events(ra, dec, site, t0)
                for li, e in enumerate(res):
                    if e is None:
                        continue
                    kind, rise, tr, sett = e
                    rows.append([si, i, t0, li, kind, r(rise), r(tr), r(sett)])
    fx["events_fields"] = ["site", "obj", "t0", "limit_index", "kind", "rise", "transit", "set"]
    fx["events"] = rows

    # twilight
    rows = []
    for day in TWILIGHT_DAYS:
        for si, site in enumerate(SITES):
            _, la, lo, h = site
            t0 = round(unix(day + (12, 0, 0)) - lo / 15.0 * 3600.0)
            ts = t0 + np.arange(0, 1441) * 60.0
            u1, u2, t1, t2, v1, v2 = dates(ts)
            ra_s, dec_s, _ = sun_apparent(t1, t2)
            gast = erfa.gst06a(v1, v2, t1, t2)
            alt = np.degrees(alt_of(ra_s, dec_s, gast, np.radians(lo), np.radians(la)))

            def galt(u):
                a1, a2, b1, b2, c1, c2 = dates(u)
                rs, ds, _ = sun_apparent(b1, b2)
                return float(np.degrees(alt_of(rs, ds, erfa.gst06a(c1, c2, b1, b2), np.radians(lo), np.radians(la))))

            for li, lim in enumerate(SUN_LIMITS):
                if abs(alt.max() - lim) < 0.3 or abs(alt.min() - lim) < 0.3:
                    continue
                if alt.min() > lim:
                    rows.append([si, t0, li, "above", None, None])
                    continue
                if alt.max() < lim:
                    rows.append([si, t0, li, "below", None, None])
                    continue
                down = up = None
                for i in range(len(ts) - 1):
                    a, b = alt[i] - lim, alt[i + 1] - lim
                    if a >= 0 > b and down is None:
                        down = bisect(lambda u: galt(u) - lim, ts[i], ts[i + 1])
                    if a < 0 <= b and up is None:
                        up = bisect(lambda u: galt(u) - lim, ts[i], ts[i + 1])
                rows.append([si, t0, li, "normal", r(down), r(up)])
    fx["twilight_fields"] = ["site", "t0", "sun_limit_index", "kind", "down (dusk)", "up (dawn)"]
    fx["twilight"] = rows

    # the Sun's apparent place and the separation of each object from it
    rows = []
    sep_rows = []
    for t in SEP_TIMES:
        u = unix(t)
        _, _, t1, t2, _, _ = dates(u)
        rs, ds, q = sun_apparent(t1, t2)
        rows.append([u, round(float(np.degrees(rs)), 9), round(float(np.degrees(ds)), 9)])
        ra_a, dec_a = apparent_of_date(ras, decs, t1, t2)
        for i in range(len(OBJECTS)):
            sep = erfa.seps(ra_a[i], dec_a[i], rs, ds)
            sep_rows.append([i, u, round(float(np.degrees(sep)), 9)])
    fx["sun_fields"] = ["t", "ra_deg", "dec_deg"]
    fx["sun"] = rows
    fx["sun_separation_fields"] = ["obj", "t", "separation_deg"]
    fx["sun_separation"] = sep_rows

    # the Moon, topocentric, from moon98 (informational: a shorter series than the app's)
    rows = []
    for t in MOON_TIMES:
        u = unix(t)
        u1, u2, t1, t2, v1, v2 = dates(u)
        pv = erfa.moon98(t1, t2)
        m = erfa.pnm06a(t1, t2)
        moon = m @ pv[0]
        gast = erfa.gst06a(v1, v2, t1, t2)
        for si, (n, la, lo, h) in enumerate(SITES):
            obs = erfa.gd2gc(1, np.radians(lo), np.radians(la), h) / AU_M
            ang = gast
            obs_td = np.array([obs[0] * np.cos(ang) - obs[1] * np.sin(ang), obs[0] * np.sin(ang) + obs[1] * np.cos(ang), obs[2]])
            v = moon - obs_td
            ra = np.arctan2(v[1], v[0]) % (2 * np.pi)
            dec = np.arcsin(v[2] / np.linalg.norm(v))
            alt = alt_of(ra, dec, gast, np.radians(lo), np.radians(la))
            rows.append([si, u, round(float(np.degrees(ra)), 7), round(float(np.degrees(dec)), 7), round(float(np.degrees(alt)), 6)])
    fx["moon_fields"] = ["site", "t", "ra_deg", "dec_deg", "alt_deg"]
    fx["moon"] = rows

    with open(path, "w") as fh:
        json.dump(fx, fh, separators=(",", ":"))
        fh.write("\n")
    print("wrote", path, {k: len(v) for k, v in fx.items() if isinstance(v, list)})


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "crates/sky/tests/fixtures/reference.json")
