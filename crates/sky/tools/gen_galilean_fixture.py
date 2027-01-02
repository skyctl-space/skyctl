#!/usr/bin/env python3
"""Builds tests/fixtures/galilean-horizons.json from JPL Horizons observer tables (run ONCE, by hand; the output is checked in).

The numbers are only ever used to CHECK `galilean.rs`; nothing from Horizons is shipped or read at run time.

Fetch (public API, no key), for each of 501 502 503 504 (quantities 6,20) and 599 (quantities 2,13,17,20), both from the geocentre
(CENTER='500@399') and from the Sun's centre (CENTER='500@10'), 2026-01-01 to 2028-01-01, STEP_SIZE='37 d', CSV_FORMAT='YES':

    curl -s -G https://ssd.jpl.nasa.gov/api/horizons.api --data-urlencode "format=text" --data-urlencode "COMMAND='501'" \
        --data-urlencode "CENTER='500@399'" --data-urlencode "EPHEM_TYPE='OBSERVER'" --data-urlencode "START_TIME='2026-01-01'" \
        --data-urlencode "STOP_TIME='2028-01-01'" --data-urlencode "STEP_SIZE='37 d'" --data-urlencode "QUANTITIES='6,20'" \
        --data-urlencode "CSV_FORMAT='YES'" -o geo-501.txt

then `python3 gen_galilean_fixture.py <folder with geo-50x.txt, geo-599.txt, sun-50x.txt, sun-599.txt> > ../tests/fixtures/galilean-horizons.json`.
"""
import calendar
import json
import sys
import time
from pathlib import Path

MONTHS = {m: i for i, m in enumerate(["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], 1)}


def rows(path):
    text = Path(path).read_text()
    body = text.split("$$SOE", 1)[1].split("$$EOE", 1)[0]
    out = []
    for line in body.strip().splitlines():
        f = [c.strip() for c in line.split(",")]
        d, hm = f[0].split()
        y, mo, da = d.split("-")
        unix = calendar.timegm((int(y), MONTHS[mo], int(da), int(hm[:2]), int(hm[3:5]), 0))
        out.append((unix, f[3:]))
    return out


def main(folder):
    folder = Path(folder)
    cases = []
    for view in ("geo", "sun"):
        jup = rows(folder / f"{view}-599.txt")
        sats = [rows(folder / f"{view}-50{k}.txt") for k in (1, 2, 3, 4)]
        for i, (unix, f) in enumerate(jup):
            # 599: RA, Dec (apparent), Ang-diam (arcsec), NP.ang, NP.dist, delta, deldot
            case = {"view": view, "unix": unix, "ang_diam_arcsec": float(f[2]), "np_ang_deg": float(f[3]), "delta_au": float(f[5]), "moons": []}
            for s in sats:
                su, sf = s[i]
                assert su == unix
                # 50x: X (sat-prim, arcsec, RA*cos Dec, east positive), Y (arcsec, north positive), SatPANG, delta, deldot
                case["moons"].append({"x_arcsec": float(sf[0]), "y_arcsec": float(sf[1]), "delta_au": float(sf[3])})
            cases.append(case)
    json.dump({"source": "JPL Horizons observer tables (ssd.jpl.nasa.gov/api/horizons.api), fetched " + time.strftime("%Y-%m-%d"),
               "note": "check values only, never shipped; x east positive, y north positive, arcseconds, apparent of date",
               "cases": cases}, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main(sys.argv[1])
