# Deep sky mosaic (approved 2026-12-23). Static mockups, not product code.
# Reuses the approved language: the planning helpers (deep-sky/planning/gen.py, up to its pages), which load the
# sequencer helpers and deep-sky/visual/lib.py. Run: SKYCTL_DS=<docs/project/deep-sky of main> python3 gen.py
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

NAV = [('index.html', 'Index'), ('01-frame-mosaic.html', '1. Frame: the mosaic on the sky'), ('02-night-mosaic.html', '2. Night: a mosaic is one target'),
       ('03-run-mosaic.html', '3. Monitor and phone: the panel now'), ('04-review-mosaic.html', '4. Review: what each panel has')]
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

def mosaic_svg(W, H, cx, cy, scale, sel=None, done=(), cur=None, off=(), path=True, fan=1.0, knob=True, labels=True, thin=False, thumbs=None):
    """The panels on the picture: (cx, cy) the mosaic's centre in px, scale px per degree. Panel numbers follow ORDER.
    East is LEFT on a sky picture (north up), so column 0 (west) is drawn on the right."""
    pw, ph = PW * scale, PH * scale
    sx, sy = pw * (1 - OVL), ph * (1 - OVL)
    a = math.radians(ANG)
    out = [f'<svg class="mz" viewBox="0 0 {W} {H}">']
    if thumbs:
        out.append(thumbs)
    centres = {}
    for k, (c, r) in enumerate(ORDER):
        dx = ((COLS - 1) / 2 - c) * sx       # column 0 = west = right
        dy = (r - (ROWS - 1) / 2) * sy
        x = cx + dx * math.cos(a) - dy * math.sin(a)
        y = cy + dx * math.sin(a) + dy * math.cos(a)
        tilt = ANG + fan * (-(c - 1) * 1.6)  # the outer panels turn a little against each other (meridian convergence at Dec 61)
        centres[k + 1] = (x, y)
        n = k + 1
        st = 'off' if n in off else ('done' if n in done else ('cur' if n == cur else ''))
        sw_ = 3 if n == sel else (1.2 if thin else 1.6)
        dash = ' stroke-dasharray="6 5"' if st == 'off' else ''
        fill = 'rgba(242,101,42,.07)' if st != 'off' else 'none'
        if st == 'done': fill = 'rgba(98,227,143,.10)'
        if st == 'cur': fill = 'rgba(242,101,42,.16)'
        col = 'var(--faint)' if st == 'off' else 'var(--accent)'
        out.append(f'<g transform="translate({x:.1f} {y:.1f}) rotate({tilt:.2f})"><rect x="{-pw/2:.1f}" y="{-ph/2:.1f}" width="{pw:.1f}" height="{ph:.1f}" fill="{fill}" stroke="{col}" stroke-width="{sw_}"{dash}/>')
        if labels:
            lab = f'P{n}'
            out.append(f'<g transform="rotate({-tilt:.2f})"><rect x="-15" y="-10" width="30" height="20" rx="10" fill="{"var(--accent)" if st != "off" else "rgba(8,6,6,.82)"}" stroke="{col}"/>'
                       f'<text x="0" y="4.5" text-anchor="middle" class="pnum" style="fill:{"var(--accent-ink)" if st != "off" else "var(--faint)"}">{lab}</text></g>')
        out.append('</g>')
    if path:
        pts = [centres[k] for k in range(1, len(ORDER) + 1) if k not in off]
        d = 'M' + ' L'.join(f'{x:.1f} {y+18:.1f}' for x, y in pts)
        out.append(f'<path d="{d}" fill="none" stroke="var(--fg)" stroke-width="1.2" stroke-dasharray="3 4" opacity=".7" marker-end="url(#ah)"/>')
        out.insert(1, '<defs><marker id="ah" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" fill="var(--fg)"/></marker></defs>')
    if knob:
        top_mid_y = -(ROWS - 1) / 2 * sy - ph / 2
        kx, ky = cx - top_mid_y * math.sin(a), cy + top_mid_y * math.cos(a)
        ex, ey = kx - 26 * math.sin(a), ky - 26 * math.cos(a) * 1
        out.append(f'<line x1="{kx:.1f}" y1="{ky:.1f}" x2="{ex:.1f}" y2="{ey:.1f}" stroke="var(--accent)" stroke-width="2"/><circle cx="{ex:.1f}" cy="{ey-8:.1f}" r="10" fill="rgba(8,6,6,.82)" stroke="var(--accent)" stroke-width="2"/>')
        out.append(f'<path d="M{cx-11} {cy}h22M{cx} {cy-11}v22" stroke="var(--accent)" stroke-width="2"/>')
    out.append('</svg>')
    return ''.join(out), centres

def panel_shapes(cx, cy, scale, which, extra=''):
    pw, ph = PW * scale, PH * scale
    sx, sy = pw * (1 - OVL), ph * (1 - OVL)
    a = math.radians(ANG); out = ''
    for k, (c, r) in enumerate(ORDER):
        if k + 1 not in which: continue
        dx = ((COLS - 1) / 2 - c) * sx; dy = (r - (ROWS - 1) / 2) * sy
        x = cx + dx * math.cos(a) - dy * math.sin(a); y = cy + dx * math.sin(a) + dy * math.cos(a)
        tilt = ANG - (c - 1) * 1.6
        out += f'<rect transform="translate({x:.1f} {y:.1f}) rotate({tilt:.2f})" x="{-pw/2:.1f}" y="{-ph/2:.1f}" width="{pw:.1f}" height="{ph:.1f}" {extra.format(n=k+1)}/>'
    return out

def minigrid(done=(), cur=None, off=(), size=1.0):
    cells = []
    for r in range(ROWS):
        for c in range(COLS - 1, -1, -1):
            n = ORDER.index((c, r)) + 1
            cls = 'o' if n in off else ('d' if n in done else ('n' if n == cur else ''))
            cells.append(f'<i class="{cls}"></i>')
    return f'<span class="minigrid" style="grid-template-columns:repeat({COLS},auto)">{"".join(cells)}</span>'

def compass():
    return ('<div class="compass"><svg viewBox="0 0 64 64" style="width:64px;height:64px"><circle cx="32" cy="32" r="22" fill="none" stroke="currentColor" stroke-width="1"/>'
            '<path d="M32 10v12M32 42v12" stroke="currentColor"/><text x="32" y="8" text-anchor="middle" fill="currentColor" font-size="10">N</text>'
            '<text x="4" y="36" fill="currentColor" font-size="10">E</text></svg></div>')

# ================================================================ 1. Frame: the mosaic on the sky
def frame_toolbar(sel=1):
    t = ''.join(f'<span class="tchip{" on" if n == sel else ""}">{num(n)}{nm}<span class="lbl">{s}</span></span>' for n, nm, s in
                [(1, 'Heart and Soul', f'mosaic 3 &#215; 2'), (2, 'Rosette', '90&deg;')])
    return f'<span class="inp sel" style="font-weight:700">Plan: Heart and Soul mosaic</span><span class="tchips">{t}</span><span style="flex:1"></span><span class="quiet">2 of 2 framed</span>'

def frame_pic(w, h, sel=None, off=(), pop=None, solved=False):
    pic = lib.picture(w, h, 'california', seed=21, uid=f'fm{w}{sel}', zoom=1.6)
    svg, cen = mosaic_svg(w, h, w / 2 + 8, h / 2 + 6, 82 if w < 800 else 104, sel=sel, off=off)
    ghost = ''
    if solved:
        ghost = '<div class="ov" style="right:10px;bottom:84px"><span class="chip warn">&#9650; Camera at 99&deg; (solved): overlap 12 % at the corners</span></div>'
    ov = ('<div class="ov" style="left:10px;top:10px"><span class="chip">1 Heart and Soul &#183; the sky around it, 8&deg; wide</span></div>'
          '<div class="ov" style="left:10px;bottom:10px"><span class="chip">Drag the mosaic to move it &#183; turn the knob &#183; tap a panel</span></div>'
          '<div class="ov" style="right:10px;top:10px;flex-direction:column"><span class="mapbtn">+</span><span class="mapbtn">&minus;</span></div>')
    p = ''
    if pop:
        x, y = cen[pop]
        p = (f'<div class="popc new" style="left:{x-125:.0f}px;top:{y+70:.0f}px"><div class="ihead">{num(1)}<b>Panel P{pop}</b><span class="sp"></span>{badge("Left out", "off")}</div>'
             '<div class="why">Only stars here: leave it out tonight. The others keep their places; the order skips it.</div>'
             '<div class="btnrow"><button>Take it again</button></div></div>')
    return f'<div class="pic" style="border-radius:0 0 9px 9px">{pic}{svg}{compass()}{ov}{ghost}{p}</div>'

def framing_card(off=(), laptop=False):
    n = 6 - len(off)
    seg = '<div class="seg full new"><button>One frame</button><button class="on">Mosaic</button></div>'
    grid = ('<div class="r3 new" style="align-items:end"><div class="field">Columns<div class="stepper"><button>&minus;</button>' + inp('3') + '<button>+</button></div></div>'
            '<div class="field">Rows<div class="stepper"><button>&minus;</button>' + inp('2') + '<button>+</button></div></div>'
            + field('Overlap', '15 %') + '</div>')
    ang = ('<div class="r2" style="align-items:end"><div class="field">Sky angle<div class="btnrow" style="flex-wrap:nowrap"><button style="width:36px;padding:0">&minus;</button>'
           + inp('102&deg;', w='70px') + '<button style="width:36px;padding:0">+</button></div></div><button class="ghost">Along the object</button></div>')
    order = field('Order', 'From the west, row by row', sel=True, new=True)
    cover = (f'<div class="why new" style="color:var(--muted)">Covers <b style="color:var(--fg)">5.1&deg; &#215; 2.4&deg;</b> with {n} panels. Each panel takes {PANEL_H} of the plan&#39;s exposures; tonight fits {min(n,5)}, the rest the next night.'
             + (' P5 is left out.' if off else '') + '</div>')
    btn = '<div class="btnrow"><button>Use this framing for 1</button><button class="ghost">Go there now&#8230;</button></div>'
    return card('Framing', seg + grid + ang + order + cover + btn, b=('Draft', 'wait'))

def frame_ws(sel=None, off=(), pop=None, laptop=False, solved=False):
    w = 940 if laptop else 706
    h = 680 if laptop else 560
    title = 'Framing 1 &#183; Heart and Soul &#183; mosaic 3 &#215; 2'
    pic = (f'<section class="card grow" style="overflow:hidden"><header><h3>{title}</h3><span class="why">Askar V80 + 0.8x &#183; ASI2600MM &#183; each 1.9&deg; &#215; 1.3&deg; &#183; 2.02&Prime;/px</span><span class="menu">&#8943;</span></header>'
           f'{frame_pic(w, h, sel, off, pop, solved)}</section>')
    solve = card('Last solve', '<dl class="kv"><dt>Solved</dt><dd>18:22, 4 s</dd><dt>Off</dt><dd>0.4&prime; from P1&#39;s centre</dd><dt>Angle</dt><dd>101.6&deg;</dd></dl>'
                 '<div class="btnrow"><button>Solve now</button><button>Sync the mount</button></div>', b=('Centred', 'ok'))
    rot = card('Rotator', '<div class="why" style="font-size:13px;color:var(--muted)">CAA at 102.0&deg;. One angle for every panel: no turn between panels, none at the flip.</div>')
    return f'<div class="ws" style="grid-template-columns:1fr {372 if laptop else 360}px"><div class="col">{pic}</div><div class="col">{framing_card(off, laptop)}{solve}{rot}</div></div>'

RBM = runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 06:20', '1 Heart and Soul, 6 panels, then 2 Rosette Nebula &#183; ends with Park',
             '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')

def p01():
    d1 = device('frame', frame_toolbar(), frame_ws(), RBM, stat(), top=TOPM)
    d2 = device('frame', frame_toolbar(), frame_ws(sel=5, off=(5,), pop=5), RBM, stat(), top=TOPM)
    d3 = device('frame', frame_toolbar(), frame_ws(laptop=True, solved=True), RBM, stat(), kind='lap', top=TOPM)
    notes = """<h2>The job: cover an object bigger than my camera, the way I want</h2>
<p>A mosaic is <b>a way of framing one target</b>, not a new kind of screen. Frame already draws the sky around the target with the sensor on it (approved 2026-12-23); a mosaic draws <b>the panels</b> there instead of one rectangle: their true shape, the overlap (where two panels meet the tint is darker), the order as a dashed path with an arrow, and P1 to P6 on each. The person drags the whole mosaic, turns it by the one knob, and taps a panel to leave it out (page 2 of this frame). The fields on the right are their twins.</p>
<ul><li><b>One frame / Mosaic</b> at the top of the Framing card (the same card, the same Draft and <i>Use this framing for 1</i>). Mosaic adds three numbers (Columns, Rows, Overlap) and the Order; Sky angle, <i>Along the object</i> and the drag work for the whole mosaic. Up to 5 &#215; 5.</li>
<li><b>One sentence says what it costs</b>: what it covers, how long each panel takes with the plan's exposures, how many fit tonight. The exposures are NOT set here (Night is the only editor, as approved).</li>
<li><b>Order</b>: <i>From the west, row by row</i> (the default: the side that sets first goes first; the server works out which side that is from the site and the night), <i>From the east</i>, <i>Columns</i>, or the order you tap (the panels' numbers follow the order, so the numbers always say what comes next).</li>
<li><b>The shape is the real one</b>: at Dec +61&deg; the outer panels turn a little against each other (the lines of right ascension meet at the pole). All panels use one camera angle, so nothing turns between panels; the server computes every panel's centre on the tangent plane and says the smallest overlap that is left. Only when it falls under a third of what was asked is it a warning.</li>
<li><b>The solve is drawn against it</b> (laptop): the last solve's angle, when it differs from the plan without a rotator, gives the overlap really left ("Camera at 99&deg; (solved): overlap 12 % at the corners"). With a rotator the angle is set at the start of the target, once.</li>
<li><b>Rotator</b>: one angle for every panel, and no turn at the flip: a frame turned by 180&deg; covers the same sky (ADR 0048 turns the frames over), so a flip in the middle of a panel only re-centres that panel.</li></ul>
<p>Left out of the first release (said, not drawn): a per-panel angle that keeps the panels square to each other (needs a rotator turn between panels), mosaics over 5 &#215; 5, a different exposure plan per panel.</p>"""
    write('01-frame-mosaic.html', 'Frame: the mosaic drawn on the sky, dragged, turned, a panel tapped', frames(
        ('1. Frame, target 1 as a 3 &#215; 2 mosaic, 15 % overlap, from the west. The order is the dashed path.', d1),
        ('2. P5 tapped: only stars there, left out. The path skips it; the sentence says 5 panels.', d2),
        ('3. Laptop 1440 &#215; 900: the last solve says the camera sits at 99&deg;, and the overlap that leaves.', d3)), notes, 3)

# ================================================================ 2. Night: a mosaic is one target
def strip_m(now=None, h=58, done=(), cur=None, next_night=(6,)):
    # target 1 as six panel segments, then Rosette
    seg = [(18.92, 20.27), (20.28, 21.63), (21.64, 23.08), (23.09, 0.45), (0.46, 1.82)]
    bars = ''
    for k, (a, b) in enumerate(seg):
        n = k + 1
        cls = 'pn' + (' first' if n == 1 else '') + (' last' if n == 5 else '') + (' next' if n in next_night else '')
        bars += f'<i class="{cls}" style="left:{X(a):.1f}%;width:{X(b)-X(a):.1f}%;background:var(--c1)">{"1 " if n == 1 else ""}P{n}</i>'
    bars += f'<i style="left:{X(1.92):.1f}%;width:{X(6.2)-X(1.92):.1f}%;background:var(--c2)">2 Rosette</i>'
    nw = f'<div class="now" style="left:{X(now):.1f}%"></div>' if now else ''
    return (f'<div class="night new" style="height:{h}px"><div class="bars">{bars}</div>'
            f'<div class="flip" style="left:{X(0.05):.1f}%"></div>{nw}'
            f'<span class="lab" style="left:4px">18:00</span><span class="lab" style="left:{X(0):.1f}%">00:00</span><span class="lab" style="right:4px">06:30</span>'
            '<div class="moon" style="background:linear-gradient(90deg,transparent,rgba(255,255,255,.2) 8%,rgba(255,255,255,.2) 40%,transparent 46%)"></div></div>')

def tgt_mosaic(sel=True, state='idle'):
    rows = ''
    for f, n, s, g in [('Ha', 10, 300, 2), ('O', 6, 300, 1)]:
        rows += f'<div class="blk"><span>{fl(f)}</span><span class="prog"><i style="width:0%"></i></span><span class="n">{n} &#215; {s} s per panel</span><span class="n"><span class="goal">goal {g} h</span></span></div>'
    pans = '<div class="new" style="display:flex;gap:10px;align-items:center;padding:2px 0 0 32px;font-size:12.5px;color:var(--muted)">' + minigrid() + ' 6 panels &#183; P1 to P5 tonight, P6 the next night &#183; panel after panel</div>'
    return (f'<div class="tgt{" sel" if sel else ""}"><div class="hd">{num(1)}<b>Heart and Soul</b><span class="why">IC 1805, IC 1848 &#183; mosaic 3 &#215; 2</span>'
            f'<span class="when">{badge("Planned", "")} 18:55 to 01:50</span></div>{rows}{pans}</div>')

def tgt_ros():
    return (f'<div class="tgt"><div class="hd">{num(2)}<b>Rosette Nebula</b><span class="why">NGC 2244</span><span class="when">{badge("Planned", "")} 01:55 to 06:20</span></div>'
            f'<div class="blk"><span>{fl("S")}</span><span class="prog"><i style="width:0%"></i></span><span class="n">18 of 45 &#183; 180 s</span><span class="n"><span class="goal">goal 6 h</span></span></div></div>')

def night_doc_m():
    body = (strip_m() + S['START_LINE'].format(sel='') + tgt_mosaic() + tgt_ros()
            + '<button class="ghost" style="justify-content:flex-start;border-style:solid;color:var(--muted)">+ Add to the night</button>'
            + S['END_LINE'].format(sel='') + S['ALL_LINE'].format(sel=''))
    return (f'<section class="card grow"><header><h3>Night</h3><span class="why">2 targets, 7 panels &#183; 10 h 10 of light</span><span class="menu">&#8943;</span></header>'
            f'<div class="bd scroll" style="gap:8px">{body}</div></section>')

def panel_grid(sel=3, done=(), cur=None, off=(), prog=None, times=True, compact=False):
    cells = ''
    for r in range(ROWS):
        for c in range(COLS - 1, -1, -1):
            n = ORDER.index((c, r)) + 1
            cls = 'pc' + (' sel' if n == sel else '') + (' off' if n in off else '') + (' now' if n == cur else '')
            p = (prog or {}).get(n, 0)
            if n in off: sub = 'left out'
            elif prog: sub = f'{p} %'
            else: sub = ('next night' if n == 6 else TIMES[n - 1])
            cells += f'<div class="{cls}"><b>P{n}</b><span>{sub}</span><i><u style="width:{p}%"></u></i></div>'
    cs = ' compact' if compact else ''
    return f'<div class="pgrid new{cs}" style="grid-template-columns:repeat({COLS},1fr)">{cells}</div>'

def insp_mosaic():
    head = (f'<div class="ihead">{num(1)}<b>Heart and Soul</b><span class="why">mosaic 3 &#215; 2</span><span class="sp"></span><span class="menu" style="color:var(--faint);width:32px;text-align:center">&#8943;</span></div>')
    curve = S['alt_curve']('var(--c1)', (0.06, 0.73), h=50, moon=.12)
    pre = f'<div class="btnrow" style="gap:8px"><span class="field" style="flex-direction:row;align-items:center;gap:8px">Exposures {inp("Preset: Ha + OIII", sel=True)}</span></div>'
    br = (f'<div class="brow sel"><span>{fl("Ha")}</span><span>10 &#215; 300 s</span><span class="t">50 min a panel</span></div>'
          f'<div class="brow"><span>{fl("O")}</span><span>6 &#215; 300 s</span><span class="t">30 min a panel</span></div>')
    ed = (f'<div class="bed"><div style="display:flex;align-items:center;gap:6px;font-size:12.5px;color:var(--faint)">{fl("Ha")} this filter, on every panel</div>'
          f'<div class="r3">{field("Seconds", 300)}{field("Frames", 10)}{field("Gain", 100)}</div></div>')
    pan = ('<div class="field new" style="margin-top:2px">Panels <span class="why" style="display:inline">(tap one: its place in the night; leave it out from &#8943;)</span></div>'
           + panel_grid(sel=3)
           + '<div class="r2 new">' + field('Visit', 'Panel after panel', sel=True) + field('Goal per panel', '2 h of Ha') + '</div>'
           + '<div class="why new">P3 from 21:39 to 23:06. P6 does not fit tonight: the next night starts with it. Framing (columns, rows, overlap, angle) is changed in Frame.</div>')
    when = f'<div class="r2">{field("Start", "As soon as possible", sel=True)}{field("End", "When done", sel=True)}</div>'
    adv = '<details class="adv"><summary>Advanced <span>above 30&deg; &#183; Moon any &#183; centre each panel &#183; 102&deg; &#183; bin 1</span></summary></details>'
    return head + curve + pre + br + ed + pan + when + adv

def p02():
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc_m()}</div><div class="col">{insp_card(insp_mosaic())}</div></div>'
    tb = S['seq_toolbar'](warn=0).replace('California and Rosette', 'Heart and Soul mosaic')
    d1 = device('sequence', tb, ws, RBM, stat(), top=TOPM)
    notes = """<h2>A mosaic is one target with panels, everywhere</h2>
<p>The night document keeps <b>one row per target</b>; a mosaic target says <i>mosaic 3 &#215; 2</i> and gets one line with a small grid (each cell a panel: empty planned, filled done, ember now, dashed left out). Its exposures are the target's exposures and are taken <b>on every panel</b> ("10 &#215; 300 s per panel"). The night strip draws the target's bar cut into its panels, P1 to P6, and a panel that does not fit tonight is not drawn: its cell in the grid says <i>next night</i>.</p>
<ul><li><b>The Inspector gains one block, Panels</b>: the grid laid out as on the sky (west on the right, as in Frame), each cell its time tonight or its progress. Tapping a panel shows its place on the strip; <i>Leave out</i> and <i>Take it again</i> are in the cell's &#8943; (Frame does the same on the picture: one setting, two views of it).</li>
<li><b>Visit</b>: <i>Panel after panel</i> (default: all of P1's frames, then P2; fewest moves, and a finished panel is finished) or <i>A round on each panel</i> (one round of the filters on every panel, then again: an even depth if the night is cut short, at the cost of a Go to and a centring every round). Question 1.</li>
<li><b>Goal per panel</b>: the goal across nights is per panel (each panel needs the same light). The next night begins with the first panel short of its goal; nothing is retaken.</li>
<li><b>Framing is not edited here</b> (the Advanced line says the angle; columns, rows and overlap say "changed in Frame"), as the approved planning rule wants: Frame frames, Night says what the box does.</li>
<li>Control count of the Inspector: 13 (the approved 12, plus Panels' grid as one control and Visit; Goal per panel replaces the filter's goal).</li></ul>"""
    write('02-night-mosaic.html', 'Night: a mosaic is one target; its panels are a grid and a cut bar', frames(
        ('1. Night before dark: 1 Heart and Soul selected, P3 tapped in Panels; P6 does not fit tonight: its cell says next night.', d1)), notes, 1)

# ================================================================ 3. Monitor and phone during the run
def p03():
    W, H = 738, 500
    pic = lib.picture(W, H, 'california', seed=27, uid='monm', zoom=1.0)
    film = ''
    for i, n in enumerate(range(30, 43)):
        cls = 'now' if n == 42 else ''
        mark = '<span style="position:absolute;left:-4px;top:0;bottom:0;border-left:2px solid var(--accent)"></span>' if n == 34 else ''
        film += f'<div class="fr {cls}" style="position:relative">{mark}<div class="th">{lib.picture(116, 80, "california", seed=27 if n >= 34 else 21, uid=f"mm{n}", nstars=50)}</div><div class="q"></div>{"P4 " if n == 34 else ""}{n}</div>'
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    pc = (f'<section class="card grow"><header><h3>Live view</h3><div class="seg"><button class="on">Follows the run</button><button>Focus assist</button></div><span class="menu">&#8943;</span></header>'
          f'<div class="pic">{pic}'
          f'<div class="ov" style="left:10px;top:10px">{chip(num(1) + "<b>Heart and Soul</b>", "acc")}{chip(minigrid(done=(1,2,3), cur=4) + " P4 of 6", "new")}{chip(fl("Ha") + " 8 of 10 &#183; 300 s")}</div>'
          f'<div class="ov" style="right:10px;top:10px">{chip("HFR 2.4 px")}{chip("1 210 stars")}</div>'
          f'<div class="ov" style="left:10px;bottom:10px">{chip(ic("thermo", "s") + "&minus;10.0 &deg;C")}{chip(ic("guide", "s") + "0.71&Prime;")}{chip(ic("flip", "s") + "Flip done 00:03 &#183; P4 re-centred", "ok new")}</div>'
          f'</div><div class="film"><span class="lab">Last frames</span>{film}</div></section>')
    tonight = ('<section class="card"><header><h3>Tonight</h3><span class="why" style="margin-right:8px">00:14</span></header><div class="bd">'
               + strip_m(now=0.23, h=50)
               + panel_grid(sel=None, done=(1, 2, 3), cur=4, prog={1: 100, 2: 100, 3: 100, 4: 53, 5: 0, 6: 0}, compact=True)
               + f'<dl class="kv"><dt>Next</dt><dd>P5 at 00:28 (Go to, centre, 1 min)</dd><dt>Then</dt><dd>{num(2)} Rosette at 01:55</dd></dl></div></section>')
    r = random.Random(3)
    gplot = ('<div class="plot" style="height:64px"><svg viewBox="0 0 330 64" preserveAspectRatio="none"><line x1="0" x2="330" y1="32" y2="32" stroke="var(--line-soft)"/>'
             + lib.series([math.sin(i / 6) * .3 + r.gauss(0, .3) for i in range(80)], 330, 64, -2, 2, 'stroke="var(--info)" stroke-width="1.3"')
             + lib.series([r.gauss(0, .3) for i in range(80)], 330, 64, -2, 2, 'stroke="var(--warn)" stroke-width="1.3" stroke-dasharray="4 2"')
             + '<line x1="196" x2="196" y1="0" y2="64" stroke="var(--warn)" stroke-dasharray="2 3"/><text x="200" y="11" fill="var(--faint)" font-size="10" font-family="system-ui">flip</text></svg></div>')
    guide = ('<section class="card"><header><h3>Guiding</h3>' + badge('Guiding', 'run') + '<span class="menu">&#8943;</span></header><div class="bd">' + gplot
             + '<div class="big"><b>0.71&Prime;</b><span>RMS &#183; RA 0.52 &#183; Dec 0.48</span></div><div class="btnrow"><button>Pause guiding</button><button>Dither now</button></div></div></section>')
    sf = ('<section class="card"><header><h3>Sky and focus</h3><span class="menu">&#8943;</span></header><div class="bd"><div class="big"><b>2.4 px</b><span>HFR &#183; 1 210 stars</span></div>'
          '<div class="why">P4 since 23:06 &#183; nothing left out</div></div></section>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{pc}</div><div class="col">{tonight}{guide}{sf}</div></div>'
    rb = runbar('Running', 'run', '1 Heart and Soul &#183; P4 of 6 &#183; Ha 8 of 10', 'P4 ends 00:28 &#183; next: P5, then 2 Rosette at 01:55',
                '<button>Pause</button><button>Skip panel</button><button>More</button><button class="stopm">Stop motion</button>', prog=58)
    d1 = device('monitor', '', ws, rb, stat('Flip done at 00:03: P4 centred 0.5&prime; off, guiding again after 48 s.'), top=topbar('00:14', 24.23))
    # phone, status only
    tabs = [('Glance', 'monitor'), ('Live', 'camera'), ('Run', 'sequence'), ('Alerts', 'alert'), ('More', 'chev')]
    def phone(dest, screen, rb, statline):
        pb = ''.join(f'<a class="{"on" if n == dest else ""}">{ic(i)}<span>{n}</span></a>' for n, i in tabs)
        tb = ('<header class="top2" style="height:48px"><span class="logo"><i></i></span><span class="rig"><b>Askar V80</b><span>00:14 &#183; Moon 12 %</span></span><span class="grow"></span>'
              f'<span class="ico">{ic("help")}</span><span class="ico">{ic("gear")}</span></header>')
        return (f'<div class="dev phone touch" style="display:inline-grid;vertical-align:top;margin-right:18px">{tb}<div class="pscreen">{screen}</div>{rb}'
                f'<footer class="stat"><span>{statline}</span></footer><nav class="pbar" style="grid-template-columns:repeat(5,1fr)">{pb}</nav></div>')
    glance = (card('Tonight', '<div class="ihead">' + badge('Running', 'run') + '<b style="font-size:14px">1 Heart and Soul, P4 of 6</b></div>'
                   '<div class="new" style="display:flex;gap:8px;align-items:center;font-size:13px;color:var(--muted)">' + minigrid(done=(1, 2, 3), cur=4) + ' Ha 8 of 10 &#183; P5 at 00:28</div>'
                   '<div class="btnrow fill"><button class="stopm">Stop motion</button><button>Pause</button></div>'
                   '<div class="btnrow fill"><button>Skip panel</button><button>More</button></div>')
              + card('The night', strip_m(now=0.23, h=50) + '<dl class="kv"><dt>Now</dt><dd>' + num(1) + ' P4 of 6</dd><dt>Then</dt><dd>' + num(2) + ' Rosette at 01:55</dd></dl>'))
    crb = runbar('Running', 'run', 'Heart and Soul P4/6', 'next: P5 00:28', '<button>Pause</button><button class="stopm">Stop motion</button>', prog=58)
    runv = card('Run', '<div class="ihead">' + num(1) + '<b>Heart and Soul</b></div>' + panel_grid(sel=None, done=(1, 2, 3), cur=4, prog={1: 100, 2: 100, 3: 100, 4: 53})
                + '<div class="why">Read only on the phone.</div>')
    ph = '<div style="padding:10px 22px">' + phone('Glance', glance, '', 'Flip done 00:03') + phone('Run', runv, crb, 'Nothing needs you.') + '</div>'
    notes = """<h2>The panel now: a chip, a card, a word in the run bar</h2>
<ul><li><b>The target chip stays the target</b> (1 Heart and Soul); a second chip says the panel with the small grid: "P4 of 6". The colour stays the target's; the panel is a number, never a new colour (the five target colours are for targets).</li>
<li><b>The run bar</b> says "1 Heart and Soul &#183; P4 of 6 &#183; Ha 8 of 10" and offers <b>Skip panel</b> in place of Skip target while a mosaic runs (Skip target moves to More). Same verbs, same three buttons.</li>
<li><b>Monitor's right column keeps its three approved cards.</b> <b>Tonight</b> holds the mosaic: the strip cut into panels, then the panel grid (each panel's share of its goal, the one now outlined), then Next and Then. Guiding marks the flip on its graph; Sky and focus says since when it is this panel. No fourth card.</li>
<li><b>The flip</b> in the middle of P4: the chip and the status bar say "Flip done 00:03 &#183; P4 re-centred"; the filmstrip marks where P4 began. Nothing turns (one angle; a frame turned over covers the same sky).</li>
<li><b>Phone</b>: status only. Glance and Run show the grid and "P4 of 6"; Skip panel is the run bar's own button (the rescue set).</li>
<li><b>Logs</b>: the night's block lane is cut into panels like the strip; The story says "P4 began at 23:06 (centred 0.3&prime; off)". Not drawn: same component as the strip.</li></ul>"""
    body = frames(('1. Monitor at 00:14, P4 of 6, just after the flip.', d1)) + f'<div style="margin:0 0 22px"><p class="cap" style="margin:10px 22px 6px">2. Phone: Glance and Run, read only.</p>{ph}</div>'
    write('03-run-mosaic.html', 'Monitor and phone during a mosaic: the panel now', body, notes, 1)
    shots.append(('03-run-mosaic#phones', 0))

# ================================================================ 4. Review
def p04():
    W, H = 380, 300
    thumbs = ''
    best = {1: 2.1, 2: 2.0, 3: 2.2, 4: 2.3, 5: None, 6: None}
    svg_bg = '<rect width="100%" height="100%" fill="#050505"/>'
    # the layout: each panel's best frame where it sits (a quick look, not a stitched picture)
    pic = lib.picture(W, H, 'california', seed=21, uid='rvm', zoom=1.6)
    msvg, cen = mosaic_svg(W, H, W / 2 + 4, H / 2, 62, sel=4, done=(1, 2, 3), cur=4, path=False, knob=False)
    # grey out panels with no frames: a dark veil over the right side of the picture
    cx, cy, sc = W / 2 + 4, H / 2, 62
    lv = {1: .0, 2: .12, 3: -.1, 4: .05}
    veil = (f'<svg class="mz" viewBox="0 0 {W} {H}"><defs><mask id="rvmask"><rect width="{W}" height="{H}" fill="#fff"/>'
            + panel_shapes(cx, cy, sc, (1, 2, 3, 4), 'fill="#000"') + f'</mask></defs><rect width="{W}" height="{H}" fill="#050505" mask="url(#rvmask)"/>'
            + panel_shapes(cx, cy, sc, (2, 3), 'fill="#fff" opacity=".05"') + '</svg>')
    msvg, cen = mosaic_svg(W, H, cx, cy, sc, sel=4, off=(5, 6), path=False, knob=False, thin=True)
    msvg = msvg.replace('rgba(242,101,42,.07)', 'none')
    lay = (f'<div class="pic" style="height:{H}px;flex:none;border-radius:8px">{pic}{veil}{msvg}'
           '<div class="ov" style="left:8px;top:8px"><span class="chip">Each panel&#39;s best frame where it sits &#183; not stitched</span></div></div>')
    bars = ''
    for n, ha, o in [(1, 100, 100), (2, 100, 100), (3, 100, 100), (4, 80, 0), (5, 0, 0), (6, 0, 0)]:
        bars += (f'<div class="blk" style="grid-template-columns:38px 30px 1fr 30px 1fr 60px;{"outline:1px solid var(--accent);border-radius:6px" if n == 4 else ""}"><b>P{n}</b>'
                 f'<span>{fl("Ha")}</span><span class="prog"><i style="width:{ha}%"></i></span><span>{fl("O")}</span><span class="prog"><i style="width:{o}%"></i></span>'
                 f'<span class="n" style="text-align:right">{"next night" if n == 6 else ("tonight" if n == 5 else f"{(ha*50+o*30)//100} min")}</span></div>')
    head = ('<div class="big"><b>4 h 37 min</b><span>of light kept tonight, P1 to P4</span></div>'
            '<div class="why">Goal 2 h of Ha and 1 h of OIII per panel; P1 to P3 are done for good.</div>')
    every = ''
    r = random.Random(4)
    for i in range(16):
        hgt = 60 + r.random() * 25
        every += f'<i style="height:{hgt:.0f}%;background:var(--ok)"></i>'
    evbars = (f'<div style="display:flex;align-items:flex-end;gap:3px;height:70px;padding:6px;border:1px solid var(--line-soft);border-radius:8px;background:var(--plot-bg,#080606)">'
              + every.replace('<i ', '<i style="flex:1;border-radius:2px 2px 0 0;display:block" ', 0) + '</div>')
    evbars = '<div style="display:flex;align-items:flex-end;gap:3px;height:70px;padding:6px;border:1px solid var(--line-soft);border-radius:8px;background:#080606">' + ''.join(
        f'<span style="flex:1;height:{60 + r.random()*30:.0f}%;background:{"var(--warn)" if i == 6 else "var(--ok)"};border-radius:2px 2px 0 0"></span>' for i in range(16)) + '</div>'
    main = (f'<section class="card grow"><header><h3>{num(1)} Heart and Soul &#183; mosaic 3 &#215; 2</h3><span class="why">tonight so far</span><span class="menu">&#8943;</span></header>'
            f'<div class="bd" style="display:grid;grid-template-columns:{W}px 1fr;gap:12px;align-content:start">'
            f'<div>{lay}</div><div style="display:flex;flex-direction:column;gap:8px">{head}<div class="new" style="display:flex;flex-direction:column;gap:4px">{bars}</div></div>'
            f'<div style="grid-column:1 / -1;display:flex;flex-direction:column;gap:6px"><div style="display:flex;justify-content:space-between;font-size:13px"><b>P4: every frame, by stars found</b><span class="why">Kept 15 &#183; left out 1 &#183; P4 chosen on the layout</span></div>{evbars}'
            '<div class="film" style="border:0;padding:4px 0">' + ''.join(f'<div class="fr{c}"><div class="th" style="width:96px;height:64px">{lib.picture(96, 64, "california", seed=27, uid=f"rvf{i}", nstars=40)}</div><div class="q" style="width:96px"></div>{t}</div>' for i, (t, c) in enumerate([('34 &#183; first', ''), ('39 &#183; best', ''), ('40 &#183; left out', ' out'), ('49 &#183; latest', ' now')])) + '</div>'
            '<div class="btnrow"><button>Show the frame</button><button class="ghost">' + ic('download', 's') + ' Download the night</button></div></div></div></section>')
    tonight = card('Tonight', f'<div class="ihead">{num(1)}<b>Heart and Soul</b><span class="sp"></span>{badge("Running", "run")}</div><div class="why">P4 of 6 &#183; 4 h 37 kept</div>'
                   f'<div class="ihead" style="margin-top:6px">{num(2)}<b>Rosette Nebula</b><span class="sp"></span>{badge("Waiting", "wait")}</div><div class="why">from 01:55</div>')
    files = card('Where the files are', '<div class="ihead">' + ic('drive', 's') + '<b>Capture drive</b><span class="why">1.4 TB free</span></div>'
                 '<div class="why new" style="font-family:ui-monospace,monospace;font-size:12px;color:var(--muted)">Heart and Soul/P1/Ha/&#8230;<br>Heart and Soul/P2/OIII/&#8230;<br>&#8230; one folder per panel</div>'
                 '<div class="why">Every frame&#39;s header names its panel and the mosaic (P4 of 3 &#215; 2), so a stacker groups them; nothing is stitched here.</div>'
                 '<button>Storage settings</button>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 330px"><div class="col">{main}</div><div class="col">{tonight}{files}</div></div>'
    rb = runbar('Running', 'run', '1 Heart and Soul &#183; P4 of 6 &#183; Ha 8 of 10', 'P4 ends 00:28 &#183; next: P5, then 2 Rosette at 01:55',
                '<button>Pause</button><button>More</button><button class="stopm">Stop motion</button>', prog=58)
    d1 = device('review', '', ws, rb, stat(), top=topbar('00:14', 24.23))
    notes = """<h2>What the night made, panel by panel</h2>
<ul><li>The Review page of a mosaic target shows <b>the layout</b>: each panel's best frame drawn where it sits on the sky, panels with no frames dark. It is a quick look, <b>not a stitched picture</b> (raw data is the product; stitching is the stacker's job), and says so on the chip.</li>
<li><b>Light kept per panel</b>, one row each, Ha and OIII side by side against the panel's goal: what is done, what tonight still takes, what waits for the next night.</li>
<li>Tapping a panel (on the layout or its row) chooses it for the rest of the page: <b>every frame</b> of that panel, left-out frames with <i>Put back</i>, the strip of first / best / latest.</li>
<li><b>Where the files are</b>: one folder per panel under the target, each frame's header names its panel and the mosaic. The folder layout and the header cards are in the server note.</li></ul>"""
    write('04-review-mosaic.html', 'Review: the mosaic laid out, the light of each panel', frames(('1. Review at 00:14: P4 chosen.', d1)), notes, 1)

def p_index():
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in NAV[1:])
    body = ('<div class="boardw"><h1 style="font-size:20px;margin:0">Deep sky: mosaic (approved 2026-12-23)</h1>'
            '<p style="color:var(--muted);margin:0">iPad landscape 1180 x 820 and laptop 1440 x 900 in the approved language (visual 2026-12-22, sequencer, planning and limits 2026-12-23); the phone shows status only. '
            'The site, the night, every number and every time are invented. A dashed ember outline (button at the foot) marks what is new. README.md has the decisions; server-design.md the data model and the API.</p>'
            f'<div class="map-index" style="grid-template-columns:repeat(2,1fr)">{cards}</div></div>')
    open(os.path.join(HERE, 'index.html'), 'w').write(S['_page']('Deep sky mosaic', body, ''))

ONLY = sys.argv[1:] or ['all']
fns = {'mosaic': (p01, p02, p03, p04)}
for fn in (fns['mosaic'] if 'all' in ONLY else sum((fns[k] for k in ONLY), ())):
    fn()
p_index()
open(os.path.join(HERE, 'shots.txt'), 'w').write('\n'.join(f'{n} {k}' for n, k in shots))
print('written', len(shots), 'pages')
