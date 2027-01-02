#!/usr/bin/env python3
"""Fits mean Kepler elements (with linearly precessing node and periapsis) of Saturn's bright moons to JPL Horizons' geometric positions
(satellite ephemeris sat441l, centre Saturn, ICRF) and prints the Rust table for `crates/sky/src/saturnian.rs`, and the errors of the fit.

Needs numpy and scipy. Horizons is asked for 1-day vectors over the fit window (default 2024 to 2036):

    fit_saturn_moons.py [datadir]         # datadir has tethys.txt ... iapetus.txt (Horizons CSV vectors); fetched when missing

Nothing from Horizons is shipped or read at run time: the elements below are ours (fitted), the fit window and the errors are the test's numbers.
"""
import os, sys, urllib.parse, urllib.request
import numpy as np
from scipy.optimize import least_squares

PERIOD_D = {'tethys': 1.887802, 'dione': 2.736915, 'rhea': 4.5175, 'titan': 15.945421, 'iapetus': 79.3215}  # nominal periods: the 1-day samples alias the inner moons
IDS = {'tethys': 603, 'dione': 604, 'rhea': 605, 'titan': 606, 'iapetus': 608}
START, STOP = '2024-01-01', '2036-01-01'
POLE_RA, POLE_DEC = np.radians(40.589), np.radians(83.537)  # IAU 2015 Saturn pole, J2000
J2000 = 2451545.0


def fetch(name, d):
    p = os.path.join(d, name + '.txt')
    if not os.path.exists(p):
        q = {'format': 'text', 'COMMAND': "'%d'" % IDS[name], 'OBJ_DATA': 'NO', 'MAKE_EPHEM': 'YES', 'EPHEM_TYPE': 'VECTORS', 'CENTER': "'@699'",
             'START_TIME': "'%s'" % START, 'STOP_TIME': "'%s'" % STOP, 'STEP_SIZE': "'1d'", 'REF_PLANE': "'FRAME'", 'REF_SYSTEM': "'ICRF'",
             'OUT_UNITS': "'KM-S'", 'VEC_TABLE': "'1'", 'CSV_FORMAT': 'YES', 'VEC_LABELS': 'NO'}
        open(p, 'w').write(urllib.request.urlopen('https://ssd.jpl.nasa.gov/api/horizons.api?' + urllib.parse.urlencode(q), timeout=120).read().decode())
    rows = open(p).read().split('$$SOE')[1].split('$$EOE')[0].strip().split('\n')
    a = np.array([[float(x) for x in (r.split(',')[0], *r.split(',')[2:5])] for r in rows])
    return a[:, 0] - J2000, a[:, 1:4]


def frame():
    z = np.array([np.cos(POLE_DEC) * np.cos(POLE_RA), np.cos(POLE_DEC) * np.sin(POLE_RA), np.sin(POLE_DEC)])
    x = np.array([-np.sin(POLE_RA), np.cos(POLE_RA), 0.0])
    return np.array([x, np.cross(z, x), z])  # rows: the axes of Saturn's equator frame in ICRF


def kepler(M, e):
    E = M + e * np.sin(M)
    for _ in range(8):
        E = E - (E - e * np.sin(E) - M) / (1 - e * np.cos(E))
    return E


def model(p, t):
    a, e, inc, node0, nodedot, w0, wdot, m0, n = p
    node, w, M = node0 + nodedot * t, w0 + wdot * t, m0 + n * t
    E = kepler(np.mod(M, 2 * np.pi), e)
    xo, yo = a * (np.cos(E) - e), a * np.sqrt(1 - e * e) * np.sin(E)
    cw, sw, cn, sn, ci, si = np.cos(w), np.sin(w), np.cos(node), np.sin(node), np.cos(inc), np.sin(inc)
    x = (cn * cw - sn * sw * ci) * xo + (-cn * sw - sn * cw * ci) * yo
    y = (sn * cw + cn * sw * ci) * xo + (-sn * sw + cn * cw * ci) * yo
    z = (sw * si) * xo + (cw * si) * yo
    return np.stack([x, y, z], axis=1)


def fit(t, r, name):
    r = r @ frame().T
    ang = np.unwrap(np.arctan2(r[:, 1], r[:, 0]))
    n = 2 * np.pi / PERIOD_D[name]
    a = np.median(np.linalg.norm(r, axis=1))
    best = None
    sub = slice(None, None, 2)  # every second day is enough once n is pinned by the nominal period
    tt, rr = t[sub], r[sub]
    for inc in (0.003, 0.02, 0.1, 0.3):
        for e in (0.003, 0.03):
            for w0 in (0.0, 3.0):
                for nd, wd in ((0.0, 0.0), (-0.003, 0.003), (-0.0005, 0.0005)):
                    p0 = [a, e, inc, 0.5, nd, w0, wd, ang[0] - w0, n]
                    try:
                        s = least_squares(lambda p: (model(p, tt) - rr).ravel() / 1000.0, p0, x_scale=[a, 0.01, 0.05, 1, 1e-3, 1, 1e-3, 1, abs(n)], max_nfev=200,
                                          bounds=([0.95 * a, 0.0, 0.0, -20, -0.05, -20, -0.05, -20, 0.98 * n], [1.05 * a, 0.2, 0.6, 20, 0.05, 20, 0.05, 20, 1.02 * n]))
                    except Exception as ex:
                        print("fit failed:", ex, file=sys.stderr)
                        continue
                    if best is None or s.cost < best.cost:
                        best = s
    return best.x, np.linalg.norm(model(best.x, t) - r, axis=1)


if __name__ == '__main__':
    d = sys.argv[1] if len(sys.argv) > 1 else '.'
    os.makedirs(d, exist_ok=True)
    for name in IDS:
        t, r = fetch(name, d)
        p, err = fit(t, r, name)
        print(f'// {name}: worst {err.max() / 60268:.3f} Saturn radii, rms {np.sqrt((err ** 2).mean()) / 60268:.3f}')
        print(f'{name}: ' + ', '.join(repr(float(v)) for v in p))
