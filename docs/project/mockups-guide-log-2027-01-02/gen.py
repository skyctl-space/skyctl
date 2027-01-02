# Guide log analysis in Logs: mockups for the owner's review (2027-01-02). Static, not product code.
# Reuses the approved language: the Guiding Assistant pages' helpers (../deep-sky/guiding-assistant/gen.py, up to its page calls),
# which load the planning and sequencer helpers and ../deep-sky/visual/lib.py. Run: python3 gen.py
# Every time, number and night here is invented; no real log was used.
import os, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
DS = os.path.join(HERE, '..', 'deep-sky')
GA = os.path.join(DS, 'guiding-assistant', 'gen.py')
os.environ['SKYCTL_DS'] = DS
src = open(GA).read().split('\np05()\n')[0]
G = {'__file__': os.path.join(HERE, 'gen.py'), '__name__': 'galib'}
exec(compile(src, GA, 'exec'), G)
S = G['S']; lib = G['lib']
ic, badge, num = lib.ic, lib.badge, lib.num
sw, stat, runbar, frames = S['sw'], S['stat'], S['runbar'], G['frames']
device = G['device']

lib.EXT_CSS += r"""
/* ---- 2027-01-02 guide log analysis mockups: layouts of existing parts only ---- */
body.red{--plot-bg:#060000}
.legend{font-size:12px}.st.ch{font-size:12px}
.ws.gl{grid-template-columns:1fr 340px;grid-template-rows:auto 1fr}
.ws.gl>.span{grid-column:1/3}
.gsvg{display:block;overflow:visible}
.gsvg text{font-family:system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;font-size:12px;fill:var(--faint)}
.gsvg text.b{fill:var(--fg);font-weight:700}
.gsvg text.w{fill:var(--warn)}
.gsvg text.a{fill:var(--accent);font-weight:700}
.glane{display:grid;grid-template-columns:96px 1fr;align-items:center;gap:0}
.glane>span{font-size:12px;color:var(--faint);display:flex;gap:6px;align-items:center}
.fnd{display:flex;flex-direction:column;gap:4px;overflow:hidden}
.fi{display:grid;grid-template-columns:18px 1fr;gap:2px 8px;padding:7px 8px;border-radius:7px;border:1px solid var(--line-soft);background:var(--bg);font-size:13px}
.fi .g{font-size:12px;line-height:18px}
.fi .g.w{color:var(--warn)}.fi .g.i{color:var(--info)}.fi .g.o{color:var(--ok)}
.fi small{grid-column:2;color:var(--faint);font-size:12px}
.fi.sel{border-color:var(--accent);background:#211814}
body.red .fi.sel{background:var(--raised);border-width:2px}
body.red .fi .g{color:var(--fg)}
a.lk{color:var(--link);text-decoration:underline;font-size:12px;cursor:pointer}
body.red a.lk{color:var(--fg)}
.theirs{display:inline-flex;align-items:center;gap:6px;min-height:26px;padding:0 10px;border-radius:99px;border:1.5px dashed var(--info);color:var(--info);font-size:12px;font-weight:700;white-space:nowrap}
body.red .theirs{border-color:var(--fg);color:var(--fg)}
.dtab{width:100%;border-collapse:collapse;font-size:13px}
.dtab th,.dtab td{padding:5px 6px;border-bottom:1px solid var(--line-soft);text-align:left;white-space:nowrap}
.dtab th{font-size:12px;color:var(--faint);font-weight:600}
.dtab td.n{text-align:right;font-variant-numeric:tabular-nums}
.dtab tr.sel td{background:#211814}
body.red .dtab tr.sel td{background:var(--raised)}
.ok-t{color:var(--ok)}.w-t{color:var(--warn)}
body.red .ok-t,body.red .w-t{color:var(--fg)}
.pop3{position:absolute;z-index:8;background:#1d1917;border:1px solid var(--line);border-radius:10px;box-shadow:0 10px 28px rgba(0,0,0,.6);padding:10px 12px;display:flex;flex-direction:column;gap:6px;font-size:13px}
body.red .pop3{background:var(--surface)}
.empty{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px;text-align:center;flex:1;color:var(--muted);font-size:13px}
.empty b{font-size:15px;color:var(--fg)}
.prog2{width:260px;height:6px;border-radius:3px;background:var(--line-soft);overflow:hidden}.prog2 i{display:block;height:6px;background:var(--accent)}
.lrow{display:grid;grid-template-columns:1fr auto;gap:2px 10px;padding:7px 9px;border:1px solid var(--line-soft);border-radius:8px;background:var(--bg);font-size:13px}
.lrow small{color:var(--faint);font-size:12px}
.lrow.sel{border-color:var(--accent)}
.rulet{width:100%;border-collapse:collapse;font-size:12.5px}
.rulet th,.rulet td{border-bottom:1px solid var(--line-soft);padding:6px 8px;text-align:left;vertical-align:top}
.rulet th{color:var(--faint);font-weight:600;font-size:12px}
.rulet td{color:var(--muted)}.rulet td:first-child{color:var(--fg);width:30%}
.rulet td b{color:var(--fg)}
.rulet .g{color:var(--warn)}.rulet .gi{color:var(--info)}
body.red .rulet .g,body.red .rulet .gi{color:var(--fg)}
.boardw{padding:18px 22px;display:flex;flex-direction:column;gap:10px}
body.red .gsvg text.w,body.red .gsvg text.a{fill:var(--fg)}
"""

NAV = [('index.html', 'Index'), ('01-entry.html', '1. The entry'), ('02-over-time.html', '2. A stretch over time'),
       ('03-scatter.html', '3. Scatter and histograms'), ('04-frequencies.html', '4. Periodic error'),
       ('05-dithers.html', '5. Dither and settle'), ('06-what-happened.html', '6. What happened here'),
       ('07-other-log.html', '7. Another log'), ('08-phone-and-states.html', '8. Phone, empty and loading')]
G['NAV'] = NAV
write = G['write']; shots = G['shots']

def topbar(now='23:40', now_h=23.67):
    return lib.topbar(now, now_h, clock_note='Dark 18:52 – 06:31 · Moon 12 %')

RB = runbar('Running', 'run', '1 California Nebula · Ha 48 of 80', 'Ends 04:40 · next: 2 Rosette Nebula at 01:10',
            '<button>Pause</button><button>More</button><button class="stopm">Stop motion</button>', prog=58)

# ================================================================ the invented night
# Guide camera ASI462MM on a guide scope, 1.20″/px, 2 s frames. Stretch A 19:02-22:38 (west), flip 22:41, stretch B 22:47-now (east, live).
SCALE = 1.20
H0 = 19.0 + 2 / 60           # stretch A start
HA_END = 22.0 + 38 / 60
HB0 = 22.0 + 47 / 60
NOW = 23.0 + 40 / 60
DITHERS_A = [19.5, 19.75, 20.0, 20.25, 20.5, 20.92, 21.083, 21.33, 21.58, 21.83, 22.08, 22.33]
DITHERS_B = [23.08, 23.33, 23.58]
SLOW = 21.083                # the dither that timed out
LOST = (20.0 + 41 / 60, 20.0 + 41 / 60 + 40 / 3600)   # star lost 40 s (cloud)
FADE = (20.0 + 38 / 60, 20.0 + 45 / 60)
POLAR = (21.0 + 10 / 60, 21.0 + 31 / 60)              # Dec pulls north only
OSC = (23.0 + 2 / 60, 23.0 + 21 / 60)                 # RA oscillates every 2 frames

def hm(h):
    h %= 24
    return f'{int(h):02d}:{int(round((h - int(h)) * 60)) % 60:02d}'

def series_at(h0, h1, step_s=2.0, seed=1):
    """Synthetic guided error (arcsec), pulses (ms), SNR, HFD for one stretch: one entry per frame."""
    r = random.Random(seed)
    n = int((h1 - h0) * 3600 / step_s)
    out = []
    last_ra = 0
    for i in range(n):
        h = h0 + i * step_s / 3600
        ra = r.gauss(0, .36) + .22 * math.sin(2 * math.pi * (h * 3600) / 430)
        dec = r.gauss(0, .33)
        settle = False
        for d in DITHERS_A + DITHERS_B:
            dt = (h - d) * 3600
            tau = 26 if d == SLOW else 5
            if 0 <= dt < (80 if d == SLOW else 24):
                ra += 5.2 * math.exp(-dt / tau) * (1 if (int(d * 100) % 2) else -1)
                dec += 3.6 * math.exp(-dt / tau)
                settle = True
        if POLAR[0] <= h < POLAR[1]:
            dec -= .42 + .08 * math.sin(i / 7)
        if OSC[0] <= h < OSC[1]:
            ra = (.95 if i % 2 else -.95) + r.gauss(0, .2)
        lost = LOST[0] <= h < LOST[1]
        snr = 38 + r.gauss(0, 1.6)
        hfd = 2.6 + r.gauss(0, .06)
        if FADE[0] <= h < FADE[1]:
            k = 1 - math.sin(math.pi * (h - FADE[0]) / (FADE[1] - FADE[0])) * .88
            snr *= k; hfd += (1 - k) * 1.6
        ra_ms = 0 if abs(ra) < .3 else -ra / SCALE * 140 * .7
        dec_ms = 0 if abs(dec) < .34 else -dec / SCALE * 140
        if POLAR[0] <= h < POLAR[1]:
            dec_ms = abs(dec_ms) if dec_ms else 60
        out.append(dict(h=h, ra=None if lost else ra, dec=None if lost else dec, ra_ms=0 if lost else ra_ms,
                        dec_ms=0 if lost else dec_ms, snr=snr if not lost else 3.1, hfd=hfd, settle=settle, lost=lost))
        last_ra = ra
    return out

A = series_at(H0, HA_END, seed=1)
B = series_at(HB0, NOW, seed=2)
ALL = A + B

def rms(vals):
    v = [x for x in vals if x is not None]
    if not v: return 0
    m = sum(v) / len(v)
    return math.sqrt(sum((x - m) ** 2 for x in v) / len(v))

def stats(rows, excl=True):
    rr = [x for x in rows if not (excl and x['settle'])]
    ra = rms([x['ra'] for x in rr]); dec = rms([x['dec'] for x in rr])
    return ra, dec, math.hypot(ra, dec)

# ================================================================ drawing helpers (SVG at the exact pixel size, so 12 px text is 12 px)
def xmap(h0, h1, w, pad=0):
    return lambda h: pad + (h - h0) / (h1 - h0) * (w - 2 * pad)

def ticks(h0, h1, w, y, step_min=None, X=None):
    span = (h1 - h0) * 60
    step = step_min or next((c for c in (1, 2, 5, 10, 15, 30, 60, 120) if w / (span / c) >= 64), 120)
    X = X or xmap(h0, h1, w)
    t = math.ceil(h0 * 60 / step) * step
    out = ''
    while t <= h1 * 60:
        x = X(t / 60)
        if x < 18 or x > w - 18:
            t += step; continue
        out += f'<line x1="{x:.1f}" x2="{x:.1f}" y1="0" y2="{y-14}" stroke="var(--line-soft)" stroke-dasharray="2 4"/>'
        out += f'<text x="{x:.1f}" y="{y}" text-anchor="middle">{hm(t / 60)}</text>'
        t += step
    return out

def poly(pts, style):
    segs, cur = [], []
    for p in pts:
        if p is None:
            if len(cur) > 1: segs.append(cur)
            cur = []
        else:
            cur.append(p)
    if len(cur) > 1: segs.append(cur)
    return ''.join(f'<polyline points="{" ".join(f"{x:.1f},{y:.1f}" for x, y in s)}" fill="none" {style}/>' for s in segs)

RA_STYLE = 'stroke="var(--info)" stroke-width="1.4"'
DEC_STYLE = 'stroke="var(--warn)" stroke-width="1.4" stroke-dasharray="4 2"'

def decimate(rows, h0, h1, w):
    """One value per pixel column: the frame with the largest error (the envelope a real viewer draws)."""
    cols = {}
    X = xmap(h0, h1, w)
    for r in rows:
        if r['h'] < h0 or r['h'] > h1: continue
        c = int(X(r['h']))
        cols.setdefault(c, []).append(r)
    return [cols[c] for c in sorted(cols)]

def marks(h0, h1, w, y, sel_lost=False):
    """Event shapes on the graph's top row: dither diamond, flip arrows, calibration cross, star lost triangle."""
    X = xmap(h0, h1, w)
    s = ''
    for d in DITHERS_A + DITHERS_B:
        if h0 <= d <= h1:
            x = X(d); s += f'<path d="M{x:.1f} {y-6}l5 6-5 6-5-6z" fill="none" stroke="var(--muted)" stroke-width="1.3"/>'
    if h0 <= 22.68 <= h1:
        x = X(22.68); s += f'<path d="M{x-7:.1f} {y-2}h14m-4-4l4 4-4 4M{x+7:.1f} {y+4}h-14m4-4l-4 4" fill="none" stroke="var(--fg)" stroke-width="1.3"/>'
    if h0 <= 18.97 <= h1 or h0 <= HB0 - .01 <= h1:
        for c in (18.97, HB0 - .005):
            if h0 <= c <= h1:
                x = X(c); s += f'<circle cx="{x:.1f}" cy="{y}" r="5.5" fill="none" stroke="var(--fg)" stroke-width="1.3"/><path d="M{x-8:.1f} {y}h16M{x:.1f} {y-8}v16" stroke="var(--fg)" stroke-width="1.1"/>'
    if h0 <= LOST[0] <= h1:
        x = X(LOST[0]); s += f'<path d="M{x:.1f} {y-7}l7 13h-14z" fill="var(--warn)"/>'
        if sel_lost: s += f'<circle cx="{x:.1f}" cy="{y}" r="11" fill="none" stroke="var(--accent)" stroke-width="1.6"/>'
    return s

def error_plot(rows, h0, h1, w, h, lim=4.0, settle_shade=True, hl=None, live=False, excl=True, gaps=(), ev=True):
    X = xmap(h0, h1, w)
    top = 22; bot = h - 20
    Y = lambda v: top + (bot - top) * (1 - (max(-lim, min(lim, v)) + lim) / (2 * lim))
    s = [f'<svg class="gsvg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">']
    s.append(f'<rect x="0" y="{top}" width="{w}" height="{bot-top}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>')
    if hl:
        x0, x1 = X(max(h0, hl[0])), X(min(h1, hl[1]))
        s.append(f'<rect x="{x0:.1f}" y="{top}" width="{x1-x0:.1f}" height="{bot-top}" fill="var(--accent)" opacity=".13"/>'
                 f'<rect x="{x0:.1f}" y="{top}" width="{x1-x0:.1f}" height="{bot-top}" fill="none" stroke="var(--accent)" stroke-width="1.5"/>')
    if settle_shade:
        for d in DITHERS_A + DITHERS_B:
            dur = (70 if d == SLOW else 22) / 3600
            if d + dur < h0 or d > h1: continue
            x0, x1 = X(max(h0, d)), X(min(h1, d + dur))
            pat = 'url(#hatch)' if excl else 'var(--line-soft)'
            s.append(f'<rect x="{x0:.1f}" y="{top}" width="{max(1.5, x1-x0):.1f}" height="{bot-top}" fill="{pat}" opacity="{.9 if excl else .45}"/>')
    for g0, g1 in gaps:
        x0, x1 = X(g0), X(g1)
        s.append(f'<rect x="{x0:.1f}" y="{top}" width="{x1-x0:.1f}" height="{bot-top}" fill="var(--bg)"/><text x="{(x0+x1)/2:.1f}" y="{(top+bot)/2+4:.0f}" text-anchor="middle">flip, no guiding</text>')
    s.append('<defs><pattern id="hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="6" height="6" fill="none"/><line x1="0" y1="0" x2="0" y2="6" stroke="var(--line)" stroke-width="2"/></pattern></defs>')
    for v in (lim / 2, -lim / 2):
        s.append(f'<line x1="0" x2="{w}" y1="{Y(v):.1f}" y2="{Y(v):.1f}" stroke="var(--line-soft)" stroke-dasharray="2 4"/>')
    s.append(f'<line x1="0" x2="{w}" y1="{Y(0):.1f}" y2="{Y(0):.1f}" stroke="var(--line)"/>')
    s.append(ticks(h0, h1, w, h - 4))
    cols = decimate(rows, h0, h1, w)
    ra_pts, dec_pts = [], []
    prev = None
    for c in cols:
        hh = c[0]['h']
        if prev is not None and hh - prev > 60 / 3600: ra_pts.append(None); dec_pts.append(None)
        prev = c[-1]['h']
        ras = [r['ra'] for r in c if r['ra'] is not None]; decs = [r['dec'] for r in c if r['dec'] is not None]
        if not ras: ra_pts.append(None); dec_pts.append(None); continue
        pick = lambda v: max(v, key=abs) if len(c) > 3 else v[len(v) // 2]
        ra_pts.append((X(hh), Y(pick(ras)))); dec_pts.append((X(hh), Y(pick(decs))))
    s.append(poly(ra_pts, RA_STYLE)); s.append(poly(dec_pts, DEC_STYLE))
    s.append(f'<text x="4" y="{top+14}">+{lim:g}″</text><text x="4" y="{bot-4}">−{lim:g}″</text>')
    if ev: s.append(marks(h0, h1, w, 10, sel_lost=bool(hl and hl[0] <= LOST[0] <= hl[1])))
    if live:
        s.append(f'<line x1="{w-1}" x2="{w-1}" y1="{top}" y2="{bot}" stroke="var(--fg)" stroke-width="2"/><text x="{w-6}" y="{top+14}" text-anchor="end" class="b">now</text>')
    s.append('</svg>')
    return ''.join(s)

def pulse_plot(rows, h0, h1, w, h):
    X = xmap(h0, h1, w)
    mid1 = h * .3; mid2 = h * .75
    s = [f'<svg class="gsvg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">',
         f'<rect x="0" y="0" width="{w}" height="{h}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>',
         f'<line x1="0" x2="{w}" y1="{mid1}" y2="{mid1}" stroke="var(--line)"/><line x1="0" x2="{w}" y1="{mid2}" y2="{mid2}" stroke="var(--line)"/>']
    for c in decimate(rows, h0, h1, w):
        x = X(c[0]['h'])
        ra = max((r['ra_ms'] for r in c), key=abs); dec = max((r['dec_ms'] for r in c), key=abs)
        if ra: s.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{mid1}" y2="{mid1 - max(-1, min(1, ra / 350)) * (h*.26):.1f}" stroke="var(--info)" stroke-width="1.2"/>')
        if dec: s.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{mid2}" y2="{mid2 - max(-1, min(1, dec / 350)) * (h*.2):.1f}" stroke="var(--warn)" stroke-width="1.2" stroke-dasharray="2 1"/>')
    s.append(f'<text x="{w-4}" y="14" text-anchor="end">RA · W up, E down</text><text x="{w-4}" y="{h-5}" text-anchor="end">Dec · N up, S down</text></svg>')
    return ''.join(s)

def star_plot(rows, h0, h1, w, h):
    X = xmap(h0, h1, w)
    Ys = lambda v: 4 + (h - 8) * (1 - min(50, v) / 50)
    Yh = lambda v: 4 + (h - 8) * (1 - (v - 1.5) / 3.5)
    snr, hfd = [], []
    for c in decimate(rows, h0, h1, w):
        x = X(c[0]['h'])
        snr.append((x, Ys(min(r['snr'] for r in c)))); hfd.append((x, Yh(max(r['hfd'] for r in c))))
    return (f'<svg class="gsvg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect x="0" y="0" width="{w}" height="{h}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>'
            + poly(snr, 'stroke="var(--fg)" stroke-width="1.2" opacity=".8"') + poly(hfd, 'stroke="var(--muted)" stroke-width="1.2" stroke-dasharray="1 2"')
            + '</svg>')

def legend(extra=''):
    return ('<div class="legend"><span><i style="border-color:var(--info)"></i>RA</span><span><i class="d" style="border-color:var(--warn)"></i>Dec</span>'
            '<span>◇ dither</span><span>▨ settling, left out</span><span>⊕ calibration</span><span>⇄ flip</span><span class="w-t">▲ star lost</span>' + extra + '</div>')

# ================================================================ the Logs screen parts
def tl_full(sel=None, pop='', lw=1092):
    """The approved Logs timeline (visual/10-logs), tonight's lanes; sel = a guiding stretch outlined."""
    LW = lw - 86
    T0, T1 = 15.5, 30.5
    tx = lambda t: ((t + 24 if t < 12 else t) - T0) / (T1 - T0) * LW
    def lane(icon, name, svg, extra=''):
        return f'<div class="lane"><span>{ic(icon,"s")}{name}</span><div class="lt"><svg viewBox="0 0 {LW} 30" preserveAspectRatio="none">{svg}</svg>{extra}</div></div>'
    nowx = tx(NOW)
    sky = (f'<defs><linearGradient id="sk" x1="0" x2="1"><stop offset="0" stop-color="#6b5a70"/><stop offset="{tx(17.3)/LW:.3f}" stop-color="#3a3350"/>'
           f'<stop offset="{tx(18.87)/LW:.3f}" stop-color="#06060e"/><stop offset="{tx(6.52)/LW:.3f}" stop-color="#06060e"/><stop offset="1" stop-color="#3a3350"/></linearGradient></defs>'
           f'<rect x="0" y="4" width="{LW}" height="22" rx="4" fill="url(#sk)"/>')
    def bar(a, b, col, label, plan=False, ink='#0e0c0b'):
        x0, x1 = tx(a), tx(b)
        return (f'<rect x="{x0:.1f}" y="6" width="{x1-x0:.1f}" height="18" rx="4" fill="{col}" opacity="{.35 if plan else 1}"/>'
                f'<text x="{x0+5:.1f}" y="19" font-size="12" font-weight="800" fill="{ink if not plan else "var(--fg)"}">{label}</text>')
    run = (bar(16.17, 17.23, '#6a6290', 'Darks', ink='#fff') + bar(18.92, NOW, 'var(--c1)', '1 California · Ha')
           + bar(NOW, 1.0, 'var(--c1)', '', plan=True) + bar(1.17, 4.67, 'var(--c2)', '2 Rosette (planned)', plan=True))
    gd = (f'<rect x="{tx(H0):.1f}" y="9" width="{tx(HA_END)-tx(H0):.1f}" height="12" rx="3" fill="var(--ok)" opacity=".75"/>'
          f'<rect x="{tx(LOST[0]):.1f}" y="9" width="3" height="12" fill="var(--warn)"/>'
          f'<rect x="{tx(HB0):.1f}" y="9" width="{tx(NOW)-tx(HB0):.1f}" height="12" rx="3" fill="var(--ok)" opacity=".75"/>'
          f'<rect x="{tx(OSC[0]):.1f}" y="9" width="{tx(OSC[1])-tx(OSC[0]):.1f}" height="12" fill="var(--warn)" opacity=".9"/>')
    if sel:
        a, b = sel
        gd += f'<rect x="{tx(a)-2:.1f}" y="4" width="{tx(b)-tx(a)+4:.1f}" height="22" rx="5" fill="none" stroke="var(--accent)" stroke-width="2"/>'
    mo = (f'<path d="M{tx(18.88):.1f} 15h14m-5-5l5 5-5 5" stroke="var(--fg)" fill="none" stroke-width="1.5"/>'
          f'<path d="M{tx(22.68):.1f} 7l8 8-8 8-8-8z" fill="none" stroke="var(--fg)"/><text x="{tx(22.68)+10:.0f}" y="20" fill="var(--faint)" font-size="12">flip 22:41</text>')
    nd = ''.join(f'<path d="M{tx(t):.1f} 6l7 13h-14z" fill="var(--warn)"/>' for t in (15.67, LOST[0], 21.08, OSC[0]))
    nowl = (f'<div style="position:absolute;left:{86+nowx:.1f}px;top:0;bottom:20px;width:2px;background:var(--fg);z-index:2"></div>'
            f'<div style="position:absolute;left:{86+nowx+4:.1f}px;top:-1px;font-size:12px;font-weight:700;z-index:2">now {hm(NOW)}</div>'
            f'<div style="position:absolute;left:{86+nowx+2:.1f}px;right:0;top:0;bottom:20px;background:rgba(14,12,11,.35);z-index:1"></div>')
    tk = ''.join(f'<b style="left:{tx(t):.0f}px">{t%24:02.0f}:00</b>' for t in range(16, 31, 2))
    guide_lane = f'<div class="lane new"><span>{ic("guide","s")}Guiding</span><div class="lt"><svg viewBox="0 0 {LW} 30" preserveAspectRatio="none">{gd}</svg>{pop}</div></div>'
    return (f'<div class="tl" style="position:relative">{nowl}{lane("moon","Sky",sky)}{lane("sequence","Night",run)}'
            f'{guide_lane}{lane("mount","Mount",mo)}{lane("alert","Needs you",nd)}'
            f'<div class="tax"><span></span><div class="lt" style="font-size:12px">{tk}</div></div></div>'), tx

def tl_card(sel=None, pop='', lw=1092, title='Tonight · 1 Jan', right=''):
    tl, tx = tl_full(sel, pop, lw)
    seg = '<div class="seg" style="margin-right:6px"><button class="on">All</button><button>Needs you</button><button>Run</button><button>Mount</button><button>Guiding</button><button>Camera</button></div>'
    return f'<section class="card" style="flex:none"><header><h3>{title}</h3>{right or seg}<span class="menu">⋯</span></header><div class="bd" style="gap:0">{tl}</div></section>', tx

def tl_compact(sel, lw, live=False, title='Tonight · 1 Jan · guiding', theirs=None):
    """The timeline folded to the guiding lane while a stretch is analysed: the stretch is the bracket, its edges drag."""
    LW = lw - 96
    if theirs:
        T0, T1 = theirs
    else:
        T0, T1 = 18.5, 24.5
    tx = lambda t: (t - T0) / (T1 - T0) * LW
    if theirs:
        bands = f'<rect x="{tx(T0+.1):.1f}" y="7" width="{tx(T1-.1)-tx(T0+.1):.1f}" height="14" rx="3" fill="var(--ok)" opacity=".75"/>'
        tk = ''.join(f'<b style="left:{tx(t):.0f}px">{t%24:02.0f}:00</b>' for t in range(math.ceil(T0), int(T1) + 1))
    else:
        bands = (f'<rect x="{tx(H0):.1f}" y="7" width="{tx(HA_END)-tx(H0):.1f}" height="14" rx="3" fill="var(--ok)" opacity=".75"/>'
                 f'<rect x="{tx(HB0):.1f}" y="7" width="{tx(NOW)-tx(HB0):.1f}" height="14" rx="3" fill="var(--ok)" opacity=".75"/>'
                 f'<rect x="{tx(LOST[0]):.1f}" y="7" width="3" height="14" fill="var(--warn)"/>'
                 f'<rect x="{tx(OSC[0]):.1f}" y="7" width="{tx(OSC[1])-tx(OSC[0]):.1f}" height="14" fill="var(--warn)" opacity=".9"/>'
                 + ''.join(f'<path d="M{tx(d):.1f} 2l3 3.5-3 3.5-3-3.5z" fill="var(--muted)"/>' for d in DITHERS_A + DITHERS_B)
                 + f'<path d="M{tx(22.68):.1f} 7l7 7-7 7-7-7z" fill="none" stroke="var(--fg)"/>')
        tk = ''.join(f'<b style="left:{tx(t):.0f}px">{t%24:02.0f}:00</b>' for t in range(19, 25))
    a, b = sel
    br = (f'<rect x="{tx(a):.1f}" y="1" width="{tx(b)-tx(a):.1f}" height="26" rx="4" fill="var(--accent)" opacity=".12"/>'
          f'<rect x="{tx(a):.1f}" y="1" width="{tx(b)-tx(a):.1f}" height="26" rx="4" fill="none" stroke="var(--accent)" stroke-width="2"/>'
          f'<rect x="{tx(a)-3:.1f}" y="6" width="6" height="16" rx="2" fill="var(--accent)"/><rect x="{tx(b)-3:.1f}" y="6" width="6" height="16" rx="2" fill="var(--accent)"/>')
    nowl = '' if theirs else f'<line x1="{tx(NOW):.1f}" x2="{tx(NOW):.1f}" y1="0" y2="28" stroke="var(--fg)" stroke-width="2"/>'
    lane_lbl = f'{ic("guide","s")}{"Their log" if theirs else "Guiding"}'
    right = (f'<span class="theirs">{ic("logs","s")}{theirs_label()}</span>' if theirs else
             '<button class="ghost" style="min-height:32px">Back to the story</button>')
    body = (f'<div class="glane" style="height:30px"><span>{lane_lbl}</span><div style="position:relative;height:28px"><svg class="gsvg" width="{LW}" height="28" viewBox="0 0 {LW} 28">{bands}{br}{nowl}</svg></div></div>'
            f'<div class="tax" style="grid-template-columns:96px 1fr"><span></span><div class="lt" style="font-size:12px">{tk}</div></div>')
    return f'<section class="card span new" style="flex:none"><header><h3>{title}</h3>{right}<span class="menu">⋯</span></header><div class="bd" style="gap:2px;padding-bottom:6px">{body}</div></section>'

def theirs_label():
    return 'Their log · PHD2 2.6.13 · another program'

TABS = ['Over time', 'Scatter', 'Periodic error', 'Dithers']
def an_header(tab, a, b, excl=True, live=False, units='″', title=None):
    seg = '<div class="seg">' + ''.join(f'<button class="{"on" if t == tab else ""}">{t}</button>' for t in TABS) + '</div>'
    u = f'<div class="seg"><button class="{"on" if units == "″" else ""}">″</button><button class="{"on" if units == "px" else ""}">px</button></div>'
    ttl = title or (f'Guiding {hm(a)} – {"now" if live else hm(b)}')
    lv = badge('Live', 'run') if live else ''
    return f'<header style="gap:10px"><h3>{ttl}</h3>{lv}{seg}{u}<span class="menu">⋯</span></header>'

def main_card(tab, a, b, body, excl=True, live=False, title=None, foot=''):
    return (f'<section class="card grow new" style="position:relative">{an_header(tab, a, b, excl, live, title=title)}'
            f'<div class="bd" style="gap:6px">{body}</div>{foot}</section>')

def stretch_card(rows, a, b, excl=True, live=False, theirs=False, lost=None, dith=None, zoom=None):
    ra, dec, tot = stats(rows, excl)
    nlost = sum(1 for r in rows if r['lost']) if lost is None else lost
    nset = sum(2 for r in rows if r['settle'])
    nd = sum(1 for d in DITHERS_A + DITHERS_B if a <= d <= b)
    dith = dith or (f'{nd} dithers, {nd - (1 if a <= SLOW <= b else 0)} settled' if nd else 'none here')
    settle_t = f'{nset // 60} min {nset % 60:02d}' if nset >= 60 else f'{nset} s'
    excl_why = ((f'{settle_t} of settling left out.' if nset else 'No settling here.') if excl else
                'Settling counted: each dither adds its large error.')
    hfd = '<dt>Star</dt><dd>SNR 38 · HFD 2.6 px</dd>' if not theirs else '<dt>Star</dt><dd>SNR 24 · no HFD in a PHD2 log</dd>'
    zl = f'<div class="why">The zoom, {hm(zoom[0])} – {hm(zoom[1])}; the stretch: 0.53″</div>' if zoom else ''
    return (f'<section class="card new"><header><h3>{"Shown" if zoom else "This stretch"}</h3>{badge("Live", "run") if live else ""}<span class="menu">⋯</span></header><div class="bd" style="gap:6px">'
            f'<div class="big"><b>{tot:.2f}″</b><span>RMS · RA {ra:.2f} · Dec {dec:.2f}</span></div>{zl}'
            f'<dl class="kv" style="grid-template-columns:82px 1fr;font-size:12.5px"><dt>Peak</dt><dd>RA 1.9″ · Dec 2.2″</dd>'
            f'<dt>Frames</dt><dd>{len(rows):,} of 2 s · {nlost} lost</dd><dt>Dithers</dt><dd>{dith}</dd>{hfd}</dl>'
            + sw('Leave out settling', excl) + f'<div class="why">{excl_why}</div></div></section>')

FINDINGS = [
    ('w', 'polar', 'Dec kept pulling north for 21 minutes: polar alignment',
     '21:10 – 21:31 · every Dec pulse north, drift 2.4″ a minute, about 4′ off the pole', '21:10'),
    ('w', 'lost', 'The star faded at 20:38 and was lost for 40 s (cloud?)',
     'SNR 38 → 4, HFD 2.6 → 4.2 px; 20 frames lost, nothing was moved', '20:41'),
    ('w', 'settle', 'The dither at 21:05 took 70 s to settle (the rule allows 60)',
     'the other 11 settled in 9 to 16 s', '21:05'),
    ('i', 'pe', 'RA swings every 7.2 minutes, ±2.9″ before correction: periodic error',
     'guiding removes most of it: 0.22″ left', 'Periodic error'),
    ('o', 'seeing', 'Otherwise the seeing sets the limit',
     '70 % of the error changes from one frame to the next', ''),
]
FINDINGS_B = [
    ('w', 'osc', 'RA swings back and forth every 2 frames: RA corrects too hard',
     '23:02 – 23:21 · each pulse overshoots; RA aggressiveness 70 %, try 50 %', '23:02'),
    ('i', 'flip', 'After the flip the turned-over calibration works',
     'Dec and RA answer their pulses as before (0.9 and 1.0 of the prediction)', '22:47'),
]

def findings_card(items, sel=None, more=0, title='What happened here'):
    g = {'w': ('w', '▲'), 'i': ('i', '●'), 'o': ('o', '✓')}
    rows = ''
    for tone, key, t, ev, link in items:
        cls, glyph = g[tone]
        lk = f' <a class="lk">Show {link}</a>' if link else ''
        rows += f'<div class="fi{" sel" if key == sel else ""}"><span class="g {cls}">{glyph}</span><b style="font-weight:600">{t}</b><small>{ev}{lk}</small></div>'
    m = f'<span class="why">{more} more</span>' if more else ''
    return f'<section class="card grow new"><header><h3>{title}</h3>{m}<span class="menu">⋯</span></header><div class="bd fnd" style="gap:5px">{rows}</div></section>'

def logs_dev(ws, kind='laptop', st=None, top=None):
    return device('logs', '', ws, RB, st or stat(), kind=kind, top=top or topbar())

def dims(kind):
    W = 1280 if kind == 'laptop' else 1180
    Hh = 800 if kind == 'laptop' else 820
    main_w = W - 72 - 16 - 340 - 8 - 24 - 2
    return W, Hh, main_w

def over_time(a, b, kind='laptop', excl=True, sel=None, hl=None, live=False, rows=None, fnd=None, tall=None):
    W, Hh, mw = dims(kind)
    rows = rows if rows is not None else [r for r in ALL if a <= r['h'] <= b]
    eh = tall or (236 if kind == 'laptop' else 250)
    gaps = [(HA_END, HB0)] if a < HA_END and b > HB0 else []
    body = (legend() + error_plot(rows, a, b, mw, eh, hl=hl, live=live, excl=excl, gaps=gaps)
            + f'<div class="why" style="margin-top:2px">Corrections</div>' + pulse_plot(rows, a, b, mw, 74)
            + f'<div class="why" style="margin-top:2px">The star · SNR solid · HFD dotted</div>' + star_plot(rows, a, b, mw, 44))
    mc = main_card('Over time', a, b, body, excl, live)
    items = fnd or FINDINGS[:3]
    zoom = (a, b) if (b - a) < 1.5 and not live else None
    right = f'<div class="col">{stretch_card(rows, a, b, excl, live, zoom=zoom)}{findings_card(items, sel, more=2)}</div>'
    ws = f'<div class="ws gl">{tl_compact((a, b), W - 72 - 16 - 2 - 24, live)}<div class="col">{mc}</div>{right}</div>'
    return logs_dev(ws, kind)

# ================================================================ 1. the entry
def story_rows(sel=None):
    S_ = [('ch', 'The night'),
          ('18:58', 'guide', 'Guiding calibrated, west of the pier; 0.62″ RMS', ''),
          ('20:41', 'cloud', 'Guide star lost for 40 s (cloud?); found again, nothing moved', 'lost'),
          ('21:05', 'dither', 'A dither took 70 s to settle (60 s allowed)', 'w'),
          ('21:31', 'alert', 'Dec pulled north for 21 minutes: polar alignment', 'w'),
          ('22:41', 'flip', 'Meridian flip; calibration turned over; guiding again at 22:47', ''),
          ('23:02', 'guide', 'RA swinging every 2 frames for 19 minutes', 'w')]
    out = ''
    for s in S_:
        if s[0] == 'ch': out += f'<div class="st ch"><span></span>{s[1]}</div>'; continue
        t, icn, txt, k = s
        mark = badge('Look', 'need') if k in ('w', 'lost') else ''
        out += f'<div class="st {"sel" if k == sel else ""}"><time>{t}</time><span class="{"w" if k else ""}">{ic(icn,"s")}</span><span>{txt}</span>{mark}</div>'
    return out

def entry_lane():
    """Frame 1: tap a guiding stretch on the Logs timeline: a pop-over with its numbers and Open the analysis."""
    W = 1280; lw = W - 72 - 16 - 2 - 24
    tl, tx = tl_full(sel=(H0, HA_END), lw=lw)
    x = 86 + tx(20.6)
    pop = (f'<div class="pop3 new" style="left:{x:.0f}px;top:160px;width:300px">'
           f'<b>Guiding 19:02 – 22:38 · west</b><div class="big"><b>0.62″</b><span>RMS · RA 0.41 · Dec 0.47</span></div>'
           f'<div class="why">3 h 36 · 12 dithers · star lost once · 3 findings</div>'
           f'<div class="btnrow"><button>Open the analysis</button><button class="ghost">Close</button></div></div>')
    seg = '<div class="seg" style="margin-right:6px"><button class="on">All</button><button>Needs you</button><button>Run</button><button>Mount</button><button>Guiding</button><button>Camera</button></div>'
    tlc = f'<section class="card" style="flex:none;position:relative"><header><h3>Tonight · 1 Jan</h3>{seg}<span class="menu">⋯</span></header><div class="bd" style="gap:0;position:relative">{tl}{pop}</div></section>'
    story = f'<section class="card grow"><header><h3>The story</h3><span class="why" style="margin-right:8px">7 of 280 events · the rest under ⋯</span></header><div class="bd story" style="padding-top:0;gap:0">{story_rows()}</div></section>'
    detail = (f'<section class="card grow"><header><h3>Nothing opened</h3><span class="menu">⋯</span></header><div class="bd"><p class="why" style="margin:0">Tap an event or a stretch on the timeline.</p></div></section>')
    ws = f'<div class="ws one" style="grid-template-rows:1fr"><div class="col" style="flex-direction:column">{tlc}<div style="display:grid;grid-template-columns:1fr 372px;gap:8px;min-height:0;flex:1">{story}{detail}</div></div></div>'
    return logs_dev(ws)

def entry_event():
    """Frame 2: an event opened (Guide star lost): its card shows ten minutes of guiding around it and Open in the analysis."""
    W = 1280; lw = W - 72 - 16 - 2 - 24
    tlc, tx = tl_card(lw=lw)
    story = f'<section class="card grow"><header><h3>The story</h3><span class="why" style="margin-right:8px">7 of 280 events · the rest under ⋯</span></header><div class="bd story" style="padding-top:0;gap:0">{story_rows("lost")}</div></section>'
    a, b = LOST[0] - 5 / 60, LOST[0] + 5 / 60
    rows = [r for r in ALL if a <= r['h'] <= b]
    mini = error_plot(rows, a, b, 346, 116, lim=3, hl=(LOST[0], LOST[1]))
    detail = (f'<section class="card grow"><header><h3>20:41 · Guide star lost</h3>{badge("Look", "need")}<span class="menu">⋯</span></header><div class="bd" style="gap:6px">'
              f'<div class="new">{mini}</div>'
              f'<p style="margin:0;font-size:13px">The star faded over three minutes (SNR 38 → 4) and was lost for 40 s: most likely a cloud. Frame 33 was left out.</p>'
              f'<p style="margin:0;font-size:13px;color:var(--muted)">What the computer did: sent no correction while the star was lost, found it again at 20:42, went on guiding.</p>'
              f'<div class="btnrow"><button class="new">Open in the guide analysis</button><button class="ghost">Show in Review</button></div></div></section>')
    ws = f'<div class="ws one" style="grid-template-rows:1fr"><div class="col" style="flex-direction:column">{tlc}<div style="display:grid;grid-template-columns:1fr 372px;gap:8px;min-height:0;flex:1">{story}{detail}</div></div></div>'
    return logs_dev(ws)

def monitor_card_link():
    pts = [(random.Random(i).gauss(0, .45), random.Random(i + 99).gauss(0, .5)) for i in range(70)]
    gp = ('<div class="plot" style="height:74px"><svg viewBox="0 0 338 74">' + '<path d="M0 37H338" stroke="var(--line-soft)"/>'
          + lib.series(lib.walk(120, 5, .22, .7), 338, 74, -2, 2, 'stroke="var(--info)" stroke-width="1.4"')
          + lib.series(lib.walk(120, 6, .25, .72), 338, 74, -2, 2, 'stroke="var(--warn)" stroke-width="1.4" stroke-dasharray="4 2"')
          + '<text x="4" y="14" fill="var(--faint)" font-size="12">±2″ · last 10 min</text></svg></div>')
    return (f'<section class="card"><header><h3>Guiding</h3>{badge("Guiding", "run")}<span class="menu">⋯</span></header><div class="bd">{gp}'
            f'<div class="meter-row">{lib.bullseye(pts, 64)}<div><div class="big"><b>0.58″</b><span>RMS</span></div><div class="why">RA 0.40 · Dec 0.42 · 2 s · 4 stars</div></div></div>'
            f'<div class="why">Calibrated 22:47, turned over for the east side</div>'
            f'<div class="btnrow fill"><button>Stop guiding</button><button>Dither now</button></div>'
            f'<div class="btnrow new" style="justify-content:space-between"><a class="lk" style="font-size:13px">Analyse this guiding</a><span class="why">opens Logs, 22:47 – now</span></div></div></section>')

def entry_monitor():
    pic = lib.picture(760, 520, 'stars', seed=12, uid='m2', nstars=240)
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    pc = (f'<section class="card grow"><header><h3>Live view</h3><div class="seg"><button class="on">Follows the run</button><button>Focus assist</button></div><span class="menu">⋯</span></header>'
          f'<div class="pic">{pic}<div class="ov" style="left:10px;top:10px">{chip(num(1) + "<b>California Nebula</b>", "acc")}{chip("Ha 48 of 80 · 300 s")}</div>'
          f'<div class="ov" style="left:10px;bottom:10px">{chip(ic("guide","s") + "0.58″")}</div></div></section>')
    tonight = ('<section class="card"><header><h3>Tonight</h3><span class="why" style="margin-right:8px">23:40</span></header><div class="bd">'
               '<dl class="kv"><dt>Next</dt><dd>2 Rosette at 01:10</dd><dt>Then</dt><dd>Park at 04:45</dd></dl></div></section>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{pc}</div><div class="col">{tonight}{monitor_card_link()}</div></div>'
    return device('monitor', '', ws, RB, stat(), kind='laptop', top=topbar())

def p01():
    d3 = over_time(HB0, NOW, live=True, sel='osc', fnd=FINDINGS_B)
    notes = """<h2>1. Three ways in, one place to read</h2>
<p>The analysis is not a new rail item and not a second log window: it opens <b>inside Logs</b> (the approved screen of <a href="../deep-sky/visual/10-logs.html">visual/10-logs</a>, built as <code>deepsky/logs/</code>), where the night is already told. The timeline stays on top, folded to its guiding lane, so the stretch being read is always a bracket on the night.</p>
<ol><li><b>From the timeline's Guiding lane</b>: a tap on a stretch outlines it and opens a pop-over with its numbers and <i>Open the analysis</i>. (A stretch is guiding from a start to a stop: a flip, a calibration or a stop ends one.)</li>
<li><b>From an event</b>: an event of the Guiding kind (star lost, a dither that did not settle, a finding of the rules) shows ten minutes of RA and Dec around it in its card, and <i>Open in the guide analysis</i> opens the stretch zoomed to that moment.</li>
<li><b>From Monitor's Guiding card</b>: the <i>Guide log</i> link (today it opens the newest <code>guide-*.log</code> as raw text in a new tab) becomes <i>Analyse this guiding</i>, which opens Logs on the stretch running now. The raw text stays in the analysis' ⋯ menu (<i>Show the log as text</i>, <i>Download the log</i>).</li></ol>
<p>Frame 4 is where all three land when the stretch is still running: the live stretch, the last finding selected.</p>"""
    write('01-entry.html', '1. The entry: the Guiding lane, an event, the Guiding card', frames(
        ('1. Logs: a tap on a guiding stretch outlines it; a pop-over says its numbers and opens the analysis.', entry_lane()),
        ('2. Logs: the event "Guide star lost" opened: ten minutes of RA and Dec around it, and Open in the guide analysis.', entry_event()),
        ('3. Monitor: the Guiding card\'s Guide log link becomes "Analyse this guiding" (the raw text moves to the analysis\' menu).', entry_monitor()),
        ('4. Where the Guiding card lands: the stretch running now, live, with its findings.', d3)), notes, 4)

# ================================================================ 2. over time
def p02():
    d1 = over_time(H0, HA_END, sel='polar', hl=POLAR)
    a, b = LOST[0] - 9 / 60, LOST[0] + 9 / 60
    d2 = over_time(a, b, excl=False, sel='lost', hl=(FADE[0], FADE[1]), fnd=[FINDINGS[1], FINDINGS[2], FINDINGS[3]])
    d3 = over_time(H0, HA_END, kind='ipadl', sel='polar', hl=POLAR)
    notes = """<h2>2. A stretch over time</h2>
<p>One card, four views (the segmented control: <i>Over time</i>, <i>Scatter</i>, <i>Periodic error</i>, <i>Dithers</i>); the right column is the same on every view: <b>This stretch</b> (the one big number, total RMS in arcseconds, then RA and Dec, peak, frames and lost frames, dithers, the star) and <b>What happened here</b> (page 6).</p>
<ul><li><b>Error over time</b>, RA solid and Dec dashed (the colours and dashes of the Guiding card, so the red theme still tells them apart), on the guider's axes in arcseconds (″ | px switches every number on the page). Above the plot, one row of shapes: ◇ dither, ⊕ calibration, ⇄ flip, ▲ star lost; a shape is a tap target that says its event. Settling after a dither is hatched.</li>
<li><b>Corrections</b>: one bar per pulse, RA (W up, E down) and Dec (N up, S down) in two rows, the length in ms.</li>
<li><b>The star</b>: SNR solid, HFD dotted. A cloud shows as the SNR falling and the HFD rising together.</li>
<li><b>Settling left out by default</b> (the switch in This stretch): the hatched time is not counted in the RMS, the scatter or the periodogram. Frame 2 has it on: settling is shaded plainly and counted, and the numbers say so.</li>
<li><b>Zoom</b>: drag on the plot or the bracket's handles on the folded timeline; a pinch on a touch screen. The whole night draws the largest error of each pixel column (the envelope), never an average that hides a spike.</li>
<li>The page never scrolls (ADR 0022): the three plots share the card's height; on a shorter screen the star row folds first.</li></ul>"""
    write('02-over-time.html', '2. A stretch over time: error, corrections, the star', frames(
        ('1. 19:02 – 22:38, settling left out; the polar alignment finding selected and its 21 minutes outlined.', d1),
        ('2. Zoomed to the cloud at 20:41, settling counted (switch off); the star\'s SNR falls and its HFD rises.', d2),
        ('3. The same as frame 1 at the compare size, 1180 x 820.', d3)), notes, 3)

# ================================================================ 3. scatter
def scatter_view(rows, mw, hgt, theirs=False):
    pts = [(r['ra'], r['dec']) for r in rows if r['ra'] is not None and not r['settle']]
    n = len(pts)
    mx = sum(p[0] for p in pts) / n; my = sum(p[1] for p in pts) / n
    sxx = sum((p[0] - mx) ** 2 for p in pts) / n; syy = sum((p[1] - my) ** 2 for p in pts) / n; sxy = sum((p[0] - mx) * (p[1] - my) for p in pts) / n
    tr = sxx + syy; det = sxx * syy - sxy ** 2
    l1 = tr / 2 + math.sqrt(max(0, tr * tr / 4 - det)); l2 = tr / 2 - math.sqrt(max(0, tr * tr / 4 - det))
    ang = math.degrees(.5 * math.atan2(2 * sxy, sxx - syy))
    a_, b_ = math.sqrt(l1), math.sqrt(l2)
    size = hgt - 10
    hs = size / 2; lim = 2.5
    P = lambda v: v / lim * (hs - 16)
    s = [f'<svg class="gsvg" width="{size}" height="{size}" viewBox="{-hs} {-hs} {size} {size}"><rect x="{-hs}" y="{-hs}" width="{size}" height="{size}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>']
    for rr in (1, 2):
        s.append(f'<circle r="{P(rr):.1f}" fill="none" stroke="var(--line)"/><text x="{P(rr)*.71+3:.1f}" y="{-P(rr)*.71-3:.1f}">{rr}″</text>')
    s.append(f'<path d="M{-hs} 0H{hs}M0 {-hs}V{hs}" stroke="var(--line-soft)"/>')
    rnd = random.Random(3)
    for p in rnd.sample(pts, min(900, n)):
        s.append(f'<circle cx="{P(p[0]):.1f}" cy="{-P(p[1]):.1f}" r="1.5" fill="var(--info)" opacity=".55"/>')
    s.append(f'<ellipse rx="{P(a_):.1f}" ry="{P(b_):.1f}" transform="rotate({-ang:.1f})" fill="none" stroke="var(--accent)" stroke-width="2"/>')
    s.append(f'<text x="{hs-6}" y="{-4}" text-anchor="end">RA →</text><text x="6" y="{-hs+16}">Dec ↑ N</text></svg>')
    elong = a_ / b_
    def hist(vals, w, h, style, label, sig):
        bins = [0] * 25; lo, hi = -2.5, 2.5
        for v in vals:
            k = int((v - lo) / (hi - lo) * 25)
            if 0 <= k < 25: bins[k] += 1
        mxb = max(bins)
        bw = w / 25
        o = [f'<svg class="gsvg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><rect x="0" y="0" width="{w}" height="{h-18}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>']
        for i, c in enumerate(bins):
            bh = (h - 40) * c / mxb
            o.append(f'<rect x="{i*bw+1:.1f}" y="{h-18-bh:.1f}" width="{bw-2:.1f}" height="{bh:.1f}" {style}/>')
        g = []
        for i in range(101):
            v = lo + (hi - lo) * i / 100
            gy = math.exp(-v * v / (2 * sig * sig)) * (len(vals) * (hi - lo) / 25) / (sig * math.sqrt(2 * math.pi))
            g.append((w * i / 100, h - 18 - (h - 40) * gy / mxb))
        o.append(poly(g, 'stroke="var(--fg)" stroke-width="1.2" stroke-dasharray="3 3"'))
        o.append(f'<text x="6" y="16" class="b">{label}</text><text x="{w/2:.0f}" y="{h-3}" text-anchor="middle">0</text><text x="4" y="{h-3}">−2.5″</text><text x="{w-4}" y="{h-3}" text-anchor="end">+2.5″</text></svg>')
        return ''.join(o)
    hw = mw - size - 14
    ra_rms = rms([p[0] for p in pts]); dec_rms = rms([p[1] for p in pts])
    hists = (hist([p[0] for p in pts], hw, (size - 60) // 2, 'fill="var(--info)" opacity=".7"', f'RA · RMS {ra_rms:.2f}″', ra_rms)
             + hist([p[1] for p in pts], hw, (size - 60) // 2, 'fill="none" stroke="var(--warn)" stroke-dasharray="3 2"', f'Dec · RMS {dec_rms:.2f}″', dec_rms))
    txt = (f'<div class="why" style="max-width:{hw}px">Ellipse: the RMS in every direction; its long axis {abs(ang):.0f}° from RA, <b style="color:var(--fg)">elongation {elong:.2f}</b> '
           '(long over short; stars in a frame stay round below about 1.3). Dashed: a bell of the same RMS; a tail fatter than it is gusts or bad frames, not seeing.</div>')
    return (f'<div style="display:flex;gap:14px;align-items:flex-start">{"".join(s)}'
            f'<div style="display:flex;flex-direction:column;gap:6px">{hists}{txt}</div></div>'), elong

def p03():
    def dev(kind='laptop'):
        W, Hh, mw = dims(kind)
        rows = [r for r in A]
        sv, el = scatter_view(rows, mw, 400 if kind == 'laptop' else 420)
        body = ('<div class="legend"><span><i style="border-color:var(--info)"></i>RA</span><span><i class="d" style="border-color:var(--warn)"></i>Dec</span>'
                '<span><i style="border-color:var(--accent)"></i>RMS ellipse</span><span>settling left out, 20 lost frames not drawn</span></div>' + sv)
        mc = main_card('Scatter', H0, HA_END, body)
        fnd = [('o', 'round', f'Round enough: elongation {el:.2f}', 'RA and Dec errors are about the same size', ''), FINDINGS[0], FINDINGS[3]]
        right = f'<div class="col">{stretch_card(rows, H0, HA_END)}{findings_card(fnd, more=2)}</div>'
        ws = f'<div class="ws gl">{tl_compact((H0, HA_END), W - 72 - 16 - 2 - 24)}<div class="col">{mc}</div>{right}</div>'
        return logs_dev(ws, kind)
    notes = """<h2>3. Where the star went: scatter and histograms</h2>
<p>Each dot is one frame's error (RA across, Dec up, north up), with rings at 1″ and 2″. <b>The RMS ellipse and the elongation follow PHD2 Log Viewer</b> (its scatter plot draws an ellipse and gives an elongation statistic, per its public ChangeLog; no code of it was read). Ours says it in words: the long axis' angle from RA, and elongation as the long RMS over the short one, with the rule of thumb under it.</p>
<ul><li><b>Histograms per axis</b> against a bell of the same RMS (dashed). A tail fatter than the bell is gusts or bad frames; a second hump is an oscillation (page 6's rule).</li>
<li>Settling and lost frames are not drawn when settling is left out (the switch of This stretch applies to every view).</li>
<li>A selected dot (a tap) says its time, and the Over time view opens at it.</li></ul>"""
    write('03-scatter.html', '3. Scatter with the RMS ellipse, and a histogram per axis', frames(
        ('1. 19:02 – 22:38: the scatter with the RMS ellipse and its elongation; RA and Dec histograms against a bell of the same RMS.', dev()),
        ('2. The same at 1180 x 820.', dev('ipadl'))), notes, 2)

# ================================================================ 4. periodic error
def pe_view(mw, hgt, worm=None, peaks=((430, 2.9, 'a'), (143, .7, ''), (215, .5, '')), theirs=False):
    W1 = mw; h1 = int(hgt * .42); h2 = hgt - h1 - 30
    # the unguided RA, reconstructed: the guided error plus the effect of every RA pulse (approximate)
    X = lambda i: i / 600 * W1
    top = 8; mid = h1 / 2 + 4
    pts = []; rr = random.Random(9)
    per = peaks[0][0]
    for i in range(601):
        t = i * 6
        v = peaks[0][1] * math.sin(2 * math.pi * t / per) + .7 * math.sin(2 * math.pi * t / per * 3 + 1) + .5 * math.sin(2 * math.pi * t / (per / 2)) + t * .0009 + rr.gauss(0, .3)
        pts.append((X(i), mid - max(-5, min(5, v - t * .0009 * .6)) / 5 * (h1 / 2 - 12)))
    g = [f'<svg class="gsvg" width="{W1}" height="{h1}" viewBox="0 0 {W1} {h1}"><rect x="0" y="0" width="{W1}" height="{h1}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>',
         f'<line x1="0" x2="{W1}" y1="{mid}" y2="{mid}" stroke="var(--line)"/>', poly(pts, 'stroke="var(--info)" stroke-width="1.4"'),
         f'<text x="6" y="16" class="b">RA without the corrections (approximate)</text><text x="6" y="{h1-6}">±5″ · 60 minutes of the stretch, drift left in</text></svg>']
    # periodogram
    lo, hi = math.log10(20), math.log10(1500)
    PX = lambda p: (math.log10(p) - lo) / (hi - lo) * (W1 - 20) + 10
    top2 = 24; bot2 = h2 - 22
    curve = []
    for i in range(300):
        p = 10 ** (lo + (hi - lo) * i / 299)
        a = .12 + .25 * (p / 1500) ** .6
        for pp, amp, _ in peaks:
            a += amp / (1 + ((p - pp) / (pp * .05)) ** 2)
        curve.append((PX(p), bot2 - (bot2 - top2) * min(1, a / 3.3)))
    g2 = [f'<svg class="gsvg" width="{W1}" height="{h2}" viewBox="0 0 {W1} {h2}"><rect x="0" y="{top2-14}" width="{W1}" height="{bot2-top2+14}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>']
    for p in (30, 60, 120, 300, 600, 1200):
        x = PX(p); g2.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{top2-14}" y2="{bot2}" stroke="var(--line-soft)" stroke-dasharray="2 4"/><text x="{x:.1f}" y="{h2-4}" text-anchor="middle">{p if p < 60 else str(p//60)+" min"}{" s" if p < 60 else ""}</text>')
    g2.append(poly(curve, 'stroke="var(--info)" stroke-width="1.6"'))
    for pp, amp, tag in peaks:
        x = PX(pp); y = bot2 - (bot2 - top2) * min(1, (amp + .2) / 3.3)
        lab = f'{pp/60:.1f} min · ±{amp:.1f}″' if pp >= 60 else f'{pp} s · ±{amp:.1f}″'
        g2.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="3.5" fill="var(--info)"/><text x="{x+7:.1f}" y="{y+4:.1f}" class="{"b" if tag else ""}">{lab}</text>')
    if worm:
        x = PX(worm[0])
        g2.append(f'<line x1="{x:.1f}" x2="{x:.1f}" y1="{top2-14}" y2="{bot2}" stroke="var(--accent)" stroke-width="2" stroke-dasharray="5 3"/>'
                  f'<text x="{x-6:.1f}" y="{top2+2}" text-anchor="end" class="a">{worm[1]}</text>')
    g2.append(f'<text x="8" y="{top2+2}" class="b">How much RA swings at each period</text></svg>')
    return ''.join(g) + '<div class="legend"><span>the amplitude of each period in the line above (Lomb-Scargle periodogram, settling and lost frames left out)</span></div>' + ''.join(g2)

def p04():
    def dev(kind='laptop', worm=None, note=None):
        W, Hh, mw = dims(kind)
        body = pe_view(mw, 440 if kind == 'laptop' else 456, worm=worm)
        wl = note or ('<div class="why new">The worm period of the AM5 is not known to the computer, so none is marked. '
                      '<a class="lk">Mark a period…</a></div>')
        mc = main_card('Periodic error', H0, HA_END, body + wl)
        pe = [('i', 'pe', 'RA swings every 7.2 minutes, ±2.9″ before correction: periodic error',
               'guiding removes most of it: 0.22″ of it left in the guided RA', ''),
              ('i', 'pe3', 'Smaller swings at 3.6 and 2.4 minutes', 'the same gear, its harmonics', ''),
              ('o', 'drift', 'RA drift 0.05″ a minute', 'small: the tracking rate is right', '')]
        right = f'<div class="col">{stretch_card(A, H0, HA_END)}{findings_card(pe, title="What happened here · RA")}</div>'
        ws = f'<div class="ws gl">{tl_compact((H0, HA_END), W - 72 - 16 - 2 - 24)}<div class="col">{mc}</div>{right}</div>'
        return logs_dev(ws, kind)
    d2 = dev(worm=(430, 'period you marked: 7.2 min'), note='<div class="why new">A period you marked for this mount: 7.2 min. <a class="lk">Change</a></div>')
    notes = """<h2>4. Periodic error: RA without the corrections</h2>
<p>The guided error hides the mount's periodic error, because the guider removes it. So the view first <b>undoes the RA corrections</b>: the guided error plus the effect of every RA pulse (its length times the calibration's RA rate), which gives the RA the mount would have had unguided. <b>This follows PHD2 Log Viewer</b>, which added an option to "undo" RA corrections and show unguided RA tracking, and a frequency analysis view with a periodogram (its public ChangeLog, 0.6.0 to 0.6.2; no code read). The line is labelled <i>approximate</i>: backlash and the calibration's error are not in it (the design's replay contract, B.6 point 3).</p>
<ul><li><b>Top</b>: the reconstructed RA over the last hour of the stretch, drift left in.</li>
<li><b>Bottom</b>: how much RA swings at each period (a Lomb-Scargle periodogram, because lost frames and left-out settling leave gaps), on a log scale from 20 s to 25 min, with the peaks named in minutes and arcseconds.</li>
<li><b>The worm period</b> is drawn as an ember dashed line <b>only when it is known</b>. The computer has no table of mounts' worm periods today (the AM5's is not in it); frame 1 says so and offers <i>Mark a period…</i>, frame 2 shows a period marked by hand. An imported PHD2 log of a mount whose period is known (page 7) shows it from the table. Which of these ships is a question for the owner.</li>
<li>Needs a stretch of at least two worm periods; a shorter one says "too short to see periods over N minutes".</li></ul>"""
    write('04-frequencies.html', '4. Periodic error: the unguided RA and its periods', frames(
        ('1. The unguided RA (reconstructed, approximate) and its periodogram; the AM5\'s worm period is not known, so none is drawn.', dev()),
        ('2. The same with a period marked by hand (7.2 min) drawn over the peak.', d2)), notes, 2)

# ================================================================ 5. dither and settle
def p05():
    W, Hh, mw = dims('laptop')
    # settle curves: distance from the lock after each dither, the 1.5 px band, 10 s hold, 60 s timeout
    cw, chh = mw, 210
    Xs = lambda s: 40 + s / 80 * (cw - 56)
    Yd = lambda px: 14 + (chh - 40) * (1 - min(8, px) / 8)
    g = [f'<svg class="gsvg" width="{cw}" height="{chh}" viewBox="0 0 {cw} {chh}"><rect x="40" y="14" width="{cw-56}" height="{chh-40}" fill="var(--plot-bg,#080606)" stroke="var(--line-soft)"/>',
         f'<rect x="40" y="{Yd(1.5):.1f}" width="{cw-56}" height="{Yd(0)-Yd(1.5):.1f}" fill="var(--ok)" opacity=".12"/>',
         f'<line x1="40" x2="{cw-16}" y1="{Yd(1.5):.1f}" y2="{Yd(1.5):.1f}" stroke="var(--ok)" stroke-dasharray="4 3"/><text x="{cw-20}" y="{Yd(1.5)-5:.1f}" text-anchor="end">settled: within 1.5 px for 10 s</text>',
         f'<line x1="{Xs(60):.1f}" x2="{Xs(60):.1f}" y1="14" y2="{chh-26}" stroke="var(--warn)" stroke-dasharray="4 3"/><text x="{Xs(60)+5:.1f}" y="30" class="w">60 s: gives up</text>']
    for s in (0, 10, 20, 30, 40, 50, 60, 70, 80):
        g.append(f'<text x="{Xs(s):.1f}" y="{chh-8}" text-anchor="middle">{s} s</text>')
    for px in (0, 4, 8):
        g.append(f'<text x="34" y="{Yd(px)+4:.1f}" text-anchor="end">{px}</text>')
    rr = random.Random(5)
    for k, d in enumerate(DITHERS_A):
        tau = 22 if d == SLOW else rr.uniform(2.6, 4.8)
        pts = [(Xs(s), Yd(5.2 * math.exp(-s / tau) + abs(rr.gauss(0, .25)) + (1.2 * math.exp(-((s - 35) / 10) ** 2) if d == SLOW else 0))) for s in range(0, 81)]
        sty = 'stroke="var(--warn)" stroke-width="2.2"' if d == SLOW else 'stroke="var(--info)" stroke-width="1.1" opacity=".55"'
        g.append(poly(pts, sty))
    g.append(f'<text x="46" y="30" class="b">Distance from the new lock after each dither (px)</text></svg>')
    rows = ''
    st = [(hm(d), f'{9 + (k * 7) % 8} s' if d != SLOW else '70 s', d != SLOW) for k, d in enumerate(DITHERS_A)]
    for k, (t, s, ok) in enumerate(st[:8]):
        sel = ' class="sel"' if not ok else ''
        res = '<span class="ok-t">✓ settled</span>' if ok else '<span class="w-t">▲ gave up at 60 s; settled at 70 s</span>'
        rows += f'<tr{sel}><td>{t}</td><td class="n">10″ · 8.3 px</td><td class="n">{s}</td><td>{res}</td><td><a class="lk">Show</a></td></tr>'
    tab = (f'<table class="dtab"><tr><th>Dither</th><th>Move</th><th>Settled in</th><th>The settle rule</th><th></th></tr>{rows}</table>'
           '<div class="why">4 more under the table · the frame after a dither that gave up waited: the run started it at 21:06:10 anyway (Night &gt; All night &gt; Advanced: settle 60 s, then go on).</div>')
    body = g and (''.join(g) + tab)
    mc = main_card('Dithers', H0, HA_END, body)
    summ = ('<section class="card new"><header><h3>Dithers</h3><span class="menu">⋯</span></header><div class="bd" style="gap:6px">'
            '<div class="big"><b>11 of 12</b><span>settled within 60 s</span></div>'
            '<dl class="kv" style="grid-template-columns:96px 1fr;font-size:12.5px"><dt>Settle time</dt><dd>median 12 s · longest 70 s</dd>'
            '<dt>The rule</dt><dd>1.5 px for 10 s, at most 60 s</dd><dt>Time spent</dt><dd>3 min 40 of 3 h 36 (1.7 %)</dd><dt>Move</dt><dd>10″ by the plan\'s walk</dd></dl>'
            '<div class="why">The rule is the plan\'s (Night &gt; All night &gt; Advanced).</div></div></section>')
    fnd = [FINDINGS[2], ('o', 'settle2', 'The other 11 settled in 9 to 16 s', 'fast enough: about 14 s lost per frame of 300 s', '')]
    right = f'<div class="col">{summ}{findings_card(fnd, sel="settle", title="What happened here · dithers")}</div>'
    ws = f'<div class="ws gl">{tl_compact((H0, HA_END), W - 72 - 16 - 2 - 24)}<div class="col">{mc}</div>{right}</div>'
    d1 = logs_dev(ws)
    notes = """<h2>5. Dither and settle</h2>
<p>Each dither of the stretch as one curve: the star's distance from the new lock position against the seconds since the dither, with the settle rule drawn (the green band: within 1.5 px; the wait: 10 s inside it; the amber line: the 60 s timeout). A dither that met the rule is one thin line among the others; one that did not is drawn thick in amber, and its row in the table says what the rule did and what the run did next.</p>
<ul><li>The table: time, move (arcseconds and guide camera pixels), seconds to settle, whether the rule was met (a shape and a word, never a colour alone), <i>Show</i> (Over time, zoomed to it).</li>
<li>The summary card replaces This stretch on this view: how many settled, the median and longest settle, the rule, the share of the stretch spent settling.</li>
<li>The settle rule comes from the plan (Night &gt; All night); the guide log must say it (today's log writes only <i>settle start</i> and <i>settle end, settled or not</i>: see the README's data table).</li></ul>"""
    write('05-dithers.html', '5. Dither and settle: every settle against the rule', frames(
        ('1. 12 dithers of 19:02 – 22:38: each settle as a curve against the rule; the one at 21:05 gave up at 60 s.', d1)), notes, 1)

# ================================================================ 6. what happened here
RULES = [
    ('g', 'Polar alignment', 'Dec kept pulling north for 21 minutes: polar alignment',
     'Dec pulses ≥ 85 % one way for ≥ 15 min and the Dec drift with the corrections undone ≥ 0.5″ a minute; the pole error estimated from the drift and the declination (as the Guiding Assistant does).', 'Polar alignment (Equipment); or guide Dec the way it pulls.'),
    ('g', 'RA corrects too hard', 'RA swings back and forth every 2 frames: RA corrects too hard',
     'The RA error changes sign on ≥ 70 % of consecutive frames for ≥ 2 min, and the RMS is ≥ 1.3 times the frame-to-frame noise of the minutes before.', 'Lower RA aggressiveness by 20 points (Equipment &gt; Guide camera).'),
    ('g', 'Dec corrects too hard', 'Dec swings north and south every 2 frames: Dec corrects too hard',
     'The same for Dec, with the pulses changing side each time.', 'Lower Dec aggressiveness, or guide Dec one way.'),
    ('g', 'Star faded or lost', 'The star faded at 20:38 and was lost for 40 s (cloud?)',
     'SNR below half its median of the 10 minutes before for ≥ 3 frames, or frames marked lost; cloud when the HFD rises with it, a star swap when the position jumps without it.', 'Nothing if it came back; if it keeps happening, a brighter star or a longer guide exposure.'),
    ('g', 'A dither did not settle', 'The dither at 21:05 took 70 s to settle (the rule allows 60)',
     'A settle end marked not settled, or longer than the rule\'s timeout.', 'A smaller dither, or a longer timeout in the plan.'),
    ('g', 'Dec backlash', 'Dec lags about 3 s after each turn: backlash',
     'After a Dec pulse that changes direction, ≥ 3 frames with under 20 % of the predicted move, on ≥ 4 turns.', 'Guide Dec one way, or backlash compensation (the Guiding Assistant measures it).'),
    ('g', 'Pulses at their limit', 'RA pulses hit their 2.5 s limit 6 times in a row at 21:40',
     '≥ 5 consecutive pulses at the axis\' longest pulse.', 'Check the balance and the cables; a guide speed of 0.5x or more.'),
    ('g', 'Gusts', 'Sudden jumps of 2 to 3″ at 22:05 (wind?)',
     'Single-frame jumps over 4 times the RMS, ≥ 3 in 5 minutes, with the star\'s SNR steady.', 'Shelter the rig; nothing in the guider fixes wind.'),
    ('g', 'The calibration after a flip', 'After the flip, Dec corrections made it worse: calibrate again',
     'After a flip, the median response to Dec pulses below −0.5 of the prediction for ≥ 4 pulses (the design\'s rule D.5).', 'Calibrate again on this side.'),
    ('g', 'The mount did not answer', 'Corrections were sent but the star did not move (21:40 to 21:44)',
     'Pulses answered with under 20 % of the predicted move for ≥ 2 min on one axis.', 'Check the mount\'s connection and its guide speed.'),
    ('gi', 'Periodic error', 'RA swings every 7.2 minutes, ±2.9″ before correction: periodic error',
     'A periodogram peak of the unguided RA over 3 times the floor, seen in ≥ 2 whole periods.', 'Nothing to do if the guided RMS is low; PEC in the mount if it has it.'),
    ('gi', 'Seeing-limited', 'Otherwise the seeing sets the limit',
     'Frame-to-frame RMS ≥ 0.7 of the total, no peak, no drift: said once, last, when no warning applies.', 'Longer guide exposures (3 to 4 s) may smooth it.'),
    ('gi', 'Stars would be elongated', 'The error is 1.6 times longer in Dec than in RA',
     'Scatter elongation ≥ 1.4.', 'Look at the frames of that stretch in Review.'),
]

def rules_board():
    rows = ''.join(f'<tr><td><span class="{g}">{"▲" if g == "g" else "●"}</span> <b>{n}</b><br><span style="color:var(--muted)">“{line}”</span></td><td>{ev}</td><td>{todo}</td></tr>' for g, n, line, ev, todo in RULES)
    return ('<div class="dev board" style="width:1280px;min-height:800px"><div class="boardw"><h2 style="margin:0;font-size:16px">What happened here: the rules, proposed (numbers are starting points, to be tuned on real logs)</h2>'
            '<p class="why" style="margin:0">▲ Warn: something to act on. ● Info: good to know. Each finding is one sentence with named numbers (one key each), says its evidence and links to its moment. At most three show at once; the rest are under ⋯.</p>'
            f'<table class="rulet"><tr><th>The rule and its sentence</th><th>Evidence in the log</th><th>What to do (the finding\'s second line)</th></tr>{rows}</table></div></div>')

def p06():
    W, Hh, mw = dims('laptop')
    a, b = 21.0, 21.7
    rows = [r for r in ALL if a <= r['h'] <= b]
    body = (legend() + error_plot(rows, a, b, mw, 236, hl=POLAR) + '<div class="why" style="margin-top:2px">Corrections: every Dec pulse north from 21:10</div>'
            + pulse_plot(rows, a, b, mw, 74) + '<div class="why" style="margin-top:2px">The star · SNR solid · HFD dotted</div>' + star_plot(rows, a, b, mw, 44))
    mc = main_card('Over time', a, b, body, title='Guiding 21:00 – 21:42 (zoomed)')
    fcard = (f'<section class="card grow new"><header><h3>What happened here</h3><span class="why">3 more</span><span class="menu">⋯</span></header><div class="bd fnd" style="gap:5px">'
             f'<div class="fi sel"><span class="g w">▲</span><b style="font-weight:600">Dec kept pulling north for 21 minutes: polar alignment</b>'
             f'<small>21:10 – 21:31 · every Dec pulse north (118 of 118), drift 2.4″ a minute with the corrections undone: about 4′ off the pole at Dec +36°.</small>'
             f'<small><b style="color:var(--fg);font-weight:600">What to do:</b> polar alignment before the next night (Equipment); tonight, guiding Dec north only would save the backlash.</small>'
             f'<small><a class="lk">Polar alignment</a> · <a class="lk">Dec guiding</a></small></div>'
             + ''.join(f'<div class="fi"><span class="g {t}">{"▲" if t == "w" else "●"}</span><b style="font-weight:600">{x}</b><small>{e} <a class="lk">Show {l}</a></small></div>' for t, k, x, e, l in FINDINGS[1:2])
             + '</div></section>')
    right = f'<div class="col">{stretch_card(A, H0, HA_END)}{fcard}</div>'
    ws = f'<div class="ws gl">{tl_compact((a, b), W - 72 - 16 - 2 - 24)}<div class="col">{mc}</div>{right}</div>'
    d1 = logs_dev(ws)
    notes = """<h2>6. What happened here: findings in plain words</h2>
<p>A set of rules over the stretch, each giving one sentence with its numbers, its evidence, what to do and the moment it is about (<i>Show 21:10</i> zooms Over time to it and outlines it). It is the design's "why did it diverge" analysis (D.5), widened from the reasons a guider stops to what a person asks after a night. <b>Findings are advice; the computer changes no setting because of one</b> (the owner's rule for PHD2 parity's calibration advice, M2).</p>
<ul><li>Tones: ▲ Warn to act on, ● Info, ✓ OK (the seeing line). A shape and a word with every colour.</li>
<li>Where they show: the right column on every view; the story of Logs gets one line per Warn finding (so the night's story says "Dec pulled north for 21 minutes" at 21:31); never the status bar while a run goes on (no nagging).</li>
<li>The same rules answer an agent (<code>GET /api/guide/log/analysis</code>, the README) and the tests (a fixture log plus the finding it must give).</li>
<li>The board (frame 2) lists the thirteen rules proposed, with the evidence each reads and what it says to do.</li></ul>"""
    write('06-what-happened.html', '6. What happened here: findings from rules, each linked to its moment', frames(
        ('1. The polar alignment finding opened: its 21 minutes outlined, every Dec pulse north, what to do.', d1),
        ('2. The rules proposed, word for word.', rules_board())), notes, 2)

# ================================================================ 7. another log
def p07():
    W, Hh, mw = dims('laptop')
    lw = W - 72 - 16 - 2 - 24
    # frame 1: the menu's Open another log: a sheet with this computer's logs and a file from another program
    rows = [(False, 'Tonight · 1 Jan', 'guide-2027-01-01-185512.log · 2 stretches, 4 h 29 · live'),
            (False, '31 Dec', 'guide-2026-12-31-190130.log · 1 stretch, 6 h 02'),
            (False, '29 Dec', 'guide-2026-12-29-184410.log · 3 stretches, 2 h 17')]
    lst = ''.join(f'<div class="lrow"><b>{a}</b><button class="ghost" style="min-height:30px">Open</button><small>{b}</small></div>' for s, a, b in rows)
    sheet = ('<div class="tsheet new" style="width:440px"><header><h3>Open a guide log</h3><button class="ghost" style="min-height:32px">Close</button></header><div></div>'
             '<div class="bd" style="gap:8px"><div class="field">This computer\'s logs <span class="why" style="display:inline">kept 14 days</span></div>' + lst +
             '<div class="sep"></div><div class="field">A log from another program</div>'
             '<div class="lrow sel"><b>A PHD2 guide log (.txt)</b><button>Choose a file…</button><small>Read here, on this screen; kept until you close it, never saved on the computer. PHD2 2.5 format and later.</small></div>'
             '<div class="why">What a PHD2 log does not have: the star\'s HFD, the plan\'s frames, the night\'s events. Those views say so.</div></div>'
             '<footer><span class="why">Also: drop a file on Logs</span></footer></div>')
    tlc, tx = tl_card(lw=lw)
    story = f'<section class="card grow"><header><h3>The story</h3></header><div class="bd story" style="padding-top:0;gap:0">{story_rows()}</div></section>'
    ws = f'<div class="ws one" style="grid-template-rows:1fr;position:relative"><div class="col" style="flex-direction:column">{tlc}<div style="display:grid;grid-template-columns:1fr 372px;gap:8px;min-height:0;flex:1">{story}<section class="card grow"></section></div></div>{sheet}</div>'
    d1 = logs_dev(ws)
    # frame 2: their log opened, labelled; their times; HFD greyed with its reason
    T0, T1 = 21.2, 24.3
    rr = random.Random(11)
    theirs = []
    for i in range(int((T1 - T0 - .2) * 1800)):
        h = T0 + .1 + i * 2 / 3600
        ra = rr.gauss(0, .55) + .5 * math.sin(2 * math.pi * h * 3600 / 479); dec = rr.gauss(0, .5) + (h - T0) * .12
        theirs.append(dict(h=h, ra=ra, dec=dec, ra_ms=-ra * 90 if abs(ra) > .3 else 0, dec_ms=-dec * 90 if abs(dec) > .35 else 0, snr=24 + rr.gauss(0, 1), hfd=0, settle=False, lost=False))
    global DITHERS_A, DITHERS_B
    keep = (DITHERS_A, DITHERS_B); DITHERS_A, DITHERS_B = [], []
    ep = error_plot(theirs, T0 + .1, T1 - .1, mw, 250, ev=False)
    pp = pulse_plot(theirs, T0 + .1, T1 - .1, mw, 74)
    DITHERS_A, DITHERS_B = keep
    body = (('<div class="legend"><span><i style="border-color:var(--info)"></i>RA</span><span><i class="d" style="border-color:var(--warn)"></i>Dec</span>'
             '<span>times as PHD2 wrote them (the other computer\'s clock, no time zone)</span></div>')
            + ep + '<div class="why" style="margin-top:2px">Corrections</div>' + pp
            + '<div class="why" style="margin-top:2px">The star</div><div class="why" data-why style="border:1px dashed var(--line);border-radius:7px;padding:8px 10px;color:var(--disabled-fg)">'
              'SNR only: a PHD2 log has no HFD column. The star\'s mass and SNR are in the table (⋯ &gt; Show the frames).</div>')
    mc = main_card('Over time', T0, T1, body, title='Their log · Guiding 21:18 – 00:12')
    info = ('<section class="card new"><header><h3>Their log</h3><span class="theirs">another program</span><span class="menu">⋯</span></header><div class="bd" style="gap:6px">'
            '<div class="big"><b>0.98″</b><span>RMS · RA 0.66 · Dec 0.72</span></div>'
            '<dl class="kv" style="grid-template-columns:82px 1fr;font-size:12.5px"><dt>File</dt><dd>PHD2_GuideLog_2026-12-30.txt</dd><dt>Written by</dt><dd>PHD2 2.6.13</dd>'
            '<dt>Mount</dt><dd>EQ6-R Pro (as the log names it)</dd><dt>Scale</dt><dd>1.68″/px · 2 s</dd></dl>'
            '<div class="why">Read on this screen only. Nothing in it changes this computer\'s settings.</div>'
            '<div class="btnrow"><button class="ghost">Close their log</button></div></div></section>')
    fnd = [('w', 'dd', 'Dec drifted south all along, 0.4″ a minute', 'Dec pulses 91 % north; polar alignment about 2′ off', ''),
           ('i', 'pe', 'RA swings every 8.0 minutes, ±1.4″ before correction', 'the EQ6-R Pro\'s worm period: periodic error', 'Periodic error')]
    right = f'<div class="col">{info}{findings_card(fnd, title="What happened here", more=0)}</div>'
    ws2 = f'<div class="ws gl">{tl_compact((T0 + .12, T1 - .12), lw, theirs=(T0, T1), title="30 Dec, their times")}<div class="col">{mc}</div>{right}</div>'
    d2 = logs_dev(ws2)
    # frame 3: their periodic error with the worm period from the table
    body3 = pe_view(mw, 440, worm=(479, 'EQ6-R Pro worm: 8.0 min'), peaks=((479, 1.4, 'a'), (160, .4, ''), (240, .3, '')))
    body3 += '<div class="why new">The worm period comes from the computer\'s table of mounts (the mount\'s name as the log writes it).</div>'
    mc3 = main_card('Periodic error', T0, T1, body3, title='Their log · Guiding 21:18 – 00:12')
    ws3 = f'<div class="ws gl">{tl_compact((T0 + .12, T1 - .12), lw, theirs=(T0, T1), title="30 Dec, their times")}<div class="col">{mc3}</div>{right}</div>'
    d3 = logs_dev(ws3)
    notes = """<h2>7. Open another log</h2>
<p>The analysis' ⋯ menu (and the timeline's) has <i>Open another log…</i>: a sheet with this computer's own guide logs (the last 14 days, the days the logs are kept) and <b>a PHD2 guide log from another program</b>, chosen from the device's files (or dropped on Logs).</p>
<ul><li><b>Their log is always labelled as theirs</b>: a dashed Info pill <i>Their log · PHD2 2.6.13 · another program</i> in the timeline's header, the card title starts with <i>Their log</i>, and the right column says the file, what wrote it, the mount as the log names it, and "Nothing in it changes this computer's settings". The ember is not used for it (the ember is "this is running now").</li>
<li>The folded timeline shows <b>their</b> hours, as PHD2 wrote them (PHD2's log times are the other computer's local time without a zone): no night lanes, no now line, no Back to the story.</li>
<li>What a PHD2 log lacks is greyed with its reason, never hidden: no HFD, no plan frames, no night events (the Dithers view works from its <code>INFO: DITHER</code> and settling lines).</li>
<li>The file is read on the screen and kept until it is closed; the computer never stores it (so nothing private of another person's night lands on the box). Reading it on the server or in the browser is a question for the owner (README).</li>
<li>Frame 3: a mount named in the computer's table gets its worm period drawn on the periodogram.</li></ul>"""
    write('07-other-log.html', '7. Open another log: this computer\'s days, or a PHD2 log labelled as theirs', frames(
        ('1. Open a guide log: this computer\'s logs by day, or a PHD2 log from another program.', d1),
        ('2. A PHD2 log opened: labelled theirs everywhere, their times, the HFD greyed with its reason.', d2),
        ('3. Their periodic error, with the EQ6-R Pro\'s worm period from the table.', d3)), notes, 3)

# ================================================================ 8. phone, empty and loading
def phone(dest, screen, statline, rb=''):
    tabs = [('Glance', 'monitor'), ('Live', 'camera'), ('Run', 'sequence'), ('Alerts', 'alert'), ('More', 'chev')]
    pb = ''.join(f'<a class="{"on" if n == dest else ""}">{ic(i)}<span>{n}</span></a>' for n, i in tabs)
    tb = ('<header class="top2" style="height:48px"><span class="logo"><i></i></span><span class="rig"><b>Askar V80</b><span>23:40 · Moon 12 %</span></span><span class="grow"></span>'
          f'<span class="ico">{ic("help")}</span><span class="ico">{ic("gear")}</span></header>')
    return (f'<div class="dev phone touch" style="display:inline-grid;vertical-align:top;margin-right:18px">{tb}<div class="pscreen">{screen}</div>{rb}'
            f'<footer class="stat"><span>{statline}</span></footer><nav class="pbar" style="grid-template-columns:repeat(5,1fr)">{pb}</nav></div>')

def p08():
    card = S['card']
    rbc = runbar('Running', 'run', 'California · Ha 48/80', 'next: Rosette 01:10', '<button>Pause</button><button class="stopm">Stop motion</button>')
    rows = [r for r in ALL if HB0 <= r['h'] <= NOW]
    ra, dec, tot = stats(rows)
    g1 = error_plot(rows, HB0, NOW, 340, 150, lim=3, live=True)
    p1s = card('Guiding 22:47 – now', f'<div class="big"><b>{tot:.2f}″</b><span>RMS · RA {ra:.2f} · Dec {dec:.2f}</span></div>{g1}'
               '<div class="fi"><span class="g w">▲</span><b style="font-weight:600">RA swings every 2 frames: RA corrects too hard</b><small>23:02 – 23:21 · try 50 % (on an iPad or a laptop)</small></div>'
               '<div class="fi"><span class="g i">●</span><b style="font-weight:600">After the flip the turned-over calibration works</b><small>22:47</small></div>'
               '<div class="why">Read only. The other views (scatter, periodic error, dithers) are on an iPad or a laptop.</div>', b=('Live', 'run'), menu=False)
    p1 = phone('More', '<div class="why">More › Logs › Guiding</div>' + p1s, 'Nothing needs you.', rbc)
    st2 = ('<div class="why">More › Logs</div>' + card('Tonight', '<div class="st"><time>18:58</time><span>' + ic('guide', 's') + '</span><span>Guiding calibrated</span></div>'
           '<div class="st"><time>20:41</time><span class="w">' + ic('cloud', 's') + '</span><span>Guide star lost for 40 s</span></div>'
           '<div class="st"><time>22:47</time><span>' + ic('guide', 's') + '</span><span>Guiding again after the flip</span></div>'
           '<div class="btnrow new"><button style="flex:1">Guiding: 2 stretches, 0.62″ and 0.58″</button></div>', menu=False))
    p0 = phone('More', st2, 'Nothing needs you.', rbc)
    emp = card('Guiding', '<div class="empty" style="min-height:300px"><b>No guiding tonight</b><span>The guide log starts when guiding starts.</span><span class="why">Earlier nights: on an iPad or a laptop.</span></div>', menu=False)
    p2 = phone('More', '<div class="why">More › Logs › Guiding</div>' + emp, 'Nothing needs you.', runbar('Ready', 'ok', 'Ready: 2 targets', '18:55 to 04:40', '<button class="stopm">Stop motion</button>'))
    phones = '<div style="padding:10px 22px">' + p0 + p1 + p2 + '</div>'
    # desktop: no guiding tonight
    W, Hh, mw = dims('laptop'); lw = W - 72 - 16 - 2 - 24
    empty_main = ('<section class="card grow new"><header><h3>Guiding</h3><span class="menu">⋯</span></header><div class="bd" style="flex:1">'
                  '<div class="empty"><b>No guiding tonight</b><span>The computer writes a guide log from the first calibration or the first start of guiding.</span>'
                  '<div class="btnrow" style="justify-content:center"><button>Open another log…</button></div><span class="why">31 Dec: 1 stretch, 6 h 02 · 29 Dec: 3 stretches</span></div></div></section>')
    comp = ('<section class="card span new" style="flex:none"><header><h3>Tonight · 1 Jan · guiding</h3><button class="ghost" style="min-height:32px">Back to the story</button><span class="menu">⋯</span></header>'
            '<div class="bd" style="gap:2px;padding-bottom:6px"><div class="glane" style="height:30px"><span>' + ic('guide', 's') + 'Guiding</span>'
            '<div style="border:1px dashed var(--line);border-radius:5px;height:22px;display:flex;align-items:center;padding-left:10px;font-size:12px;color:var(--faint)">no guiding yet</div></div></div></section>')
    side = ('<div class="col"><section class="card new"><header><h3>This stretch</h3></header><div class="bd"><div class="why">Nothing to measure yet.</div></div></section>'
            '<section class="card grow new"><header><h3>What happened here</h3></header><div class="bd"><div class="why">Findings appear after 10 minutes of guiding.</div></div></section></div>')
    ws = f'<div class="ws gl">{comp}<div class="col">{empty_main}</div>{side}</div>'
    d_empty = device('logs', '', ws, runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 04:40', '1 California Nebula, then 2 Rosette Nebula', '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>'), stat(), kind='laptop', top=topbar('18:31', 18.52))
    # desktop: still being written (live, the first minutes)
    a = HB0; b = HB0 + 7 / 60
    rows = [r for r in ALL if a <= r['h'] <= b]
    body = (legend() + error_plot(rows, a, b, mw, 236, live=True) + '<div class="why" style="margin-top:2px">Corrections</div>' + pulse_plot(rows, a, b, mw, 74)
            + '<div class="why" style="margin-top:2px">The star · SNR solid · HFD dotted</div>' + star_plot(rows, a, b, mw, 44))
    foot = '<div class="why" style="padding:0 12px 10px">Live: the log is being written; the last frame 2 s ago. The plots follow it; a zoom or a selection stops following until <a class="lk">Follow now</a>.</div>'
    mc = main_card('Over time', a, b, body, live=True, foot=foot)
    side2 = ('<div class="col">' + stretch_card(rows, a, b, live=True, dith='none yet') +
             '<section class="card grow new"><header><h3>What happened here</h3><span class="menu">⋯</span></header><div class="bd fnd">'
             '<div class="fi"><span class="g i">●</span><b style="font-weight:600">After the flip the turned-over calibration works</b><small>22:47 · Dec and RA answer their pulses as before</small></div>'
             '<div class="why">The other rules need 10 minutes of guiding: 3 more.</div></div></section></div>')
    d_live = logs_dev(f'<div class="ws gl">{tl_compact((a, b), lw, live=True)}<div class="col">{mc}</div>{side2}</div>', top=topbar('22:54', 22.9))
    # desktop: reading a long log
    loading = ('<section class="card grow new"><header><h3>Guiding 31 Dec · 19:01 – 01:03</h3><span class="menu">⋯</span></header><div class="bd" style="flex:1">'
               '<div class="empty"><b>Reading the log…</b><div class="prog2"><i style="width:46%"></i></div><span>5.2 of 11.4 MB · 10 800 frames</span>'
               '<span class="why">The numbers and the findings come when it is read; the plots draw as it goes.</span><button class="ghost">Cancel</button></div></div></section>')
    comp2 = tl_compact((19.02, 24.9), lw, title='31 Dec · guiding').replace('Back to the story', 'Back to tonight')
    d_load = logs_dev(f'<div class="ws gl">{comp2}<div class="col">{loading}</div><div class="col"><section class="card grow"><header><h3>This stretch</h3></header><div class="bd"><div class="why">Reading…</div></div></section></div></div>')
    notes = """<h2>8. The phone, and the states</h2>
<p><b>Phone (status only, owner 2026-12-17)</b>: More › Logs shows the story's sentences (as built); a button under them opens <b>one reduced view</b> of a stretch: the big RMS, one RA/Dec plot of the stretch, the findings as text. Nothing is set from the phone; the other views say where they are (an iPad or a laptop). Frame 3 is the phone with no guiding.</p>
<p><b>No guiding tonight</b> (frame 4): the folded timeline's lane says so, the card says when a log starts and offers <i>Open another log…</i> and the earlier days. No warning tone: an empty log is not a problem (no nagging at a session start, owner rule).</p>
<p><b>A log still being written</b> (frame 5): the stretch ends at <i>now</i> with a Live badge; the plots follow the log as it grows, a zoom stops following until <i>Follow now</i>; findings that need more time say how much.</p>
<p><b>Reading a long log</b> (frame 6): a bar with the size read; the numbers and findings come at the end; Cancel.</p>"""
    body = (frames(('1-3. Phone: Logs with the guiding button; one stretch, read only; no guiding tonight.', phones),
                   ('4. No guiding tonight: what starts a log, and the way to another log.', d_empty),
                   ('5. A log still being written: the live stretch, 7 minutes old.', d_live),
                   ('6. Reading a long log of another night.', d_load)))
    write('08-phone-and-states.html', '8. Phone (read only, reduced), empty and loading states', body, notes, 6)

def p_index():
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in NAV[1:])
    body = ('<div class="boardw"><h1 style="font-size:20px;margin:0">Guide log analysis in Logs: mockups for the owner\'s review (2027-01-02)</h1>'
            '<p style="color:var(--muted);margin:0">Laptop 1280 x 800 (one frame of each main view also at the compare size 1180 x 820) and the phone 390 x 844 (read only). '
            'Night and red themes. Every night, time and number is invented. A dashed ember outline (button at the foot) marks what is new. README.md has what each screen answers, the data it needs, the decisions and the build order.</p>'
            f'<div class="map-index" style="grid-template-columns:repeat(3,1fr)">{cards}</div></div>')
    open(os.path.join(HERE, 'index.html'), 'w').write(S['_page']('Guide log analysis mockups', body, ''))

p01(); p02(); p03(); p04(); p05(); p06(); p07(); p08(); p_index()
open(os.path.join(HERE, 'shots.txt'), 'w').write('\n'.join(f'{n} {k}' for n, k in shots) + '\n')
print('written', len(shots), 'pages')
