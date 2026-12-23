# Deep sky Guiding Assistant and guide corrections (approved 2026-12-23). Static mockups, not product code.
# Reuses the approved language: the planning helpers (deep-sky/planning/gen.py, up to its pages), which load the
# sequencer helpers and deep-sky/visual/lib.py. Run: python3 gen.py
# Every site, object position, time and number here is invented.
import os, sys, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
DS = os.environ.get('SKYCTL_DS') or os.path.join(HERE, '..')
PL = os.path.join(DS, 'planning', 'gen.py')
src = open(PL).read().split('def p02():')[0]
G = {'__file__': os.path.join(HERE, 'gen.py'), '__name__': 'planlib'}
os.environ['SKYCTL_DS'] = DS
exec(compile(src, PL, 'exec'), G)
S = G['S']; lib = G['lib']
ic, badge, num, fl = lib.ic, lib.badge, lib.num, lib.fl
X, field, inp, sw = S['X'], S['field'], S['inp'], S['sw']
card, frames, stat, runbar = G['card'], G['frames'], S['stat'], S['runbar']
insp_card = S['insp_card']

lib.EXT_CSS += r"""
/* ---- 2026-12-23 mosaic and Guiding Assistant mockups: layouts of existing parts only ---- */
.dev.lap{width:1440px;height:900px;border-radius:0;border:0;box-shadow:none}
.mz{position:absolute;inset:0;width:100%;height:100%;z-index:3;overflow:visible}
body.red .pic svg.mz{filter:none}
body.red button.pri,body.red .seg button.on{background:transparent;color:var(--fg);border:2px solid var(--fg)}
.pnum{font:700 12px system-ui;fill:var(--accent-ink)}
.stepper{display:flex;gap:6px;align-items:center}.stepper button{width:36px;padding:0}.stepper .inp{width:60px;justify-content:center}
.pgrid{display:grid;gap:4px}
.pgrid .pc{position:relative;border:1px solid var(--line);border-radius:6px;background:var(--bg);min-height:48px;padding:4px 6px;font-size:12px;display:flex;flex-direction:column;justify-content:space-between;cursor:pointer}
.pgrid.compact .pc{min-height:36px;flex-direction:row;align-items:center;gap:6px;flex-wrap:wrap;padding:3px 6px}.pgrid.compact .pc i{flex-basis:100%}
.pgrid .pc b{font-size:12.5px}.pgrid .pc span{color:var(--faint);font-size:11.5px;white-space:nowrap}
.pgrid .pc.sel{border-color:var(--accent);background:#211814}
.pgrid .pc.off{border-style:dashed;color:var(--disabled-fg)}.pgrid .pc.off b{color:var(--disabled-fg)}
.pgrid .pc.now{box-shadow:inset 0 0 0 2px var(--accent)}
.pgrid .pc i{display:block;height:4px;border-radius:2px;background:var(--line-soft);overflow:hidden}.pgrid .pc i u{display:block;height:4px;background:var(--ok)}
body.red .pgrid .pc.sel{background:var(--raised)}
.minigrid{display:inline-grid;gap:1.5px;vertical-align:middle}
.minigrid i{display:block;width:7px;height:5px;border:1px solid var(--muted);border-radius:1px}
.minigrid i.d{background:var(--ok);border-color:var(--ok)}.minigrid i.n{background:var(--accent);border-color:var(--accent)}.minigrid i.o{border-style:dashed;border-color:var(--faint)}
body.red .minigrid i.d{background:var(--fg)}body.red .minigrid i.n{background:transparent;border:2px solid var(--fg)}
.night .bars i.pn{border-radius:0;border-right:1px solid #0e0c0b;padding-left:3px;font-size:10px}
.night .bars i.pn.first{border-radius:4px 0 0 4px}.night .bars i.pn.last{border-radius:0 4px 4px 0;border-right:0}
.night .bars i.pn.next{background:repeating-linear-gradient(135deg,transparent 0 3px,rgba(232,137,79,.55) 3px 6px)!important;color:var(--fg)}
.popc{position:absolute;z-index:6;background:#1d1917;border:1px solid var(--line);border-radius:10px;box-shadow:0 10px 28px rgba(0,0,0,.6);padding:10px 12px;display:flex;flex-direction:column;gap:8px;width:250px;font-size:13px}
body.red .popc{background:var(--surface)}
.seg.full{display:flex;flex:none;min-height:var(--ctl)}.seg.full button{flex:1}
.card .bd>*{flex-shrink:0}
/* task sheet (the K7c sheet: 480 px over the right side, beside the live picture) */
.tsheet{position:absolute;top:0;right:0;bottom:0;width:480px;background:var(--surface);border-left:1px solid var(--line-soft);box-shadow:0 10px 28px rgba(0,0,0,.6);display:grid;grid-template-rows:auto auto 1fr auto;z-index:7}
.tsheet>header{display:flex;align-items:center;gap:8px;padding:10px 12px 6px 14px}
.tsheet>header h3{margin:0;font-size:15px;flex:1}
.tsheet>header .why{white-space:nowrap}
.steps{display:grid;grid-auto-flow:column;gap:5px;padding:0 14px 8px}
.steps i{display:block;height:4px;border-radius:2px;background:var(--line-soft)}.steps i.on{background:var(--accent)}.steps i.ok{background:var(--muted)}
.steps2{display:grid;grid-auto-flow:column;gap:5px;padding:0 14px 6px;font-size:11.5px;color:var(--faint)}.steps2 span.on{color:var(--fg);font-weight:700}
.tsheet .bd{padding:4px 14px 10px;display:flex;flex-direction:column;gap:9px;overflow:hidden;min-height:0}
.tsheet>footer{display:flex;gap:8px;align-items:center;padding:10px 14px;border-top:1px solid var(--line-soft)}
.tsheet>footer .sp{flex:1}
.chk{display:grid;grid-template-columns:22px 1fr;gap:2px 8px;align-items:start;border:1px solid var(--line-soft);border-radius:8px;padding:7px 10px;font-size:13px;background:var(--bg)}
.chk .g{color:var(--ok);font-weight:800}.chk .g.w{color:var(--warn)}
.chk small{grid-column:2;color:var(--faint);font-size:12px}
.res{display:grid;grid-template-columns:132px 1fr;gap:10px;align-items:center;border:1px solid var(--line-soft);border-radius:9px;padding:8px 10px;background:var(--bg)}
.res .pv{height:74px;border-radius:7px;background:var(--plot-bg,#080606);border:1px solid var(--line-soft);position:relative;overflow:hidden}
.res .pv svg{position:absolute;inset:0;width:100%;height:100%}
.res h4{margin:0 0 2px;font-size:13.5px;display:flex;gap:8px;align-items:baseline}
.res h4 b{font-size:20px}
.res p{margin:0;font-size:12.5px;color:var(--muted)}
.rec{width:100%;border-collapse:collapse;font-size:13px}
.rec td,.rec th{padding:5px 4px;border-bottom:1px solid var(--line-soft);text-align:left;white-space:nowrap}
.rec th{font-size:11.5px;color:var(--faint);font-weight:600}
.rec td.n{text-align:right;font-variant-numeric:tabular-nums}
.rec td.to{color:var(--accent);font-weight:700}
body.red .rec td.to{color:var(--fg);text-decoration:underline}
.lgd{display:flex;gap:12px;font-size:11.5px;color:var(--faint);align-items:center;flex-wrap:wrap}
.lgd i{display:inline-block;width:14px;height:0;border-top:2px solid var(--info);vertical-align:3px;margin-right:4px}
.lgd i.d{border-top:2px dashed var(--warn)}
.tile .tt .badge{display:inline-flex;width:auto;max-width:none;overflow:visible;white-space:nowrap;font-size:11px;color:inherit}.tile .tt .badge.ok{color:var(--ok)}.tile .tt .badge.warn{color:var(--warn)}
"""

NAV = [('index.html', 'Index'), ('05-guiding-assistant.html', '5. Guiding Assistant: the task sheet'),
       ('06-guide-settings.html', '6. Where guiding corrections are set')]
shots = []

def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def write(name, title, body, notes, n_dev=1):
    below = f'<section class="below"><h1>{title}</h1>{nav(name)}{notes}</section>'
    html = S['_page'](title, body, below).replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is new</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, name), 'w').write(html)
    shots.append((name[:-5], n_dev))

def device(railon, toolbar, main, run, st, kind='ipadl', overlay='', top=None, pip=None):
    tb = f'<div class="wsbar">{toolbar}</div>' if toolbar else ''
    rows = 'auto 1fr' if toolbar else '1fr'
    return (f'<div class="dev {kind} touch">{top or G["TOP"]}<div class="app">{lib.rail(railon, pip)}<div class="wsp" style="grid-template-rows:{rows};position:relative">{tb}{main}{overlay}</div></div>{run}{st}</div>')

# ================================================================ the night of these pages (invented)
# 1 Heart and Soul (IC 1805, IC 1848) as a 3 x 2 mosaic in Ha and OIII; 2 Rosette Nebula. Askar V80 + 0.8x, ASI2600MM, CAA rotator.
COLS, ROWS, OVL, ANG = 3, 2, 0.15, -12      # picture tilt of the grid on screen (the plan's sky angle is 102 degrees)
PW, PH = 1.9, 1.3                            # one frame, degrees
ORDER = [(0, 0), (1, 0), (2, 0), (2, 1), (1, 1), (0, 1)]   # snake, from the west (left on the picture is west here: east is left, so we mirror below)
TIMES = ['18:55', '20:17', '21:39', '23:06', '00:28', '01:50']
PANEL_H = '1 h 20'

def topbar(now='18:31', now_h=18.52):
    return lib.topbar(now, now_h, clock_note='Dark 18:52 – 06:31 · Moon 12 %')
TOPM = topbar()

def scatter(n=160, sx=.55, sy=.42, seed=5, size=200, ring_px=None, lbl=True):
    r = random.Random(seed)
    h = size / 2
    out = [f'<svg viewBox="{-h} {-h} {size} {size}">']
    for rr in (h - 4, (h - 4) * .5):
        out.append(f'<circle r="{rr:.1f}" fill="none" stroke="var(--line)"/>')
    out.append(f'<path d="M{-h} 0H{h}M0 {-h}V{h}" stroke="var(--line-soft)"/>')
    for _ in range(n):
        x, y = r.gauss(0, sx), r.gauss(0, sy)
        out.append(f'<circle cx="{x*(h-4)/2:.1f}" cy="{y*(h-4)/2:.1f}" r="1.7" fill="var(--info)" opacity=".7"/>')
    if ring_px:
        out.append(f'<circle r="{ring_px:.1f}" fill="none" stroke="var(--accent)" stroke-width="1.6" stroke-dasharray="4 3"/>')
        if lbl: out.append(f'<text x="{ring_px*.72:.0f}" y="{-ring_px*.75:.0f}" fill="var(--accent)" font-size="10" font-family="system-ui">min move</text>')
    out.append('</svg>')
    return ''.join(out)

def drift_plot(w=440, h=120, t=130, total=180, dec_slope=.0105, seed=7):
    r = random.Random(seed)
    ra, dec = [], []
    for i in range(t):
        ra.append(math.sin(i / 19) * .55 + r.gauss(0, .18))
        dec.append(i * dec_slope * (60 / t) * 2.1 + r.gauss(0, .15))
    W = w * t / total
    def poly(vals, sty):
        pts = ' '.join(f'{4 + (W - 8) * i / (len(vals) - 1):.1f},{h/2 - v*(h/2-8)/2.2:.1f}' for i, v in enumerate(vals))
        return f'<polyline points="{pts}" fill="none" {sty}/>'
    trend = f'<line x1="4" y1="{h/2:.1f}" x2="{w-4}" y2="{h/2 - (total*dec_slope*(60/t)*2.1*(t/total)/ (t/total))*(h/2-8)/2.2 * (1):.1f}" stroke="var(--warn)" stroke-width="1" stroke-dasharray="2 4" opacity=".6"/>'
    return (f'<div class="plot" style="height:{h}px"><svg viewBox="0 0 {w} {h}" preserveAspectRatio="none">'
            f'<line x1="0" x2="{w}" y1="{h/2}" y2="{h/2}" stroke="var(--line-soft)"/>{trend}'
            + poly(ra, 'stroke="var(--info)" stroke-width="1.5"') + poly(dec, 'stroke="var(--warn)" stroke-width="1.5" stroke-dasharray="4 2"')
            + f'<line x1="{W:.1f}" x2="{W:.1f}" y1="0" y2="{h}" stroke="var(--fg)" stroke-width="1.5"/>'
            f'<text x="6" y="12" fill="var(--faint)" font-size="10" font-family="system-ui">&#177;4&Prime; &#183; star left alone, the mount only tracks</text></svg></div>')

def backlash_plot(w=440, h=150, small=False):
    # Dec position of the star: clearing north, then 8 north steps (up), then 8 south steps: the first ones do nothing (backlash)
    pts = []
    y = 0.0; x = 0
    seq = [('c', 3, .25), ('n', 8, 1.0), ('s', 8, -1.0)]
    for kind, n, d in seq:
        for i in range(n):
            if kind == 's' and i < 3: step = d * (0.05, 0.12, 0.45)[i]   # 3.4 s of nothing at the reversal
            else: step = d
            y += step; x += 1; pts.append((x, y))
    xs = len(pts)
    def P(i, v): return 8 + (w - 16) * i / xs, h - 18 - (h - 34) * (v + .5) / 9.5
    path = 'M' + ' L'.join(f'{P(i, v)[0]:.1f} {P(i, v)[1]:.1f}' for i, v in [(0, 0)] + pts)
    ideal = 'M' + ' L'.join(f'{P(i, v)[0]:.1f} {P(i, v)[1]:.1f}' for i, v in [(11, pts[10][1])] + [(11 + k, pts[10][1] - k) for k in range(1, 9)])
    gx0, gy0 = P(11, pts[10][1]); gx1, gy1 = P(14, pts[13][1]); gy_ideal = P(14, pts[10][1] - 3)[1]
    lab = '' if small else (f'<text x="{P(3,0)[0]:.0f}" y="{h-4}" fill="var(--faint)" font-size="10" font-family="system-ui">clear</text>'
                            f'<text x="{P(6,0)[0]:.0f}" y="{h-4}" fill="var(--faint)" font-size="10" font-family="system-ui">8 steps north</text>'
                            f'<text x="{P(14,0)[0]:.0f}" y="{h-4}" fill="var(--faint)" font-size="10" font-family="system-ui">8 steps south</text>'
                            f'<text x="{gx0-8:.0f}" y="{gy1+4:.0f}" fill="var(--accent)" font-size="11" font-weight="700" font-family="system-ui" text-anchor="end">3.4 s lost here</text>')
    return (f'<svg viewBox="0 0 {w} {h}" preserveAspectRatio="none"><path d="{ideal}" stroke="var(--faint)" stroke-dasharray="3 4" fill="none"/>'
            f'<rect x="{gx0:.1f}" y="{min(gy1,gy_ideal):.1f}" width="{gx1-gx0:.1f}" height="{abs(gy_ideal-gy1):.1f}" fill="var(--accent)" opacity=".18"/>'
            f'<line x1="{gx1:.1f}" x2="{gx1:.1f}" y1="{gy1:.1f}" y2="{gy_ideal:.1f}" stroke="var(--accent)" stroke-width="2"/>'
            f'<path d="{path}" stroke="var(--warn)" stroke-width="2" fill="none"/>{lab}</svg>')

def ga_sheet(step):
    names = ['Before', 'Measure', 'Dec backlash', 'Results']
    dots = ''.join(f'<i class="{"on" if i == step else ("ok" if i < step else "")}"></i>' for i in range(4))
    lab = ''.join(f'<span class="{"on" if i == step else ""}">{n}</span>' for i, n in enumerate(names))
    bdg = {0: ('Before', ''), 1: ('Measuring', 'run'), 2: ('Moving', 'run'), 3: ('Done', 'ok')}[step]
    if step == 0:
        body = ('<div class="chk"><span class="g">&#10003;</span><b>Guiding is running, calibrated on this side</b><small>ASI462MM, 2 s, a star of SNR 38 &#183; calibrated 22:58, west side</small></div>'
                '<div class="chk"><span class="g w">!</span><b>Far from the equator</b><small>Dec +61&deg; (Heart and Soul): seeing and backlash read well here, the polar error less so. For it, Go to a star near Dec 0&deg; first</small></div>'
                '<div class="chk"><span class="g">&#10003;</span><b>No frame is being taken</b><small>The run is paused at the end of frame 42 (or none is running)</small></div>'
                '<div class="chk"><span class="g w">!</span><b>Mount&#39;s own Dec backlash setting</b><small>Unknown on the AM5: if you set one in the hand controller, turn it off first, or the backlash reads wrong</small></div>'
                '<div class="field">How long<div class="seg full"><button>2 min</button><button class="on">3 min</button><button>5 min</button><button>10 min</button></div></div>'
                '<div class="why">10 min also sees the periodic error. ' + '</div>'
                + sw('Then measure the Dec backlash', True)
                + '<div class="why" style="color:var(--warn)">&#9650; Measuring: the star is left alone, the mount only tracks. Nothing moves.<br>&#9650; Backlash: the mount moves in Dec, about 3&prime; north and back, in guide pulses of 2.5 s at most.</div>')
        foot = '<button class="stopm">Stop motion</button><span class="sp"></span><button class="pri">Start measuring</button>'
    elif step == 1:
        body = ('<div class="meter-row"><div class="big"><b>2:10</b><span>of 3:00 &#183; the star left alone</span></div></div>'
                + drift_plot()
                + '<div class="lgd"><span><i></i>RA</span><span><i class="d"></i>Dec</span><span>dotted: the Dec drift so far</span></div>'
                + '<div style="display:grid;grid-template-columns:150px 1fr;gap:10px;align-items:center">'
                f'<div class="plot" style="height:150px;width:150px">{scatter(size=150, ring_px=None)}</div>'
                '<dl class="kv" style="grid-template-columns:120px 1fr"><dt>Seeing (fast)</dt><dd>0.62&Prime; RA &#183; 0.48&Prime; Dec</dd><dt>Dec drift</dt><dd>2.6&Prime; a minute, north</dd><dt>RA peak to peak</dt><dd>7.9&Prime;</dd><dt>Polar error</dt><dd>about 4&prime; (so far)</dd></dl></div>'
                '<div class="why">Each dot is where the guide star was, two seconds apart; the rings are 1&Prime; and 2&Prime;. Frames are not being taken.</div>')
        foot = '<button class="stopm">Stop motion</button><span class="sp"></span><button>Stop measuring</button>'
    elif step == 2:
        body = ('<div class="meter-row"><div class="big"><b>South, step 8 of 8</b><span>then back to the start</span></div></div>'
                f'<div class="plot" style="height:170px">{backlash_plot(h=170)}</div>'
                '<div class="lgd"><span><i class="d"></i>the star in Dec</span><span>dashed: where it would be with no backlash</span></div>'
                '<div class="why">The mount pushed north long enough to take up the slack, then 8 equal steps north, then 8 south. At the turn, the first south pulses moved the star less than the north ones: that lost time is the backlash. The star goes back to where it started at the end.</div>'
                '<div class="why" style="color:var(--warn)">&#9650; The mount is moving in Dec (guide pulses). Stop motion ends it at once; guiding is not started again by itself.</div>')
        foot = '<button class="stopm">Stop motion</button><span class="sp"></span><button>Stop</button>'
    else:
        res = ('<div class="res"><div class="pv">' + scatter(size=74, n=80, ring_px=14, lbl=False) + '</div><div><h4>Seeing <b>0.61&Prime;</b></h4><p>The star dances by itself; smaller corrections chase the air: <b>min move 0.30 px</b>.</p></div></div>'
               '<div class="res"><div class="pv"><svg viewBox="0 0 132 92" preserveAspectRatio="xMidYMid meet"><circle cx="66" cy="46" r="34" fill="none" stroke="var(--line)"/><circle cx="66" cy="46" r="3" fill="var(--fg)"/>'
               '<circle cx="80" cy="30" r="3" fill="var(--warn)"/><path d="M66 46L80 30" stroke="var(--warn)" stroke-width="1.6"/><text x="84" y="26" fill="var(--warn)" font-size="10" font-family="system-ui">4.1&prime;</text>'
               '<text x="58" y="84" fill="var(--faint)" font-size="10" font-family="system-ui">pole</text></svg></div>'
               '<div><h4>Drift <b>2.4&Prime;/min</b> Dec</h4><p>Always north: polar error about <b>4&prime;</b> (rough at Dec +61&deg;), fine for 300 s frames. RA peak to peak 8.2&Prime;.</p></div></div>'
               f'<div class="res"><div class="pv">{backlash_plot(w=132, h=74, small=True)}</div><div><h4>Dec backlash <b>3.4 s</b></h4><p>Over 3 s compensation is not steady: guide <b>north only</b>, the way the drift pushes.</p></div></div>')
        rec = ('<table class="rec"><tr><th></th><th>Now</th><th>Recommended</th><th></th></tr>'
               '<tr><td>Min move, RA</td><td class="n">0.15 px</td><td class="n to">0.30 px</td><td><button class="ghost" style="min-height:30px">Apply</button></td></tr>'
               '<tr><td>Min move, Dec</td><td class="n">0.15 px</td><td class="n to">0.30 px</td><td><button class="ghost" style="min-height:30px">Apply</button></td></tr>'
               '<tr><td>Dec guiding</td><td>Both ways</td><td class="to">North only</td><td><button class="ghost" style="min-height:30px">Apply</button></td></tr>'
               '<tr><td>Backlash compensation</td><td>Off</td><td>Off</td><td class="why">not needed north only</td></tr>'
               '</table>')
        body = res + rec + '<div class="why">Saved with this guide camera and mount, on the Guider in Equipment. The last three results stay in &#8943;.</div>'
        foot = '<button class="stopm">Stop motion</button><span class="sp"></span><button class="ghost">Keep mine</button><button class="pri">Apply all three</button>'
    return (f'<div class="tsheet new"><header><h3>Guiding Assistant</h3><span class="why">Step {step+1} of 4</span>{badge(*bdg)}<button class="ghost" style="min-height:32px">Close</button></header>'
            f'<div><div class="steps">{dots}</div><div class="steps2">{lab}</div></div><div class="bd">{body}</div><footer>{foot}</footer></div>')

def monitor_bg(step=1):
    pic = lib.picture(738, 560, 'stars', seed=33, uid='gab', nstars=260)
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    return (f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col"><section class="card grow"><header><h3>Live view</h3><span class="menu">&#8943;</span></header>'
            f'<div class="pic">{pic}<div class="ov" style="left:10px;top:10px">{chip("Guide camera &#183; ASI462MM &#183; 2 s")}{chip("star SNR 38")}</div>'
            '<div style="position:absolute;left:304px;top:278px;width:34px;height:34px;border:2px solid var(--ok);z-index:2"></div>'
            f'<div class="ov" style="left:10px;bottom:10px">{chip(ic("guide","s") + ("Guiding Assistant: corrections off" if step in (1, 2) else "Guiding 0.58&Prime;"), "warn" if step in (1, 2) else "")}</div></div></section></div><div class="col"></div></div>')

def p05():
    rb_p = runbar('Paused', 'wait', 'Paused for the Guiding Assistant &#183; 1 Heart and Soul P1', 'Resume when it is done: the run goes on with frame 43',
                  '<button>Resume</button><button>More</button><button class="stopm">Stop motion</button>')
    sts = [stat(), stat('Guiding Assistant: measuring 3 min, nothing moves.', 'warn'), stat('Guiding Assistant: the mount moves in Dec (backlash test).', 'warn'), stat('Guiding Assistant done: seeing 0.61&Prime;, drift 2.4&Prime;/min N, backlash 3.4 s.')]
    top = topbar('21:52', 21.87)
    ds = [device('monitor', '', monitor_bg(i), rb_p, sts[i], overlay=ga_sheet(i), top=top) for i in range(4)]
    notes = """<h2>The Guiding Assistant: a task sheet, the PHD2 way, said in pictures</h2>
<p>A task sheet like Polar alignment, Autofocus and Darks and flats (480 px beside the live picture, step dots, one big result, at most two buttons and Stop motion). It is opened from <b>Monitor &gt; Guiding &#8943; &gt; Guiding Assistant</b> and from the <b>Guider</b> in Equipment (page 6). The live picture beside it is the guide camera's, so the person sees the star the numbers are about.</p>
<ol><li><b>Before</b>: what must be true (guiding running and calibrated on this side; near the equator for a true polar error, said as a warning when the target is far from it; no frame being taken: a run is paused at the end of its frame, never mid-frame), how long (2, 3, 5 or 10 min; 10 also sees the periodic error) and whether to measure the Dec backlash. What moves is said before it moves: measuring moves nothing; the backlash test moves in Dec in pulses no longer than 2.5 s (the AM3 family stops a pulse after 3 s).</li>
<li><b>Measure</b>: corrections off, the mount only tracks. RA and Dec over time with the Dec drift drawn as a trend, the star's dots in a bullseye, and four numbers that fill in: the fast star motion (seeing), the Dec drift, the RA peak to peak, the polar error. The guider keeps measuring the star the whole time.</li>
<li><b>Dec backlash</b>: the star's Dec position as a line: clear north, 8 steps north, 8 steps south; the dashed line is where the star would be with no backlash, and <b>the gap at the turn is the backlash</b>, drawn and named in seconds. The star is brought back at the end. Same rules as PHD2: no answer if the south moves are much weaker than the north ones (a binding axis or a bad balance), said in words.</li>
<li><b>Results</b>: three pictures with one number each (seeing against the min move ring, the drift with the pole error, the backlash gap) and a table <i>Now &#8594; Recommended</i> with <i>Apply</i> per line and <b>Apply all three</b> (the one primary). <i>Keep mine</i> closes it. Rules (PHD2's, from its manual): min move from the fast star motion; backlash compensation recommended from 0.1 s up to about 1 s; past that, <b>guide Dec one way</b>, the way the drift pushes; a large drift points at Polar alignment.</li></ol>
<p>The run: if the box is running a plan, Start measuring pauses it at the end of the frame (run bar: Paused, "Resume when it is done"); the sheet never resumes it by itself. During a mosaic or any target it is the same. Phone: not offered (status only); Glance says "Guiding Assistant measuring".</p>"""
    write('05-guiding-assistant.html', 'Guiding Assistant: before, measure, Dec backlash, results', frames(
        ('1. Before: what must be true, how long, and what will move.', ds[0]),
        ('2. Measuring, 2:10 of 3:00: corrections off, the drift and the seeing fill in.', ds[1]),
        ('3. Dec backlash: north, then south; the gap at the turn is the backlash.', ds[2]),
        ('4. Results: three pictures, three recommendations, Apply all three.', ds[3])), notes, 4)

# ================================================================ 6. Where the corrections are set
def guider_inspector(dec='North only', comp=False):
    graph = ('<div class="plot" style="height:70px"><svg viewBox="0 0 330 70" preserveAspectRatio="none"><line x1="0" x2="330" y1="35" y2="35" stroke="var(--line-soft)"/>'
             + lib.series([math.sin(i / 7) * .4 + random.Random(i).gauss(0, .25) for i in range(70)], 330, 70, -2, 2, 'stroke="var(--info)" stroke-width="1.4"')
             + lib.series([.2 + random.Random(i + 99).gauss(0, .22) for i in range(70)], 330, 70, -2, 2, 'stroke="var(--warn)" stroke-width="1.4" stroke-dasharray="4 2"')
             + '</svg></div>')
    decseg = '<div class="seg full">' + ''.join(f'<button class="{"on" if o == dec else ""}">{o}</button>' for o in ['Both ways', 'North only', 'South only', 'Off']) + '</div>'
    body = ('<div class="ihead">' + ic('guide') + '<b>Guider</b><span class="why">ASI462MM on the guide scope &#183; 3.75&Prime;/px</span></div>'
            + graph + '<div class="big"><b>0.58&Prime;</b><span>RMS &#183; RA 0.41 &#183; Dec 0.40</span></div>'
            + '<div class="field new" style="margin-top:4px">Corrections <span class="why" style="display:inline">for this guide camera on the AM5</span></div>'
            + '<div class="field new">Dec guiding' + decseg + '</div>'
            + ('<div class="why new">North only: the drift pushes north, so the guider only ever pulls one way and the Dec gears never turn round. If the drift changes side, the box says so after 5 min.</div>' if dec != 'Both ways' else '<div class="why new">Both ways: the guider pulls north and south; each turn of the Dec gears costs the backlash, so compensation is added.</div>')
            + '<div class="r2 new" style="align-items:end">' + field('Backlash compensation', ('240 ms' if comp else 'Off'), lock=(dec != 'Both ways')) + sw('Adjust as it guides', comp, dis=(dec != 'Both ways')) + '</div>'
            + ('<div class="why">Used when Dec guides both ways: added to the first pulse after a turn. Greyed: north only never turns.</div>' if dec != 'Both ways' else '<div class="why">Added to the first pulse after the Dec turns round; Adjust keeps it between a floor and a ceiling as it sees over- and under-shoots.</div>')
            + '<div class="r3 new">' + field('Min move RA', '0.30 px') + field('Min move Dec', '0.30 px') + field('Aggressiveness', '70 %') + '</div>'
            + '<div class="ihead new" style="margin-top:4px">' + badge('Measured', 'ok') + f'<span class="why">Assistant 21:55: seeing 0.61&Prime;, backlash {"0.24" if comp else "3.4"} s</span></div>'
            + '<div class="btnrow"><button>Guiding Assistant&#8230;</button><button class="ghost">Stop guiding</button></div>'
            + '<details class="adv"><summary>Advanced <span>exposure 2 s &#183; gain 100 &#183; bin 1 &#183; RA hysteresis 10 % &#183; resist switch Dec</span></summary></details>')
    return insp_card(body, 'Guide camera')

def eq_bg():
    rig = lib.rig_svg(lib.rig_refractor(), 700, 420, sel='guide')[0]
    tiles = ''.join(f'<div class="tile"><div class="tt" style="min-width:0"><b>{n}</b><div class="btnrow"><button>Open</button>{badge(*bd)}</div></div></div>' for n, s, bd in
                    [('Darks and flats', 'Darks 300 s at &minus;10 &deg;C', ('Done', 'ok')), ('Polar alignment', '4.1&prime; tonight', ('Look', 'warn')), ('Autofocus', '21:31, HFR 2.1', ('Done', 'ok'))])
    return (f'<div class="col"><section class="card grow"><header><h3>Devices</h3><div class="seg"><button class="on">Picture</button><button>List</button></div><span class="menu">&#8943;</span></header>'
            f'<div class="bd" style="align-items:center;justify-content:center">{rig}</div></section>'
            f'<section class="card"><header><h3>Before the night</h3><span class="why">Each opens beside the live view</span></header><div class="bd"><div class="tasks">{tiles}</div></div></section></div>')

def p06():
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px">{eq_bg()}<div class="col">{guider_inspector()}</div></div>'
    d1 = device('equipment', '', ws, runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 06:20', '1 Heart and Soul, 6 panels, then 2 Rosette Nebula', '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>'), stat(), top=topbar('21:58', 21.97))
    ws2 = f'<div class="ws" style="grid-template-columns:1fr 372px">{eq_bg()}<div class="col">{guider_inspector("Both ways", True)}</div></div>'
    d2 = device('equipment', '', ws2, runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 06:20', '1 Heart and Soul, 6 panels, then 2 Rosette Nebula', '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>'), stat(), top=topbar('21:58', 21.97))
    notes = """<h2>One place for how the guider corrects: the Guider, in Equipment</h2>
<p>Guiding corrections are a property of <b>this guide camera on this mount</b> (the backlash is the mount's Dec gears; the min move depends on the guide camera's scale and the seeing). They are not a property of a plan or a target, so they do not go in Night &gt; All night (which keeps only "Guide with the ASI462MM"). They sit in the <b>Guide camera Inspector</b> in Equipment (built 2026-12-23), under the graph, before its Advanced fold, and are saved with the calibration's key (guide camera, its optics and binning, the mount).</p>
<ul><li><b>Dec guiding</b>: Both ways, North only, South only, Off (the server has the four modes, <code>DecMode</code>; nothing sets them today). Said in sky directions; the flip does not change the words (the turned-over calibration keeps north as north). The box watches the drift: a star that keeps drifting the other way for 5 minutes in one-way mode gives a status-bar line, never a silent change.</li>
<li><b>Backlash compensation</b>: milliseconds added to the first Dec pulse after a turn, and <i>Adjust as it guides</i> (PHD2's adaptive floor and ceiling). Greyed with its reason in one-way modes (the Dec never turns).</li>
<li><b>Min move</b> RA and Dec and <b>Aggressiveness</b> (one value for both, as the Assistant recommends it); the rarer ones (hysteresis, resist switch, max move, exposure, gain) stay in Advanced.</li>
<li>A <b>Measured</b> line says when the Assistant last ran and what it found; <i>Guiding Assistant&#8230;</i> opens the sheet beside the live view.</li>
<li>Control count: 9 before Advanced (2 buttons, Dec guiding, compensation and its switch, three numbers, the Advanced fold).</li></ul>"""
    write('06-guide-settings.html', 'Where the corrections are set: the Guider in Equipment', frames(
        ('1. Equipment, the guide camera chosen: North only after the Assistant; compensation greyed with its reason.', d1),
        ('2. The same with Both ways and 240 ms of compensation that adjusts as it guides.', d2)), notes, 2)

def p_index():
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in NAV[1:])
    body = ('<div class="boardw"><h1 style="font-size:20px;margin:0">Deep sky: the Guiding Assistant and guide corrections (approved 2026-12-23)</h1>'
            '<p style="color:var(--muted);margin:0">iPad landscape 1180 x 820; the phone shows status only. The site, the night, every number and every time are invented. '
            'A dashed ember outline (button at the foot) marks what is new. README.md has the decisions; server-design.md the data model and the API.</p>'
            f'<div class="map-index" style="grid-template-columns:repeat(2,1fr)">{cards}</div></div>')
    open(os.path.join(HERE, 'index.html'), 'w').write(S['_page']('Deep sky: Guiding Assistant', body, ''))

p05()
p06()
p_index()
open(os.path.join(HERE, 'shots.txt'), 'w').write('\n'.join(f'{n} {k}' for n, k in shots))
print('written', len(shots), 'pages')
