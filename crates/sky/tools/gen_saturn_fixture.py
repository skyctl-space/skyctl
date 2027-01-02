#!/usr/bin/env python3
"""Builds tests/fixtures/saturn-horizons.json from JPL Horizons observer tables (run ONCE, by hand; the output is checked in).

The numbers are only ever used to CHECK `saturnian.rs`; nothing from Horizons is shipped or read at run time. Geocentric (CENTER='500@399'), 120
instants from 2026-01 to 2033-12 (spread over the fit window of `fit_saturn_moons.py` and a little beyond), asking for each of 603 604 605 606 608
the quantity 6 (offset from Saturn in arcseconds, RA*cos(Dec) east positive and Dec north positive, apparent of date) and for Saturn (699) 13, 14, 17, 20.

    gen_saturn_fixture.py > ../tests/fixtures/saturn-horizons.json
"""
import calendar, json, sys, time, urllib.parse, urllib.request

MONTHS = {m: i for i, m in enumerate(["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], 1)}
JD0 = 2458849.5 + 0.37  # 2020-01-01 plus a fraction
TL = [JD0 + i * 61.13 for i in range(120)]


def table(cmd, quantities):
    out = []
    for k in range(0, len(TL), 30):  # the address has a length limit: 30 instants a request
        q = {'format': 'text', 'COMMAND': "'%s'" % cmd, 'OBJ_DATA': 'NO', 'MAKE_EPHEM': 'YES', 'EPHEM_TYPE': 'OBSERVER', 'CENTER': "'500@399'",
             'TLIST': "\n".join('%.5f' % j for j in TL[k:k + 30]), 'QUANTITIES': "'%s'" % quantities, 'CSV_FORMAT': 'YES'}
        txt = urllib.request.urlopen('https://ssd.jpl.nasa.gov/api/horizons.api?' + urllib.parse.urlencode(q), timeout=120).read().decode()
        for line in txt.split('$$SOE')[1].split('$$EOE')[0].strip().splitlines():
            f = [c.strip() for c in line.split(',')]
            d, hm = f[0].split()
            y, mo, da = d.split('-')
            out.append((calendar.timegm((int(y), MONTHS[mo], int(da), int(hm[:2]), int(hm[3:5]), 0)), f[3:]))
    return out


def main():
    sat = table('699', '13,14,17,20')  # ang diam, sub lon, sub lat, NP.ang, NP.dist, delta, deldot
    moons = [table(str(i), '6') for i in (603, 604, 605, 606, 608)]
    cases = []
    for k, (unix, f) in enumerate(sat):
        c = {'unix': unix, 'ang_diam_arcsec': float(f[0]), 'sub_lat_deg': float(f[2]), 'np_ang_deg': float(f[3]), 'delta_au': float(f[5]), 'moons': []}
        for m in moons:
            mu, mf = m[k]
            assert mu == unix
            c['moons'].append({'x_arcsec': float(mf[0]), 'y_arcsec': float(mf[1])})
        cases.append(c)
    json.dump({'source': 'JPL Horizons observer tables (ssd.jpl.nasa.gov/api/horizons.api), fetched ' + time.strftime('%Y-%m-%d'),
               'note': 'check values only, never shipped; x east positive, y north positive, arcseconds, apparent of date; moons are Tethys, Dione, Rhea, Titan, Iapetus',
               'cases': cases}, sys.stdout, indent=1)
    print()


if __name__ == '__main__':
    main()
