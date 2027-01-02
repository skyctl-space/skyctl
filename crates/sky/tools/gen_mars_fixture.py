#!/usr/bin/env python3
"""Builds tests/fixtures/mars-horizons.json from a JPL Horizons observer table (run ONCE, by hand; the output is checked in).

Check values only for `mars.rs`, never shipped: geocentric (CENTER='500@399'), 60 instants from 2024-01 to 2035-12, Mars (499) quantities 10 (illuminated
fraction, percent), 14 (sub-observer longitude, WEST positive, and latitude), 17 (north pole position angle), 20 (range), 24 (phase angle).

    gen_mars_fixture.py > ../tests/fixtures/mars-horizons.json
"""
import calendar, json, sys, time, urllib.parse, urllib.request

MONTHS = {m: i for i, m in enumerate(["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], 1)}
JD0 = 2460310.5 + 0.37  # 2024-01-01 plus a fraction
TL = [JD0 + i * 71.17 for i in range(60)]


def main():
    cases = []
    for k in range(0, len(TL), 30):
        q = {'format': 'text', 'COMMAND': "'499'", 'OBJ_DATA': 'NO', 'MAKE_EPHEM': 'YES', 'EPHEM_TYPE': 'OBSERVER', 'CENTER': "'500@399'",
             'TLIST': "\n".join('%.5f' % j for j in TL[k:k + 30]), 'QUANTITIES': "'10,14,17,20,24'", 'CSV_FORMAT': 'YES'}
        txt = urllib.request.urlopen('https://ssd.jpl.nasa.gov/api/horizons.api?' + urllib.parse.urlencode(q), timeout=120).read().decode()
        head = [c.strip() for c in txt.split('$$SOE')[0].strip().splitlines()[-2].split(',')]
        for line in txt.split('$$SOE')[1].split('$$EOE')[0].strip().splitlines():
            f = [c.strip() for c in line.split(',')]
            d, hm = f[0].split()
            y, mo, da = d.split('-')
            row = dict(zip(head, f))
            cases.append({'unix': calendar.timegm((int(y), MONTHS[mo], int(da), int(hm[:2]), int(hm[3:5]), 0)),
                          'illum_pct': float(row['Illu%']), 'sub_lon_west_deg': float(row['ObsSub-LON']), 'sub_lat_deg': float(row['ObsSub-LAT']),
                          'np_ang_deg': float(row['NP.ang']), 'delta_au': float(row['delta']), 'phase_deg': float(row['S-T-O'])})
    json.dump({'source': 'JPL Horizons observer tables (ssd.jpl.nasa.gov/api/horizons.api), fetched ' + time.strftime('%Y-%m-%d'),
               'note': 'check values only, never shipped; sub-observer longitude west positive, latitude planetographic', 'cases': cases}, sys.stdout, indent=1)
    print()


if __name__ == '__main__':
    main()
