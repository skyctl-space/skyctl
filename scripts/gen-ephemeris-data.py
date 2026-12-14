#!/usr/bin/env python3
"""Rebuild crates/tracking/data/*.txt from the authors' full series (see crates/tracking/data/README.md).

    scripts/gen-ephemeris-data.py <folder with VSOP87A.ear and ELP1..ELP36> [--vsop-min AU] [--elp-min ARCSEC] [--check]

The inputs are the files the authors publish at IMCCE (https://ftp.imcce.fr/pub/ephem/planets/vsop87/VSOP87A.ear and
https://ftp.imcce.fr/pub/ephem/moon/elp82b/ELP1 .. ELP36); this script only parses them, applies the constant corrections that the authors'
documentation prescribes, drops the terms smaller than a threshold and writes a compact text file. It evaluates nothing of its own except in
--check, which compares the truncated sums with the full ones to state the truncation error.

Standard library only (Python 3.8 or later).
"""
import math, os, random, sys

RAD = 648000.0 / math.pi  # arcseconds per radian
DEG = math.pi / 180.0


def parse_vsop(path):
    """{(variable 1..3, power of T): [(A, B, C), ...]} for X, Y, Z of the Earth, VSOP87A: sum of A cos(B + C T), T in Julian millennia."""
    series = {}
    key = None
    for line in open(path):
        if line.startswith(" VSOP87"):
            var = int(line.split("VARIABLE")[1].split()[0])
            power = int(line.split("*T**")[1].split()[0])
            key = (var, power)
            series[key] = []
            continue
        t = line.split()
        if len(t) < 18:
            continue
        # code, rank, 12 multipliers, S, K, A, B, C
        a, b, c = float(t[-3]), float(t[-2]), float(t[-1])
        series[key].append((a, b, c))
    return series


def vsop_eval(series, var, tm):
    return sum(tm ** p * sum(a * math.cos(b + c * tm) for a, b, c in terms) for (v, p), terms in series.items() if v == var)


# ELP2000-82B constants (the authors' notice and subroutine): Delaunay and planetary arguments.
W1 = [(218 + 18 / 60 + 59.95571 / 3600) * DEG, 1732559343.73604 / RAD, -5.8883 / RAD, 0.6604e-2 / RAD, -0.3169e-4 / RAD]
W2 = [(83 + 21 / 60 + 11.67475 / 3600) * DEG, 14643420.2632 / RAD, -38.2776 / RAD, -0.45047e-1 / RAD, 0.21301e-3 / RAD]
W3 = [(125 + 2 / 60 + 40.39816 / 3600) * DEG, -6967919.3622 / RAD, 6.3622 / RAD, 0.7625e-2 / RAD, -0.3586e-4 / RAD]
EART = [(100 + 27 / 60 + 59.22059 / 3600) * DEG, 129597742.2758 / RAD, -0.0202 / RAD, 0.9e-5 / RAD, 0.15e-6 / RAD]
PERI = [(102 + 56 / 60 + 14.42753 / 3600) * DEG, 1161.2283 / RAD, 0.5327 / RAD, -0.138e-3 / RAD, 0.0]
AM = 0.074801329518
ALFA = 0.002571881335
DTASM = 2 * ALFA / (3 * AM)
DELNU = 0.55604 / RAD / (1732559343.73604 / RAD)
DELE = 0.01789 / RAD
DELG = -0.08066 / RAD
DELNP = -0.06424 / RAD / (1732559343.73604 / RAD)
DELEP = -0.12879 / RAD
ATH = 384747.9806743165


def delaunay(k):
    """The Delaunay arguments D, l', l, F, coefficient k of T (k = 0 constant); the fourth is also what the notice calls del(4)."""
    w1, w2, w3, e, p = W1[k], W2[k], W3[k], EART[k], PERI[k]
    d = w1 - e + (math.pi if k == 0 else 0.0)
    lp = e - p
    l = w1 - w2
    f = w1 - w3
    return [d, lp, l, f]


def parse_elp(folder, threshold):
    """Terms as ('M', coord, amplitude, [4 ints]) for the main problem and ('L', coord, tpow, amplitude, phase_deg, [13 ints]) for the others.
    The 13 integers multiply, in order: D, l', l, F (Delaunay), the planetary mean longitudes of Mercury .. Neptune (8), the lunar mean longitude's
    precession term zeta."""
    out = []
    pre = [threshold, threshold, threshold * 1.86]  # arcsec, arcsec, km: 1 arcsecond of the Moon is about 1.86 km of distance
    for n in range(1, 37):
        coord = (n - 1) % 3
        rows = [l for l in open(os.path.join(folder, f"ELP{n}")).read().splitlines()[1:] if l.strip()]
        for line in rows:
            if n <= 3:
                ilu = [int(line[3 * i:3 * i + 3]) for i in range(4)]
                coef = [float(v) for v in line[12:].split()]
                tgv = coef[1] + DTASM * coef[5]
                c0 = coef[0]
                if n == 3:
                    c0 = c0 - 2.0 * c0 * DELNU / 3.0
                x = c0 + tgv * (DELNP - AM * DELNU) + coef[2] * DELG + coef[3] * DELE + coef[4] * DELEP
                if abs(x) >= pre[coord]:
                    out.append(("M", coord, x, ilu))
                continue
            if n in (4, 5, 6, 7, 8, 9) or n >= 22:
                iz = int(line[0:3]); ilu = [int(line[3 + 3 * i:6 + 3 * i]) for i in range(4)]
                pha, x = [float(v) for v in line[15:].split()[:2]]
                mult = ilu + [0] * 8 + [iz]
            else:
                ipla = [int(line[3 * i:3 * i + 3]) for i in range(11)]
                pha, x = [float(v) for v in line[33:].split()[:2]]
                if n < 16:  # table 1: 8 planets, then D, l, F multipliers (indices 9 to 11 of the notice: del 1, 3, 4)
                    mult = [ipla[8], 0, ipla[9], ipla[10]] + ipla[0:8] + [0]
                else:  # table 2: 7 planets, then D, l', l, F
                    mult = ipla[7:11] + ipla[0:7] + [0, 0]
            tpow = 0
            if 7 <= n <= 9 or 13 <= n <= 15 or 19 <= n <= 21 or 25 <= n <= 27:
                tpow = 1
            if 34 <= n <= 36:
                tpow = 2
            if abs(x) < pre[coord]:
                continue
            out.append(("L", coord, tpow, x, pha, mult))
    return out


def elp_args(t):
    """Values of the 13 linear arguments at t (Julian centuries): [D, l', l, F, p1..p8, zeta] with the constant and the T term only."""
    d = [delaunay(0)[i] + delaunay(1)[i] * t for i in range(4)]
    planets_c = [(252 + 15 / 60 + 3.25986 / 3600), (181 + 58 / 60 + 47.28305 / 3600), None, (355 + 25 / 60 + 59.78866 / 3600),
                 (34 + 21 / 60 + 5.34212 / 3600), (50 + 4 / 60 + 38.89694 / 3600), (314 + 3 / 60 + 18.01841 / 3600), (304 + 20 / 60 + 55.19575 / 3600)]
    planets_r = [538101628.68898, 210664136.43355, None, 68905077.59284, 10925660.42861, 4399609.65932, 1542481.19393, 786550.32074]
    p = []
    for c, r in zip(planets_c, planets_r):
        if c is None:
            p.append(EART[0] + EART[1] * t)
        else:
            p.append(c * DEG + r / RAD * t)
    zeta = W1[0] + (W1[1] + 5029.0966 / RAD) * t
    return d + p + [zeta]


def main_args(t):
    return [sum(delaunay(k)[i] * t ** k for k in range(5)) for i in range(4)]


def elp_eval(terms, t):
    lon = lat = dist = 0.0
    a13, a4 = elp_args(t), main_args(t)
    sums = [0.0, 0.0, 0.0]
    for term in terms:
        if term[0] == "M":
            _, c, x, ilu = term
            y = sum(m * a for m, a in zip(ilu, a4)) + (math.pi / 2 if c == 2 else 0.0)
            sums[c] += x * math.sin(math.fmod(y, 2 * math.pi))
        else:
            _, c, tp, x, pha, mult = term
            y = pha * DEG + sum(m * a for m, a in zip(mult, a13))
            sums[c] += x * t ** tp * math.sin(math.fmod(y, 2 * math.pi))
    return sums


CREDIT = {
    "vsop": "# Credit: VSOP87 (Bretagnon P., Francou G., Astronomy and Astrophysics 202, 309, 1988), numeric tables VSOP87A.ear as distributed by IMCCE, Observatoire de Paris /\n"
            "# Bureau des longitudes (https://ftp.imcce.fr/pub/ephem/planets/vsop87/). Truncated by amplitude; only the numbers were taken.\n",
    "elp": "# Credit: ELP2000-82B (Chapront-Touze M., Chapront J., Astronomy and Astrophysics 124, 50, 1983; A&A 190, 342, 1988), numeric tables ELP1 to ELP36 as distributed by IMCCE,\n"
           "# Observatoire de Paris / Bureau des longitudes (https://ftp.imcce.fr/pub/ephem/moon/elp82b/). Truncated by amplitude; only the numbers were taken.\n",
}


def write_vsop(series, path, threshold):
    n = 0
    with open(path, "w") as f:
        f.write(CREDIT["vsop"])
        f.write("# VSOP87A Earth, heliocentric dynamical ecliptic and equinox J2000, truncated; see README.md. Columns: variable (1 X, 2 Y, 3 Z), power of T (Julian\n"
                f"# millennia from J2000.0 TDB), A (AU), B (rad), C (rad per millennium): X = sum A T^p cos(B + C T). Terms with |A| >= {threshold:g} AU kept.\n")
        for (var, p), terms in sorted(series.items()):
            for a, b, c in terms:
                if abs(a) >= threshold:
                    f.write(f"{var} {p} {a:.11f} {b:.9f} {c:.9f}\n"); n += 1
    return n


def write_elp(terms, path, threshold):
    with open(path, "w") as f:
        f.write(CREDIT["elp"])
        f.write("# ELP2000-82B, truncated; see README.md. Constant corrections to the DE200 fit are already applied to the main problem amplitudes.\n"
                f"# Terms with an amplitude of at least {threshold:g} arcsecond (longitude, latitude) or {threshold * 1.86:.4g} km (distance) kept.\n"
                "# M coord amp i1 i2 i3 i4                    main problem: amp (arcsec or km) * sin(i.(D,l',l,F)); the distance is a cosine (+ pi/2 here)\n"
                "# L coord tpow amp phase_deg m1 .. m13       others: amp * T^tpow * sin(phase + m.(D,l',l,F,p1..p8,zeta)), only the constant and the T term of each argument\n")
        for t in terms:
            if t[0] == "M":
                f.write(f"M {t[1]} {t[2]:.6f} {' '.join(map(str, t[3]))}\n")
            else:
                f.write(f"L {t[1]} {t[2]} {t[3]:.6f} {t[4]:.5f} {' '.join(map(str, t[5]))}\n")
    return len(terms)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    opts = dict(a.lstrip("-").split("=", 1) if "=" in a else (a.lstrip("-"), True) for a in sys.argv[1:] if a.startswith("--"))
    if not args:
        print(__doc__); sys.exit(2)
    folder = args[0]
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "tracking", "data")
    vmin = float(opts.get("vsop-min", 1e-8)); emin = float(opts.get("elp-min", 0.002))
    vs = parse_vsop(os.path.join(folder, "VSOP87A.ear"))
    el = parse_elp(folder, emin)
    if "check" in opts:
        full_v = vs; trunc_v = {k: [t for t in v if abs(t[0]) >= vmin] for k, v in vs.items()}
        full_e = parse_elp(folder, 0.0); random.seed(1)
        worst_v = worst_e = [0.0, 0.0, 0.0]
        for _ in range(40):
            tm = random.uniform(-0.03, 0.05)  # 1970 to 2050
            dv = [vsop_eval(full_v, v, tm) - vsop_eval(trunc_v, v, tm) for v in (1, 2, 3)]
            worst_v = [max(w, abs(d) * 149597870.7) for w, d in zip(worst_v, dv)]
            t = tm * 10
            de = [a - b for a, b in zip(elp_eval(full_e, t), elp_eval(el, t))]
            worst_e = [max(w, abs(d)) for w, d in zip(worst_e, de)]
        # the authors' own check values (vsop87.chk) for the Earth at J2000.0: X, Y, Z in AU
        got = [vsop_eval(full_v, v, 0.0) for v in (1, 2, 3)]
        print("VSOP87A Earth at J2000.0, full series minus the authors' check value, km:", [round((g - w) * 149597870.7, 3) for g, w in zip(got, (-0.1771354586, 0.9672416237, -0.0000039000))])
        print("VSOP truncation, worst |dX|,|dY|,|dZ| km over 40 epochs 1970-2050:", [round(w, 3) for w in worst_v], "(1 km = 0.0014 arcsec at 1 AU)")
        print("ELP truncation, worst |dlon|, |dlat| arcsec, |ddist| km:", [round(w, 4) for w in worst_e])
        print("terms: vsop", sum(1 for v in trunc_v.values() for _ in v), "of", sum(len(v) for v in vs.values()), "; elp", len(el), "of", len(full_e))
        return
    n1 = write_vsop(vs, os.path.join(out, "vsop87a_earth.txt"), vmin)
    n2 = write_elp(el, os.path.join(out, "elp2000_82b.txt"), emin)
    print("wrote", n1, "VSOP87A terms and", n2, "ELP2000-82B terms")


main()
