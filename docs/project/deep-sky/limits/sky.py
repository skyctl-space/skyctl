# The invented sky of these mockups: a made-up latitude, a made-up horizon, tonight's targets' paths. Not a real site.
import math
LAT = 45.0  # invented
# invented horizon: (azimuth, altitude) from north through east; names say what the person drew there
HZ = [(0, 9), (20, 11), (34, 8), (50, 15), (60, 26), (68, 35), (76, 41), (84, 47), (92, 43), (100, 48), (108, 42), (116, 36), (124, 27),
      (134, 18), (148, 11), (162, 7), (180, 6), (198, 8), (210, 9), (213, 33), (220, 36), (232, 36), (246, 36), (252, 34), (255, 12), (272, 10),
      (290, 15), (304, 22), (316, 27), (328, 19), (344, 10)]
NAMES = [((55, 130), 'the trees'), ((211, 255), 'the roof'), ((295, 335), 'the walnut')]

def hz(az):
    az %= 360
    pts = HZ + [(HZ[0][0] + 360, HZ[0][1])]
    prev = (HZ[-1][0] - 360, HZ[-1][1])
    for a, h in pts:
        if az <= a:
            pa, ph = prev
            return ph + (h - ph) * (az - pa) / (a - pa) if a != pa else h
        prev = (a, h)
    return HZ[0][1]

def name_at(az):
    for (a, b), n in NAMES:
        if a <= az % 360 <= b: return n
    return 'your horizon'

def lst(t):  # local hours 18..30.5 -> LST hours (late December, invented longitude at the zone centre)
    return (6.17 + (t - 24) * 1.0027) % 24

def altaz(ra_h, dec, t):
    ha = math.radians((lst(t) - ra_h) * 15); d = math.radians(dec); p = math.radians(LAT)
    s = math.sin(p) * math.sin(d) + math.cos(p) * math.cos(d) * math.cos(ha)
    alt = math.degrees(math.asin(s))
    az = math.degrees(math.atan2(-math.sin(ha) * math.cos(d), math.cos(p) * math.sin(d) - math.sin(p) * math.cos(d) * math.cos(ha))) % 360
    return alt, az

OBJ = {  # ra hours, dec
    'cal': (4.00, 36.4), 'ros': (6.53, 4.95), 'fla': (5.27, 34.3), 'm81': (9.93, 69.07), 'hor': (5.68, -2.45), 'cone': (6.69, 9.9),
    'jel': (6.28, 22.5), 'soul': (2.85, 60.4), 'crab': (5.58, 22.0), 'ple': (3.79, 24.1), 'heart': (2.55, 61.5),
}

def hhmm(t):
    t %= 24; h = int(t); m = int(round((t - h) * 60))
    if m == 60: h, m = (h + 1) % 24, 0
    return f'{h:02d}:{m:02d}'

def spans(k, lo=30.0, use_hz=True, hi=None, t0=18.0, t1=30.5, step=1 / 60):
    """stretches of the night the target is above lo (and the horizon, and under hi)"""
    out = []; cur = None; t = t0
    while t <= t1 + 1e-9:
        alt, az = altaz(*OBJ[k], t)
        ok = alt >= lo and (not use_hz or alt >= hz(az)) and (hi is None or alt <= hi)
        if ok and cur is None: cur = t
        if not ok and cur is not None: out.append((cur, t)); cur = None
        t += step
    if cur is not None: out.append((cur, t1))
    return out

if __name__ == '__main__':
    for k in OBJ:
        a = spans(k, use_hz=False); b = spans(k)
        print(k, [(hhmm(x), hhmm(y)) for x, y in a], '| with horizon', [(hhmm(x), hhmm(y)) for x, y in b])
    for t in (18.92, 23.5, 23.67, 4.67 + 24, 4.0 + 24):
        print(hhmm(t), 'ros', [round(v) for v in altaz(*OBJ['ros'], t)], 'cal', [round(v) for v in altaz(*OBJ['cal'], t)])
    print('cal max', max(altaz(*OBJ['cal'], 18 + i / 60)[0] for i in range(750)))
