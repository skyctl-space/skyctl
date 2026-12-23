# Deep sky limits: the horizon as a picture, the Moon and altitude limits of a target, the star-size notice (proposal, 2026-12-23).
# Static mockups, not product code. Reuses the approved language: the planning helpers (../planning/gen.py, up to its pages),
# which load the sequencer helpers and ../deep-sky/visual/lib.py. Run: python3 gen.py
import os, sys, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
DS = os.environ.get('SKYCTL_DS') or os.path.join(HERE, '..')
sys.path.insert(0, HERE)
import sky
from sky import hz, altaz, spans, hhmm, OBJ, HZ

PL = os.path.join(DS, 'planning', 'gen.py')
src = open(PL).read().split('def p02():')[0]
G = {'__file__': os.path.join(HERE, 'gen.py'), '__name__': 'planlib'}
os.environ['SKYCTL_DS'] = DS
exec(compile(src, PL, 'exec'), G)
S = G['S']; lib = G['lib']
ic, badge, num, fl = lib.ic, lib.badge, lib.num, lib.fl
X, field, inp, sw = S['X'], S['field'], S['inp'], S['sw']
card, frames, stat, runbar, TOP = G['card'], G['frames'], S['stat'], S['runbar'], G['TOP']
tgt_card, block_rows, block_editor, insp_card, insp_allnight, TG = S['tgt_card'], S['block_rows'], S['block_editor'], S['insp_card'], S['insp_allnight'], S['TG']
START_LINE, END_LINE, ALL_LINE = S['START_LINE'], S['END_LINE'], S['ALL_LINE']

lib.EXT_CSS += r"""
/* ---- 2026-12-23 limits mockups: layouts of existing parts only ---- */
.dev.lap{width:1440px;height:900px;border-radius:0;border:0;box-shadow:none}
.scrimx{position:absolute;inset:0;background:rgba(0,0,0,.62);z-index:20;display:grid;place-items:center}
.sdlg{width:880px;height:788px;background:var(--bg);border:1px solid var(--line-soft);border-radius:12px;box-shadow:0 18px 60px rgba(0,0,0,.55);display:grid;grid-template-rows:56px 1fr;overflow:hidden}
.sdlg>header{display:flex;align-items:center;gap:8px;padding:0 10px 0 16px;border-bottom:1px solid var(--line-soft)}
.sdlg>header h2{margin:0;font-size:19px;flex:1;display:flex;align-items:center;gap:6px}
.sdlg>header .x{width:44px;height:44px;display:grid;place-items:center;color:var(--muted);font-size:18px}
.sbody{display:grid;grid-template-columns:252px 1fr;min-height:0}
.sbody.full{grid-template-columns:1fr}
.slist{border-right:1px solid var(--line-soft);padding:4px 8px;overflow:hidden}
.slist .g{font-size:11px;font-weight:700;letter-spacing:.04em;text-transform:uppercase;color:var(--faint);padding:10px 8px 4px}
.slist .r{display:flex;align-items:center;gap:10px;min-height:46px;padding:0 8px;border-radius:8px;font-size:13.5px}
.slist .r .i{width:18px;height:18px;color:var(--muted)}
.slist .r small{display:block;color:var(--faint);font-size:12px}
.slist .r.on{background:var(--raised);box-shadow:inset 3px 0 var(--accent)}
.spage{padding:14px 18px;display:flex;flex-direction:column;gap:12px;overflow:hidden;min-width:0}
.spage h3{font-size:17px;margin:0}
.sblock{border:1px solid var(--line-soft);border-radius:9px;background:var(--surface);padding:10px 12px;display:flex;flex-direction:column;gap:8px}
.sblock h4{margin:0;font-size:13.5px;display:flex;align-items:center;gap:8px}
.sblock h4 .sp{flex:1}
.pano{position:relative;border-radius:8px;border:1px solid var(--line-soft);overflow:hidden;background:#05060d;flex:none}
.pano svg{display:block;width:100%;height:100%}
body.red .pano::after{content:"";position:absolute;inset:0;background:#ff0000;mix-blend-mode:multiply;pointer-events:none;z-index:3}
.pano .ov{z-index:4}
.ptrow{display:grid;grid-template-columns:auto 1fr;gap:12px;align-items:start}
.footbtn{display:flex;gap:8px;justify-content:flex-end;align-items:center}
.lane2{grid-template-columns:222px 1fr 104px}
.tn .axis2{margin-right:124px}
.lane2 .tr i.hz{background:repeating-linear-gradient(90deg,var(--muted) 0 2px,transparent 2px 5px);opacity:.75;top:5px;height:12px;border-radius:3px}
.lane2 .sc.hzt{color:var(--fg)}
.lkey{display:flex;gap:14px;font-size:11.5px;color:var(--faint);align-items:center;white-space:nowrap}
.lkey i{display:inline-block;width:18px;height:9px;border-radius:2px;vertical-align:-1px;margin-right:4px}
.nights{display:grid;grid-template-columns:repeat(7,1fr);gap:4px;align-items:end;height:62px}
.nights div{display:flex;flex-direction:column;align-items:center;gap:2px;font-size:10.5px;color:var(--faint)}
.nights b{display:block;width:100%;border-radius:3px 3px 0 0;background:var(--c3)}
.nights b.z{background:transparent;border-top:2px dashed var(--line)}
.push{border-radius:16px;background:rgba(40,36,34,.94);border:1px solid var(--line);padding:10px 12px;display:flex;gap:10px;font-size:13px}
.push .lg{width:28px;height:28px;border-radius:7px;background:var(--accent);flex:none}
.push b{display:block}
.push .t{color:var(--faint);font-size:11.5px;margin-left:auto}
body.red button.pri,body.red .seg button.on{background:transparent;color:var(--fg);border:2px solid var(--fg)}
.stat .warn{color:var(--warn)}
.stat .warn::before{content:"\25B2  ";font-size:10px}
"""

NAV = [('index.html', 'Index'), ('01-horizon.html', '1. The horizon, drawn'), ('02-horizon-effect.html', '2. What the horizon changes'),
       ('03-moon-altitude.html', '3. Moon and altitude limits'), ('04-star-size.html', '4. Stars grew: the notice')]
shots = []

def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def write(name, title, body, notes, n_dev=1):
    below = f'<section class="below"><h1>{title}</h1>{nav(name)}{notes}</section>'
    html = S['_page'](title, body, below).replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is new</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, name), 'w').write(html)
    shots.append((name[:-5], n_dev))

def device(railon, toolbar, main, run, st, kind='ipadl', overlay='', pip=None, touch=True, top=None):
    tb = f'<div class="wsbar">{toolbar}</div>' if toolbar else ''
    rows = 'auto 1fr' if toolbar else '1fr'
    return (f'<div class="dev {kind}{" touch" if touch else ""}">{top or TOP}<div class="app">{lib.rail(railon, pip)}<div class="wsp" style="grid-template-rows:{rows};position:relative">{tb}{main}</div></div>{run}{st}{overlay}</div>')

RB = runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 03:08', '1 California Nebula, then 2 Rosette Nebula &#183; ends with Park',
            '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')

# ================================================================ the horizon picture
ROS_END = spans('ros')[0][1]            # behind the roof
ROS_END30 = spans('ros', use_hz=False)[0][1]
FLA = spans('fla')[0]; FLA30 = spans('fla', use_hz=False)[0]
COL = {'cal': 'var(--c1)', 'ros': 'var(--c2)', 'fla': 'var(--c3)', 'm81': 'var(--c3)'}
NUM = {'cal': 1, 'ros': 2, 'fla': 3, 'm81': 3}

def pano(W, H, sel=None, paths=('cal', 'ros', 'fla'), tele=None, drag=None, thumb=False, notes=True, moved=None):
    L, R, T, B = (6, 6, 6, 6) if thumb else (34, 10, 10, 24)
    pts = list(HZ)
    if moved is not None:
        i, a, h = moved; pts[i] = (a, h)
    def hz2(az):
        if moved is None: return hz(az)
        az %= 360; ext = pts + [(pts[0][0] + 360, pts[0][1])]; prev = (pts[-1][0] - 360, pts[-1][1])
        for a, h in ext:
            if az <= a: pa, ph = prev; return ph + (h - ph) * (az - pa) / (a - pa)
            prev = (a, h)
        return pts[0][1]
    x = lambda az: L + (az % 360.0001) / 360 * (W - L - R)
    y = lambda alt: T + (1 - alt / 90) * (H - T - B)
    o = [f'<svg viewBox="0 0 {W} {H}" preserveAspectRatio="none"><defs><linearGradient id="sk{W}" x1="0" y1="0" x2="0" y2="1">'
         '<stop offset="0" stop-color="#04040b"/><stop offset=".75" stop-color="#0d0d1d"/><stop offset="1" stop-color="#1f1d30"/></linearGradient></defs>'
         f'<rect x="0" y="0" width="{W}" height="{H}" fill="url(#sk{W})"/>']
    r = random.Random(4)
    for _ in range(18 if thumb else 70):
        a, h = r.uniform(0, 360), r.uniform(5, 88)
        o.append(f'<circle cx="{x(a):.1f}" cy="{y(h):.1f}" r="{r.choice([.6, .8, 1.1])}" fill="#cfd3e8" opacity="{r.uniform(.25, .7):.2f}"/>')
    if not thumb:
        for a in (15, 30, 45, 60, 75):
            o.append(f'<line x1="{L}" x2="{W-R}" y1="{y(a):.1f}" y2="{y(a):.1f}" stroke="#34313f" stroke-dasharray="2 5"/>'
                     f'<text x="{L-5}" y="{y(a)+3.5:.1f}" fill="var(--faint)" font-size="10.5" text-anchor="end" font-family="system-ui">{a}&deg;</text>')
    # the ground the person drew
    poly = [(0, hz2(0))] + sorted(pts) + [(360, hz2(0))]
    d = ' '.join(f'{x(a):.1f},{y(h):.1f}' for a, h in poly)
    o.append(f'<polygon points="{x(0):.1f},{y(0)+B:.1f} {d} {x(360):.1f},{y(0)+B:.1f}" fill="#0b0908"/>')
    o.append(f'<polyline points="{d}" fill="none" stroke="var(--muted)" stroke-width="1.6" stroke-linejoin="round"/>')
    # target paths: solid where seen, thin dashes where behind the ground
    for k in paths:
        segs = []; cur = []; vis_prev = None; t = 17.6
        best = (-99, 0, 0)
        while t <= 30.6:
            alt, az = altaz(*OBJ[k], t)
            if alt > 0:
                vis = alt >= hz2(az)
                if alt > best[0]: best = (alt, az, t)
                if cur and (abs(az - cur[-1][0]) > 180 or vis != vis_prev):
                    segs.append((vis_prev, cur)); cur = [cur[-1]] if abs(az - cur[-1][0]) <= 180 else []
                cur.append((az, alt)); vis_prev = vis
            elif cur:
                segs.append((vis_prev, cur)); cur = []
            t += 0.05
        if cur: segs.append((vis_prev, cur))
        c = COL[k]
        for vis, s in segs:
            if len(s) < 2: continue
            pp = ' '.join(f'{x(a):.1f},{y(h):.1f}' for a, h in s)
            if vis: o.append(f'<polyline points="{pp}" fill="none" stroke="{c}" stroke-width="{1.6 if thumb else 2.4}" stroke-linecap="round"/>')
            else: o.append(f'<polyline points="{pp}" fill="none" stroke="{c}" stroke-width="1.3" stroke-dasharray="3 4" opacity=".6"/>')
        if not thumb:
            for hh in (20, 22, 24, 26, 28):
                alt, az = altaz(*OBJ[k], hh)
                if alt > 3:
                    o.append(f'<circle cx="{x(az):.1f}" cy="{y(alt):.1f}" r="2.6" fill="{c}"/>'
                             f'<text x="{x(az)+5:.1f}" y="{y(alt)-5:.1f}" fill="var(--muted)" font-size="10" font-family="system-ui">{hh % 24:02d}</text>')
            dt = {'cal': 21.0, 'fla': 26.6, 'ros': 21.6, 'm81': 22.0}.get(k)
            ba, bz = (altaz(*OBJ[k], dt) if dt else (best[0], best[1]))
            o.append(f'<circle cx="{x(bz):.1f}" cy="{y(ba)-14:.1f}" r="9" fill="{c}"/><text x="{x(bz):.1f}" y="{y(ba)-10:.1f}" text-anchor="middle" font-size="11.5" font-weight="800" fill="#0e0c0b" font-family="system-ui">{NUM[k]}</text>')
    if not thumb:
        for a, n in ((0, 'N'), (45, 'NE'), (90, 'E'), (135, 'SE'), (180, 'S'), (225, 'SW'), (270, 'W'), (315, 'NW'), (360, 'N')):
            anc = 'start' if a == 0 else ('end' if a == 360 else 'middle')
            o.append(f'<text x="{x(a):.1f}" y="{H-7}" fill="var(--muted)" font-size="11" font-weight="700" text-anchor="{anc}" font-family="system-ui">{n}</text>')
        if notes:
            for (a, b), n in sky.NAMES:
                m = (a + b) / 2
                o.append(f'<text x="{x(m):.1f}" y="{y(max(hz2(m) - 9, 3)):.1f}" fill="var(--faint)" font-size="11" text-anchor="middle" font-family="system-ui">{n[4:]}</text>')
        for i, (a, h) in enumerate(pts):
            if i == sel:
                o.append(f'<line x1="{x(a):.1f}" x2="{x(a):.1f}" y1="{T}" y2="{H-B}" stroke="var(--accent)" stroke-dasharray="2 4" opacity=".7"/>'
                         f'<circle cx="{x(a):.1f}" cy="{y(h):.1f}" r="9" fill="var(--accent)" stroke="#0e0c0b" stroke-width="2"/>')
            else:
                o.append(f'<circle cx="{x(a):.1f}" cy="{y(h):.1f}" r="5" fill="#0e0c0b" stroke="var(--fg)" stroke-width="1.6"/>')
        if drag is not None:
            a, h = pts[sel]
            o.append(f'<circle cx="{x(drag[0]):.1f}" cy="{y(drag[1]):.1f}" r="7" fill="none" stroke="var(--muted)" stroke-dasharray="2 2"/>')
        if tele:
            a, h = tele
            o.append(f'<g stroke="var(--fg)" stroke-width="1.6" fill="none"><circle cx="{x(a):.1f}" cy="{y(h):.1f}" r="11"/>'
                     f'<path d="M{x(a)-18:.1f} {y(h):.1f}h10M{x(a)+8:.1f} {y(h):.1f}h10M{x(a):.1f} {y(h)-18:.1f}v10M{x(a):.1f} {y(h)+8:.1f}v10"/></g>')
    else:
        for i, (a, h) in enumerate(pts):
            o.append(f'<circle cx="{x(a):.1f}" cy="{y(h):.1f}" r="1.8" fill="var(--fg)"/>')
    o.append('</svg>')
    return ''.join(o), x, y

def pano_box(W, H, **kw):
    svg, x, y = pano(W, H, **kw)
    return svg, x, y

# ================================================================ Settings dialog
SLIST = [('Box and access', [('box', 'Box', 'Askar box &#183; deep sky'), ('lock', 'Security', 'this iPad is paired'), ('globe', 'Language', 'English')]),
         ('Place and computer', [('pin', 'Site and clock', '45.0&deg; N, 10.0&deg; E &#183; horizon drawn'), ('sky', 'Sky', 'catalogues, pictures'), ('drive', 'Storage', 'SD card &#183; 61 GB free'),
                                 ('power', 'Power and computer', ''), ('sliders', 'Advanced', '')]),
         ('Deep sky', [('alert', 'Notifications', 'to this phone'), ('sliders', 'Display', '')]),
         ('Help', [('help', 'Help and records', '')])]
SIC = {'box': 'box', 'lock': 'eye', 'globe': 'link', 'pin': 'target', 'sky': 'star', 'drive': 'drive', 'power': 'park', 'sliders': 'sequence', 'alert': 'alert', 'help': 'help'}

def slist(on='Site and clock'):
    out = ''
    for g, rows in SLIST:
        out += f'<div class="g">{g}</div>'
        for i, n, s in rows:
            out += f'<div class="r{" on" if n == on else ""}">{ic(SIC[i])}<span>{n}{f"<small>{s}</small>" if s else ""}</span></div>'
    return f'<div class="slist">{out}</div>'

def dialog(title, body, task=False, back=None):
    bk = f'<span class="x" style="margin-left:-12px">&#8249;</span>' if back else ''
    sub = f'<span class="why" style="font-weight:400;font-size:13px">{back}</span>' if back else ''
    inner = body if task else slist() + body
    return (f'<div class="scrimx"><div class="sdlg"><header>{bk}<h2>{title}{sub}</h2><span class="x">&#10005;</span></header>'
            f'<div class="sbody{" full" if task else ""}">{inner}</div></div></div>')

def site_page():
    svg, _, _ = pano(560, 110, thumb=True, paths=())
    hzb = ('<div class="sblock new"><h4>Horizon <span class="sp"></span>' + badge('Drawn', 'ok') + '</h4>'
           f'<div class="pano" style="height:110px">{svg}</div>'
           '<div class="why" style="font-size:12.5px;color:var(--muted)">31 points, drawn 20 Dec. The highest: the trees in the east, 48&deg;; the roof in the south-west, 36&deg;.</div>'
           '<div class="btnrow"><button>Edit the horizon</button><span class="why">Targets and Night count a target only above this line and its own lowest altitude. Nothing moves.</span></div></div>')
    place = ('<div class="sblock"><h4>Place</h4><div class="r3">' + field('Latitude', '45.00&deg; N') + field('Longitude', '10.00&deg; E') + field('Height', '210 m') + '</div>'
             '<div class="btnrow"><button class="ghost">Use this iPad&#39;s location</button></div></div>')
    clock = ('<div class="sblock"><h4>Clock <span class="sp"></span>' + badge('Synchronised', 'ok') + '</h4><div class="why" style="font-size:12.5px;color:var(--muted)">18:31:07, from the internet. Twilight and every altitude are worked out from this place and clock.</div></div>')
    return f'<div class="spage"><h3>Site and clock</h3>{place}{hzb}{clock}</div>'

def horizon_task(sel=7, laptop=False, drag=False):
    W, H = 846, 330
    if drag:
        sel = 7
        old = sky.HZ[sel]; sky.HZ[sel] = (84, 41)
        fla_new = spans('fla')[0][0]; ros_new = spans('ros')[0]
        sky.HZ[sel] = old
    moved = (sel, 84, 41) if drag else None
    tele = (84, 41) if drag else None
    svg, x, y = pano(W, H, sel=sel, tele=tele, moved=moved, drag=HZ[sel] if drag else None)
    a, h = (84, 41) if drag else HZ[sel]
    pn = sel + 1
    chip = (f'<div class="ov" style="left:{x(a)+14:.0f}px;top:{y(h)-44:.0f}px"><span class="chip acc">Point {pn} &#183; {a}&deg; &#183; {h}&deg; up</span></div>')
    if drag:
        chip += (f'<div class="ov" style="left:{x(84)+16:.0f}px;top:{y(41)+12:.0f}px"><span class="chip">Telescope now: 84&deg;, 41&deg; up</span></div>')
    pic = f'<div class="pano new" style="height:{H}px">{svg}{chip}</div>'
    tool = ('<div class="btnrow" style="gap:8px"><span class="seg small"><button class="on">Picture</button><button>List</button></span>'
            '<span class="chip acc" style="min-height:var(--ctl)">' + ic('check', 's') + 'Tonight&#39;s targets ' + num(1) + num(2) + num(3) + '</span>'
            '<span style="flex:1"></span><button class="ghost">Import a file&#8230;</button><button class="ghost">&#8943;</button></div>')
    hint = '<div class="why">Drag a point; tap the line to add one. Left to right is all around you, north to north; up is the altitude. A path is solid where you see the target, dashed where the ground hides it.</div>'
    if drag:
        ed = (f'<div class="sblock"><h4>Point {pn} <span class="why" style="font-weight:400">of 31 &#183; on the stretch you called <b style="color:var(--fg)">trees</b></span><span class="sp"></span><button class="ghost">Delete</button></h4>'
              '<div class="r3" style="grid-template-columns:1fr 1fr 1.4fr;align-items:end">' + field('Azimuth', '84&deg;') + field('Altitude', '41&deg;')
              + '<button class="new">Put it where the telescope points</button></div>'
              '<div class="why">The telescope is read from the mount (84&deg;, 41&deg; up). You aimed it at the top of the tree with the pad in Equipment: it is lower than you drew. Nothing moves from here.</div></div>')
        eff = ('<div class="sblock new"><h4>What this changes tonight</h4>'
               f'<div style="font-size:13px">{num(2)} Rosette: no change (it passes the trees before 23:40, its start). '
               f'{num(3)} Flaming Star: clear from {hhmm(fla_new)} instead of {hhmm(FLA[0])}.</div></div>')
    else:
        ed = (f'<div class="sblock"><h4>Point {pn} <span class="why" style="font-weight:400">of 31 &#183; the stretch is called</span> ' + inp('trees', w='120px')
              + '<span class="sp"></span><button class="ghost">Delete</button></h4>'
              '<div class="r3" style="grid-template-columns:1fr 1fr 1.4fr;align-items:end">' + field('Azimuth', f'{a}&deg;') + field('Altitude', f'{h}&deg;')
              + '<button class="new">Put it where the telescope points</button></div></div>')
        eff = ('<div class="sblock new"><h4>What this changes tonight</h4>'
               f'<div style="font-size:13px">{num(2)} Rosette goes behind the roof at {hhmm(ROS_END)}, {int(round((ROS_END30-ROS_END)*60))} min before it is under 30&deg;. '
               f'{num(3)} Flaming Star is behind the trees until {hhmm(FLA[0])}.</div></div>')
    foot = '<div class="footbtn"><span class="why" style="margin-right:auto">31 of 72 points &#183; one horizon for this box</span><button class="ghost">Cancel</button><button class="pri">Save the horizon</button></div>'
    body = f'<div class="spage" style="gap:9px;padding:12px 16px">{tool}{pic}{hint}{ed}{eff}{foot}</div>'
    return dialog('Horizon', body, task=True, back='Site and clock')

def bg_targets(kind='ipadl'):
    return device('plan', G['plan_pick'](), '<div class="ws"><div class="col"><section class="card grow"></section></div><div class="col"><section class="card grow"></section></div></div>',
                  RB, stat(), kind=kind, touch=(kind == 'ipadl'))

def p01():
    d1 = bg_targets().replace('</div></div></div><div class="runbar"', '</div></div></div><div class="runbar"', 1)
    d1 = d1[:-6] + dialog('Settings', site_page()) + '</div>'
    d2 = bg_targets()[:-6] + horizon_task() + '</div>'
    d3 = bg_targets('lap')[:-6] + horizon_task(drag=True, laptop=True) + '</div>'
    notes = """<h2>The horizon is a picture of what you see from the telescope</h2>
<p>Like Equipment draws the rig and Logs draws the night, the horizon is drawn as <b>the thing itself</b>: a panorama all around you, north to north (left to right), altitude up, with <b>your trees and roof as a dark silhouette</b> under a line of points. You drag a point up to the top of the tree; you tap the line to add one; the stretch between two named points carries a word (<i>trees</i>, <i>roof</i>) that every later message uses ("behind the roof", not "below the custom horizon").</p>
<ul><li><b>Tonight's targets are drawn on it</b> (on by default, a chip turns them off): each path in its colour and number, with hour dots (20, 22, 00, 02, 04), <b>solid where you will see it and dashed where the ground hides it</b>. Moving a point changes the paths at once, and the box under the picture says what it changes tonight in one sentence.</li>
<li><b>Put it where the telescope points</b>: the mount's position (read only) becomes the point. Aim at the top of the tree with the pad in Equipment, come back, press. The page never moves the mount (ADR 0070: no route moves the mount from a list or a setting).</li>
<li><b>List</b> is the same points as a table (azimuth, altitude, name), for people who measured with a phone app; <b>Import a file</b> reads the plain "azimuth altitude" text that NINA, Stellarium and APT write (and <i>Export</i> is in &#8943;). The server's limit, 72 points, is said under the picture.</li>
<li><b>One place:</b> Settings &gt; Site and clock (the horizon belongs to the place, like the latitude; the server keeps one per box, <code>PUT /api/horizon</code>). The section's summary says "horizon drawn"; Targets and Night only show its effect and link here.</li>
<li>Cancel / <b>Save the horizon</b>: the dialog's one primary. While a night runs the horizon can still be saved: the next decision of the run uses it (the run bar then says why a target ended early).</li></ul>
<p>Frames: 1. Settings &gt; Site and clock with the horizon block (iPad, the Settings dialog is 880 px wide as built). 2. The horizon opened as the section's task, the whole dialog, a point selected. 3. Laptop 1440 x 900: a point dragged up to 41&deg; where the telescope points, the effect said live.</p>
<p>The horizon, the place and the times are <b>invented</b> (45&deg; N, 10&deg; E, a garden with trees in the east and a house in the south-west).</p>"""
    write('01-horizon.html', 'The horizon: drawn as a picture in Settings > Site and clock', frames(
        ('1. Settings &gt; Site and clock: the horizon as a small picture with its summary and Edit the horizon.', d1),
        ('2. Edit the horizon: the panorama with tonight&#39;s targets; point 9 on the trees selected.', d2),
        ('3. Laptop: point 9 dragged to where the telescope points; the effect on tonight is said at once.', d3)), notes, 3)

# ================================================================ what the horizon changes: Targets, Night, run bar
CANDS = [('fla', 'Flaming Star Nebula', 'IC 405 &#183; emission &#183; 30&prime;'), ('jel', 'Jellyfish Nebula', 'IC 443 &#183; supernova remnant &#183; 50&prime;'),
         ('heart', 'Heart Nebula', 'IC 1805 &#183; emission &#183; 2&deg;'), ('hor', 'Horsehead and Flame', 'IC 434 &#183; emission, dark &#183; 1&deg;'),
         ('cone', 'Cone Nebula', 'NGC 2264 &#183; emission &#183; 40&prime;'), ('soul', 'Soul Nebula', 'IC 1848 &#183; emission &#183; 1.5&deg;'),
         ('crab', 'Crab Nebula', 'M 1 &#183; supernova remnant &#183; 7&prime;'), ('ple', 'Pleiades', 'M 45 &#183; reflection &#183; 2&deg;')]
MOONNEAR = {'hor': (23.0, 26.2), 'cone': (22.5, 27.0), 'crab': (21.0, 25.5), 'ple': (18.0, 26.35)}
FREE0 = ROS_END

def lane(k, sel=False):
    w30 = spans(k, use_hz=False); wh = spans(k)
    out = ''
    if w30:
        a, b = w30[0][0], w30[-1][1]
        if a > 18.05: out += f'<i class="low" style="left:0;width:{X(a):.1f}%"></i>'
        for s, e in wh:
            out += f'<i style="left:{X(s):.1f}%;width:{X(e)-X(s):.1f}%{";background:var(--c3)" if sel else ""}"></i>'
        # the parts above 30 that the ground hides
        t = a; cur = None; step = 1 / 60
        while t <= b:
            inside = any(s <= t <= e for s, e in wh)
            if not inside and cur is None: cur = t
            if inside and cur is not None:
                out += f'<i class="hz new" style="left:{X(cur):.1f}%;width:{X(t)-X(cur):.1f}%"></i>'; cur = None
            t += step
        if cur is not None: out += f'<i class="hz new" style="left:{X(cur):.1f}%;width:{X(b)-X(cur):.1f}%"></i>'
    if k in MOONNEAR:
        m = MOONNEAR[k]; s0 = max(m[0], wh[0][0] if wh else m[0]); e0 = min(m[1], wh[-1][1] if wh else m[1])
        if e0 > s0: out += f'<i class="moon" style="left:{X(s0):.1f}%;width:{X(e0)-X(s0):.1f}%"></i>'
    return out, w30, wh

def verdict(k, w30, wh):
    if k == 'heart': return 'too big', ''
    if k in ('hor', 'cone', 'crab', 'ple') and k in MOONNEAR:
        if wh and w30 and wh[0][0] - w30[0][0] > .5: return f'trees to {hhmm(wh[0][0])}', 'hzt new'
        return {'hor': 'Moon 24&deg;', 'cone': 'Moon 28&deg;', 'crab': 'small, Moon', 'ple': 'Moon 18&deg;'}[k], 'warn'
    if not wh: return 'hidden', 'hzt'
    end = wh[-1][1]
    fit = max(0, end - FREE0)
    if fit > .25:
        return f'fits {int(fit)} h {int(round((fit % 1) * 60)):02d}', 'ok'
    if w30 and abs(w30[-1][1] - wh[-1][1]) > .05: return f'roof at {hhmm(end)}', 'hzt new'
    return f'ends {hhmm(end)}', ''

def your_night_bar():
    return (f'<b class="t" style="left:{X(18.92):.1f}%;width:{X(23.5)-X(18.92):.1f}%;background:var(--c1)">1 California</b>'
            f'<b class="t" style="left:{X(23.67):.1f}%;width:{X(ROS_END)-X(23.67):.1f}%;background:var(--c2)">2 Rosette</b>'
            f'<span class="free" style="left:{X(ROS_END):.1f}%;width:{X(30.0)-X(ROS_END):.1f}%">free</span>')

def tonight_list():
    free = 30.0 - ROS_END
    rows = (f'<div class="lane2 head"><div class="nm"><b>Your night</b><span>California and Rosette</span></div>'
            f'<div class="tr">{your_night_bar()}</div><div class="sc">{int(free)} h {int(round((free % 1) * 60)):02d} free</div></div>')
    rows += ('<div class="lane2 head"><div class="nm"><b>Moon</b><span>99 % lit, up 17:40 to 07:50</span></div>'
             '<div class="tr"><i style="left:0;width:100%;background:#ece6e0;opacity:.35;top:9px;height:4px"></i></div><div class="sc">all night</div></div>')
    for i, (k, nm, sub) in enumerate(CANDS):
        tr, w30, wh = lane(k)
        v, c = verdict(k, w30, wh)
        rows += f'<div class="lane2{" sel" if i == 0 else ""}"><div class="nm"><b>{nm}</b><span>{sub}</span></div><div class="tr">{tr}</div><div class="sc {c}">{v}</div></div>'
    return f'<div class="tn">{G["axis"]()}<div class="listsc">{rows}</div></div>'

def hz_curve(k, h=70, lo=30, hi=None, moon=None, wait=None, now=None):
    """the target's altitude through the night, with the ground along its path drawn under it"""
    W = 300
    tx = lambda t: (t - 18) / 12.5 * W
    ty = lambda a: h - 4 - (h - 10) * max(0, a) / 90
    ts = [18 + i * 12.5 / 120 for i in range(121)]
    ground = ' '.join(f'{tx(t):.1f},{ty(hz(altaz(*OBJ[k], t)[1])):.1f}' for t in ts)
    o = [f'<div class="curve new" style="height:{h}px"><svg viewBox="0 0 {W} {h}" preserveAspectRatio="none">']
    ok = spans(k, lo=lo, hi=hi)
    for s, e in ok:
        o.append(f'<rect x="{tx(s):.1f}" y="0" width="{tx(e)-tx(s):.1f}" height="{h}" fill="{COL[k]}" opacity=".15"/>')
    if wait:
        o.append(f'<rect x="{tx(wait[0]):.1f}" y="0" width="{tx(wait[1])-tx(wait[0]):.1f}" height="{h}" fill="none" stroke="var(--muted)" stroke-dasharray="3 3"/>')
    o.append(f'<polygon points="0,{h} {ground} {W},{h}" fill="#000" opacity=".85"/><polyline points="{ground}" fill="none" stroke="var(--muted)" stroke-width="1"/>')
    o.append(f'<line x1="0" x2="{W}" y1="{ty(lo):.1f}" y2="{ty(lo):.1f}" stroke="var(--faint)" stroke-dasharray="3 4"/>')
    if hi: o.append(f'<line x1="0" x2="{W}" y1="{ty(hi):.1f}" y2="{ty(hi):.1f}" stroke="var(--faint)" stroke-dasharray="3 4"/>'
                    f'<text x="{W-4}" y="{ty(hi)+11:.0f}" font-size="10" fill="var(--faint)" text-anchor="end" font-family="system-ui">{hi}&deg;</text>')
    if moon:
        o.append(f'<polyline points="{" ".join(f"{tx(t):.1f},{ty(moon(t)):.1f}" for t in ts)}" fill="none" stroke="var(--faint)" stroke-width="1" stroke-dasharray="2 3"/>')
    pts = []
    for t in ts:
        a, z = altaz(*OBJ[k], t)
        pts.append((tx(t), ty(a), a >= hz(z)))
    seg = []; cur = []; pv = None
    for p in pts:
        if pv is not None and p[2] != pv: seg.append((pv, cur)); cur = [cur[-1]]
        cur.append(p); pv = p[2]
    seg.append((pv, cur))
    for vis, s in seg:
        pp = ' '.join(f'{a:.1f},{b:.1f}' for a, b, _ in s)
        o.append(f'<polyline points="{pp}" fill="none" stroke="{COL[k]}" stroke-width="{2.2 if vis else 1.2}"{"" if vis else " stroke-dasharray=&quot;3 3&quot; opacity=&quot;.6&quot;"}/>')
    if now: o.append(f'<line x1="{tx(now):.1f}" x2="{tx(now):.1f}" y1="0" y2="{h}" stroke="var(--fg)" stroke-width="1.5"/>')
    o.append(f'<text x="4" y="{h-3}" font-size="10" fill="var(--faint)" font-family="system-ui">18:00</text><text x="{W-4}" y="{h-3}" font-size="10" fill="var(--faint)" text-anchor="end" font-family="system-ui">06:30</text>'
             f'<text x="{W-4}" y="{ty(lo)-3:.0f}" font-size="10" fill="var(--faint)" text-anchor="end" font-family="system-ui">{lo}&deg;</text></svg></div>')
    return ''.join(o).replace('&quot;', '"')

def object_card_hz():
    t = lib.picture(340, 150, 'california', seed=9, uid='fs', zoom=1.6)
    thumb = (f'<div class="thumb">{t}<div class="fr" style="left:96px;top:34px;width:150px;height:100px;transform:rotate(-14deg)"></div>'
             '<span class="cap2">your field 1.9&deg; &#215; 1.3&deg; &#183; the nebula fills a third</span></div>')
    head = '<div class="ihead"><b>Flaming Star Nebula</b><span class="why">IC 405 &#183; C 31</span></div>'
    kv = (f'<dl class="kv"><dt>Tonight</dt><dd>above 30&deg; to {hhmm(FLA[1])}</dd><dt>Horizon</dt><dd class="new">behind the trees until {hhmm(FLA[0])}</dd>'
          f'<dt>Fits</dt><dd>after 2 Rosette: {hhmm(ROS_END)} to {hhmm(FLA[1])}</dd></dl>')
    btn = '<div class="btnrow"><button>Add to the night</button><button>Frame it</button><span style="flex:1"></span><button class="ghost" style="width:36px;padding:0">&#8943;</button></div>'
    lk = '<div class="lkey new"><span><i style="background:var(--c3)"></i>seen</span><span><i style="background:#000;border-top:1px solid var(--muted)"></i>your horizon</span><span>dashed: hidden</span></div>'
    return card('Object', head + thumb + hz_curve('fla', 64) + lk + kv + btn, cls='grow insp')

def targets_hz(kind='ipadl'):
    key = ('<div class="lkey new" style="padding:2px 0 6px 2px"><span><i style="background:var(--muted);opacity:.85"></i>above 30&deg;</span>'
           '<span><i style="background:repeating-linear-gradient(90deg,var(--muted) 0 2px,transparent 2px 5px)"></i>behind your horizon</span>'
           '<span><i style="background:repeating-linear-gradient(135deg,transparent 0 3px,rgba(255,208,77,.7) 3px 6px)"></i>Moon near</span>'
           '<span style="margin-left:auto">your horizon: trees, roof &#183; <a class="link" style="color:var(--link)">Settings</a></span></div>')
    main = card('Tonight &#183; Wed 23 Dec', G['SEARCH'] + key + tonight_list(), extra='<span class="why">ranked for a 99 % Moon: narrowband first</span>' + G['seg_ls']('List'), cls='grow')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{main}</div><div class="col">{object_card_hz()}</div></div>'
    free = 30.0 - ROS_END
    tb = G['plan_pick'](f'<span class="sp" style="flex:1"></span><span class="quiet">2 targets &#183; {int(free)} h {int(round((free % 1) * 60)):02d} free before dawn</span>')
    return device('plan', tb, ws, RB, stat(), kind=kind, touch=(kind == 'ipadl'))

def strip2(now=None, h=58, cal=(18.92, 23.5), ros=(23.67, None), gaps=(), third=None):
    ros = (ros[0], ros[1] or ROS_END)
    bars = (f'<i style="left:{X(cal[0]):.1f}%;width:{X(cal[1])-X(cal[0]):.1f}%;background:var(--c1)">1 California</i>'
            f'<i style="left:{X(ros[0]):.1f}%;width:{X(ros[1])-X(ros[0]):.1f}%;background:var(--c2)">2 Rosette</i>')
    if third: bars += f'<i style="left:{X(third[0]):.1f}%;width:{X(third[1])-X(third[0]):.1f}%;background:var(--c3)">3</i>'
    g = ''.join(f'<span class="gap new" style="left:{X(a):.1f}%;width:{X(b)-X(a):.1f}%">{why}</span>' for a, b, why in gaps)
    nw = f'<div class="now" style="left:{X(now):.1f}%"></div>' if now else ''
    return (f'<div class="night" style="height:{h}px"><div class="bars">{bars}</div>{g}'
            f'<div class="flip" style="left:{X(22.68):.1f}%"></div><div class="flip" style="left:{X(1.2):.1f}%"></div>{nw}'
            f'<span class="lab" style="left:4px">18:00</span><span class="lab" style="left:{X(0):.1f}%">00:00</span><span class="lab" style="right:4px">06:30</span>'
            '<div class="moon" style="background:linear-gradient(90deg,transparent,rgba(255,255,255,.35) 8%,rgba(255,255,255,.35) 92%,transparent)"></div></div>')

def adv_line(s):
    return f'<details class="adv"><summary>Advanced <span>{s}</span></summary></details>'

def insp_ros_hz():
    t = TG['ros']
    head = f'<div class="ihead">{num(2)}<b>Rosette Nebula</b><span class="why">NGC 2244</span><span class="sp"></span><span class="menu" style="color:var(--faint);width:32px;text-align:center">&#8943;</span></div>'
    w = f'<div class="warnline new">Behind the roof from {hhmm(ROS_END)}: ends {int(round((ROS_END30-ROS_END)*60))} min before it is under 30&deg;. <button class="link">Horizon</button></div>'
    pre = f'<div class="btnrow" style="gap:8px"><span class="field" style="flex-direction:row;align-items:center;gap:8px">Exposures {inp("Preset: SII + OIII", sel=True)}</span></div>'
    when = (f'<div class="r3" style="grid-template-columns:1.25fr .75fr 1.15fr">{field("Start", "At a time", sel=True)}{field("At", "23:40")}{field("End", "When done", sel=True)}</div>')
    adv = adv_line('above 30&deg; and your horizon &#183; Moon &ge; 40&deg; &#183; centre')
    return head + hz_curve('ros', 60) + w + pre + block_rows(t, 'S') + block_editor(t, 'S') + when + adv

def night_hz(kind='ipadl'):
    TG['ros']['when'] = f'23:40 to {hhmm(ROS_END)}'
    w2 = f'Behind the roof from {hhmm(ROS_END)} (south-west, 36&deg;): it ends {int(round((ROS_END30-ROS_END)*60))} min early. <button class="link">Show</button>'
    body = (strip2(gaps=[(ROS_END, 30.0, 'roof &#183; free')]) + START_LINE.format(sel='') + tgt_card('cal') + tgt_card('ros', True, selblk='S', warn=w2).replace('class="warnline"', 'class="warnline new"')
            + '<button class="ghost" style="justify-content:flex-start;border-style:solid;color:var(--muted)">+ Add to the night (opens Targets)</button>'
            + END_LINE.format(sel='') + ALL_LINE.format(sel=''))
    nd = (f'<section class="card grow"><header><h3>Night</h3><span class="why">2 targets &#183; 7 h 55 of light &#183; 200 frames</span><span class="menu">&#8943;</span></header>'
          f'<div class="bd scroll" style="gap:8px">{body}</div></section>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{nd}</div><div class="col">{insp_card(insp_ros_hz())}</div></div>'
    return device('sequence', S['seq_toolbar'](), ws, RB, stat(), kind=kind, touch=(kind == 'ipadl'))

def runstates_hz():
    rows = [
        ('Waiting for the horizon (new): a target that is above its lowest altitude but behind the trees.',
         runbar('Waiting', '', f'3 Flaming Star Nebula is behind the trees until {hhmm(FLA[0])}', '2 Rosette is done. Tracking stopped, cooler on. Nothing to do.',
                '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>')),
        ('A target ends at the roof (new): the run bar says why before it happens, in its second line.',
         runbar('Running', 'run', '2 Rosette Nebula &#183; OIII 31 of 45', f'Ends {hhmm(ROS_END)}: goes behind the roof &#183; then End: park', '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', prog=69)),
        ('Waiting for the Moon to set (new, page 3): only with the Moon down.',
         runbar('Waiting', '', '3 Bode&#39;s Galaxy waits for the Moon to set (04:52)', 'Only with the Moon down. Tracking stopped, cooler on. Nothing to do.',
                '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>')),
    ]
    out = ''.join(f'<p class="cap" style="margin:12px 0 6px">{c}</p><div style="border:1px solid var(--line-soft);border-radius:10px;overflow:hidden">{r}</div>' for c, r in rows)
    return f'<div class="boardw" style="width:1180px">{out}</div>'

def p02():
    d1 = targets_hz()
    d2 = night_hz()
    d3 = targets_hz('lap')
    board = runstates_hz()
    notes = f"""<h2>The horizon shows where the decision is made, nowhere else</h2>
<p>The horizon is set once (page 1). Targets and Night never edit it; they draw its effect with <b>one new mark</b> and say it with <b>the stretch's name</b>, and each links to Settings.</p>
<ul><li><b>Targets, List:</b> a candidate's lane already shows the hours above your lowest altitude and the Moon hatch; the hours above 30&deg; that the ground hides get a <b>vertical-stripe mark</b> (a fence, not the Moon's diagonal), and the right column says it in words ("trees to 20:56", "roof at 03:08"). The ranking counts only the hours you can see, so the free time after Rosette ({hhmm(ROS_END)} to dawn) is real. A key line under the search explains the three marks and links to Settings.</li>
<li><b>The object card's curve</b> draws the ground <i>along the object's path</i> (the altitude of your horizon at the object's azimuth, hour by hour) as a black band under the curve: the curve is solid where seen, dashed behind the trees. Its facts say "behind the trees until {hhmm(FLA[0])}".</li>
<li><b>Night:</b> the strip ends Rosette at {hhmm(ROS_END)} and shows the gap after it as dashed, with the word <i>roof</i>; the target's card and Inspector say it in one amber line with a link; the target's Advanced line reads "above 30&deg; <b>and your horizon</b>". There is no switch per target: the horizon is the place's, a target that should ignore it lowers nothing (it cannot see through a roof).</li>
<li><b>Run bar:</b> a wait for the horizon is a <b>Waiting</b> state with its reason (the approved run language), and a target that will end at the roof says so in the second line before it happens (board under the frames).</li>
<li>Targets, <b>Sky</b> (not drawn): the map's ground is drawn from the same horizon, as Stellarium draws a landscape, and the time slider shows a target dropping behind it.</li></ul>
<p>The Check and the dry run read the horizon (the server judges it: <code>/api/plans/{{id}}/check</code>), so the strip, the lanes and the run agree. One estimator.</p>"""
    body = frames(('1. Targets, List: the trees hide Flaming Star until ' + hhmm(FLA[0]) + ', Jellyfish and Crab until later; the roof ends Rosette at ' + hhmm(ROS_END) + '.', d1),
                  ('2. Night: Rosette ends at the roof; the Inspector&#39;s curve shows the ground along its path.', d2),
                  ('3. Laptop 1440 x 900: the same Targets page.', d3)) + f'<div style="margin:0 22px 22px"><p class="cap" style="margin:10px 0 6px">4. The run bar, three new reasons (same states, same buttons):</p>{board}</div>'
    write('02-horizon-effect.html', 'What the horizon changes: Targets, Night and the run bar', body, notes, 3)
    shots.append(('02-horizon-effect#board', 0))

# ================================================================ Moon and altitude limits of a target (Night, Inspector, Advanced)
TG['m81'] = dict(n=3, name='Bode&#39;s Galaxy', id='M 81', col='var(--c3)', when='first: Sat 27 Dec', start='As soon as possible', at=None, end='When done',
                 blocks=[('L', 60, 120), ('R', 20, 120), ('G', 20, 120), ('B', 20, 120)], done={'L': 0, 'R': 0, 'G': 0, 'B': 0},
                 goal={'L': (4, '0 min'), 'R': (2, '0 min'), 'G': (2, '0 min'), 'B': (2, '0 min')}, window=(0.1, 0.99), now=0.3)

def moon_seg(choice):
    opts = ['Does not matter', 'Far enough', 'Only when down']
    return '<span class="seg small new" style="display:flex">' + ''.join(f'<button style="flex:1" class="{"on" if o == choice else ""}">{o}</button>' for o in opts) + '</span>'

def nights_chart():
    data = [('Tue', 23, 0), ('Wed', 24, 0), ('Thu', 25, .6), ('Fri', 26, 1.4), ('Sat', 27, 2.2), ('Sun', 28, 3.0), ('Mon', 29, 3.8)]
    cols = ''.join(f'<div><span>{h:.0f} h</span><b class="{"z" if h == 0 else ""}" style="height:{max(2, h/4*40):.0f}px"></b>{d}{" " + str(n)}</div>'
                   .replace(f'<span>{h:.0f} h</span>', f'<span>{(str(round(h,1)).rstrip("0").rstrip(".") + " h") if h else "&mdash;"}</span>') for d, n, h in data)
    return f'<div class="nights new">{cols}</div>'

def insp_m81():
    t = TG['m81']
    head = f'<div class="ihead">{num(3)}<b>Bode&#39;s Galaxy</b><span class="why">M 81</span><span class="sp"></span><span class="menu" style="color:var(--faint);width:32px;text-align:center">&#8943;</span></div>'
    moon_alt = lambda tt: 30 + 35 * math.sin((tt - 18) / 12.5 * math.pi)
    curve = hz_curve('m81', 56, hi=80, moon=moon_alt)
    w = '<div class="warnline new">Not tonight: the Moon is up all night (99 %). The first night with 2 h is Sat 27 Dec.</div>'
    pre = f'<div class="btnrow" style="gap:8px"><span class="field" style="flex-direction:row;align-items:center;gap:8px">Exposures {inp("Preset: LRGB", sel=True)}</span></div>'
    rows = ''.join(f'<div class="brow{" sel" if f == "L" else ""}"><span>{fl(f)}</span><span>{n} &#215; {s} s</span><span class="t">{S["hm"](n*s)}</span></div>' for f, n, s in t['blocks'][:2])
    rows += '<div class="why" style="padding-left:8px">+ G and B, 20 &#215; 120 s each</div>'
    adv = ('<details class="adv" open><summary>Advanced <span>above 30&deg;, under 80&deg; &#183; Moon down &#183; centre</span></summary>'
           '<div style="display:flex;flex-direction:column;gap:8px;margin-top:6px">'
           f'<div class="r2">{field("Lowest (&deg;)", "30")}{field("Highest (&deg;)", "80", new=True)}</div>'
           '<div class="why">and your horizon (Settings &gt; Site and clock)</div>'
           f'<div class="field">Moon{moon_seg("Only when down")}</div>'
           '<div class="why">Hours with the Moon down over the next nights, for this target (dark, above 30&deg; and your horizon):</div>'
           f'{nights_chart()}'
           f'{sw("Centre on the target after the Go to", True)}'
           f'<div class="r2">{field("Sky angle (CAA)", "&mdash;")}{sw("Autofocus at the start")}</div>'
           '</div></details>')
    return head + curve + w + pre + rows + adv

def insp_ros_moon():
    t = TG['ros']
    head = f'<div class="ihead">{num(2)}<b>Rosette Nebula</b><span class="why">NGC 2244</span><span class="sp"></span><span class="menu" style="color:var(--faint);width:32px;text-align:center">&#8943;</span></div>'
    moon_alt = lambda tt: 30 + 35 * math.sin((tt - 18) / 12.5 * math.pi)
    curve = hz_curve('ros', 56, moon=moon_alt, wait=(23.67, 24.33))
    w = '<div class="warnline">The Moon is closer than 40&deg; until 00:20: the target waits 40 min.</div>'
    adv = ('<details class="adv" open><summary>Advanced <span>above 30&deg; and your horizon &#183; Moon &ge; 40&deg; &#183; centre</span></summary>'
           '<div style="display:flex;flex-direction:column;gap:8px;margin-top:6px">'
           f'<div class="r2">{field("Lowest (&deg;)", "30")}{field("Highest (&deg;)", "&mdash;", new=True)}</div>'
           f'<div class="field">Moon{moon_seg("Far enough")}</div>'
           f'<div class="r2 new" style="align-items:end">{field("At least (&deg; away)", "40")}{field("At most lit (%)", "&mdash;")}</div>'
           '<div class="why">While the Moon is up it must be this far away and at most this lit; empty means any phase. A Moon that is down never counts. Tonight: 99 % lit, waits 40 min.</div>'
           f'{sw("Centre on the target after the Go to", True)}'
           f'<div class="r2">{field("Sky angle (CAA)", "&mdash;")}{sw("Autofocus at the start")}</div>'
           '</div></details>')
    pre = f'<div class="btnrow" style="gap:8px"><span class="field" style="flex-direction:row;align-items:center;gap:8px">Exposures {inp("Preset: SII + OIII", sel=True)}</span></div>'
    return head + curve + w + pre + adv

def night_moon(sel='m81'):
    TG['ros']['when'] = f'00:20 to {hhmm(ROS_END)}'
    m81card = tgt_card('m81', sel == 'm81').replace(badge('Planned', ''), badge('Not tonight', 'off'))
    m81card = m81card.replace('</div></div>', '</div><div class="warnline new" style="padding-left:32px">Only with the Moon down, and the Moon is up all night (99 %). First night with 2 h: Sat 27 Dec.</div></div>', 1) if False else m81card
    # the warn line under the card: added after the block rows
    m81card = m81card[:-6] + '<div class="warnline new" style="padding-left:32px">Not tonight: only with the Moon down, and it is up all night. First night with 2 h: Sat 27 Dec.</div></div>'
    w2 = 'The Moon is closer than 40&deg; until 00:20: the target waits 40 min. <button class="link">Show</button>' if sel == 'ros' else None
    body = (strip2(ros=(24.33, None), gaps=[(23.67, 24.33, 'Moon'), (ROS_END, 30.0, 'roof &#183; free')]) + START_LINE.format(sel='') + tgt_card('cal')
            + tgt_card('ros', sel == 'ros', selblk=None, warn=w2) + m81card
            + '<button class="ghost" style="justify-content:flex-start;border-style:solid;color:var(--muted)">+ Add to the night (opens Targets)</button>'
            + END_LINE.format(sel='') + ALL_LINE.format(sel=''))
    nd = (f'<section class="card grow"><header><h3>Night</h3><span class="why">3 targets, 2 tonight &#183; 7 h 15 of light</span><span class="menu">&#8943;</span></header>'
          f'<div class="bd scroll" style="gap:8px">{body}</div></section>')
    ins = insp_m81() if sel == 'm81' else insp_ros_moon()
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{nd}</div><div class="col">{insp_card(ins)}</div></div>'
    return device('sequence', S['seq_toolbar'](2), ws, RB, stat())

def p03():
    d1 = night_moon('m81'); d2 = night_moon('ros')
    notes = """<h2>A target's limits, in its Advanced fold on Night: one choice for the Moon</h2>
<p>The approved Advanced fold had <i>Lowest</i>, <i>Moon at least</i> and <i>Moon at most lit</i> as three loose fields. With <b>only when the Moon is down</b> added they would be four that contradict each other. Proposed: <b>one Moon choice with three answers</b>, the fields only under the answer that uses them.</p>
<ul><li><b>Does not matter</b> (no Moon rule). <b>Far enough</b>: at least N&deg; away and, optionally, at most N % lit, both judged <i>only while the Moon is up</i> (<code>moon_min_sep_deg</code>, <code>moon_max_illumination_pct</code>). <b>Only when down</b> (<code>moon_down_only</code>): for broadband (LRGB, galaxies). Each maps to the server's fields as they are; nothing new to store.</li>
<li><b>Highest (&deg;)</b> sits beside Lowest (<code>max_alt_deg</code>): for a camera that touches the tripod near the zenith, an alt-az mount, a balcony overhang. On the curve it is a second dashed line.</li>
<li><b>The effect is drawn, not explained</b>: the curve shows the Moon (dotted) and the ground; for <i>Only when down</i> a small chart of <b>the next seven nights</b> shows the dark hours with the Moon down for this target, so "not tonight, Saturday" is seen at a glance. The night strip shows a wait for the Moon as a dashed gap with the word <i>Moon</i>.</li>
<li>A target the rule leaves out tonight stays in the night with the badge <b>Not tonight</b> and one amber line; Check counts it in its warnings (2). Tomorrow the same plan may run it: nothing to edit.</li>
<li><b>All night is not used</b> for these: they depend on the target's filters (the owner's rule keeps per-target fields that differ by target in the target; All night holds rules that are the same for every target). How a new target gets its Moon rule is question 2 of the README.</li></ul>
<p>Controls in the fold: the approved 14 (Lowest, the two Moon fields, Centre, Sky angle, Autofocus at the start, Filters, Rounds, Offset, Bin, Then, Tries, Wait between, Note) plus Highest and the Moon choice: 16 with <i>Far enough</i> (the limit of rule 7), 14 with <i>Only when down</i>.</p>"""
    write('03-moon-altitude.html', 'Moon and altitude limits of a target: one Moon choice, Highest beside Lowest', frames(
        ('1. Night: 3 Bode&#39;s Galaxy (LRGB), Only when the Moon is down: not tonight, the next nights drawn.', d1),
        ('2. Night: 2 Rosette, Far enough: 40&deg; away, any phase; the wait for the Moon on the strip and the curve.', d2)), notes, 2)

# ================================================================ the star-size notice
def hfr_plot_grow(w=338, h=104):
    r = random.Random(8); hfr = []; st = []
    n = 100
    for i in range(n):
        t = 21.2 + i * (1.95 / n)
        base = 2.2 + (0 if t < 22.62 else (t - 22.62) * 2.3)
        v = base + r.gauss(0, .05); s = 1440 + r.gauss(0, 30)
        hfr.append(v); st.append(s)
    lo, hi = 1.6, 4.0
    yy = lambda v: h * .62 - (v - lo) / (hi - lo) * (h * .62 - 6)
    bars = ''.join(f'<rect x="{4+i*(w-8)/n:.1f}" y="{h-6-(s/1600)*(h*.32):.1f}" width="{(w-8)/n-1:.1f}" height="{(s/1600)*(h*.32):.1f}" fill="var(--line)"/>' for i, s in enumerate(st))
    tx = lambda t: 4 + (t - 21.2) / 1.95 * (w - 8)
    af = f'<path d="M{tx(22.52):.1f} 4V{h-4}" stroke="var(--info)" stroke-dasharray="2 3"/>'
    best = f'<line x1="4" x2="{w-4}" y1="{yy(2.2):.1f}" y2="{yy(2.2):.1f}" stroke="var(--faint)" stroke-dasharray="3 4"/><text x="{w-6}" y="{yy(2.2)+11:.1f}" fill="var(--faint)" font-size="10" text-anchor="end">best of this step 2.2</text>'
    thr = f'<line x1="4" x2="{w-4}" y1="{yy(3.08):.1f}" y2="{yy(3.08):.1f}" stroke="var(--warn)" stroke-dasharray="5 3"/><text x="6" y="{yy(3.08)-3:.1f}" fill="var(--warn)" font-size="10">+40 %</text>'
    cross = f'<path d="M{tx(23.02):.1f} 4V{h-4}" stroke="var(--warn)" stroke-width="1.5"/><text x="{tx(23.02)-4:.1f}" y="12" fill="var(--warn)" font-size="10" text-anchor="end">5 frames over</text>'
    return (f'<div class="plot new" style="height:{h}px"><svg viewBox="0 0 {w} {h}">{bars}{af}{best}{thr}{cross}'
            + S['series'](hfr, w, h * .62, lo, hi, 'stroke="var(--ok)" stroke-width="1.6"') + '</svg></div>')

def monitor_grow():
    pic = lib.picture(738, 500, 'california', seed=3, uid='mon', zoom=1.0)
    film = ''
    for i, n in enumerate(range(85, 98)):
        cls = 'now' if n == 97 else ''
        q = ' style="background:var(--warn)"' if n >= 93 else ''
        film += f'<div class="fr {cls}"><div class="th">{lib.picture(116, 80, "california", seed=3, uid=f"g{n}", nstars=50)}</div><div class="q"{q}></div>{n}</div>'
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    pic_card = (f'<section class="card grow"><header><h3>Live view</h3><div class="seg"><button class="on">Follows the run</button><button>Focus assist</button></div><span class="menu">&#8943;</span></header>'
                f'<div class="pic">{pic}'
                f'<div class="ov" style="left:10px;top:10px">{chip(num(1) + "<b>California Nebula</b>", "acc")}{chip(fl("Ha") + " 97 of 120 &#183; 120 s")}</div>'
                f'<div class="ov" style="right:10px;top:10px">{chip("&#9650; HFR 3.2 px &#183; +45 %", "warn new")}{chip("1 430 stars")}</div>'
                f'<div class="ov" style="left:10px;bottom:10px">{chip(ic("thermo", "s") + "&minus;0.3 &deg;C since autofocus")}{chip(ic("guide", "s") + "0.64&Prime;")}</div>'
                f'</div><div class="film"><span class="lab">Last frames</span>{film}</div></section>')
    sf = ('<section class="card grow new"><header><h3>Sky and focus</h3>' + badge('Look', 'warn') + '<span class="menu">&#8943;</span></header><div class="bd">'
          + hfr_plot_grow()
          + '<div class="meter-row"><div><div class="big"><b>3.2 px</b><span>HFR</span></div><div class="why">best of this step 2.2 &#183; +45 % for 5 frames</div></div></div>'
          + '<div class="warnline">Stars grew 45 % since 22:40. As many stars as before (1 430), the same temperature since the 22:31 autofocus, guiding steady (0.64&Prime;): not cloud, not the cold. Most likely dew on the lens, or the focus slipped.</div>'
          + '<div class="btnrow"><button>Autofocus after this frame</button><button class="ghost">Not now</button></div>'
          + '<div class="why">Nothing changes on its own. Autofocus after this frame finishes frame 97, runs the sweep (about 3 min) and goes on.</div></div></section>')
    tonight = ('<section class="card"><header><h3>Tonight</h3><span class="why" style="margin-right:8px">23:11</span></header><div class="bd">'
               + strip2(now=23.18, h=50) + f'<dl class="kv"><dt>Next</dt><dd>autofocus at 22:31 skipped? no: every 60 min, next 22:31 &rarr; done</dd></dl></div></section>')
    tonight = ('<section class="card"><header><h3>Tonight</h3><span class="why" style="margin-right:8px">23:11</span></header><div class="bd">'
               + strip2(now=23.18, h=50) + f'<dl class="kv"><dt>Next</dt><dd>2 Rosette at 23:40, S and O</dd><dt>Autofocus</dt><dd>every 60 min: next 23:31</dd></dl></div></section>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{pic_card}</div><div class="col">{tonight}{sf}</div></div>'
    rb = runbar('Running', 'run', '1 California Nebula &#183; Ha 97 of 120', 'Ends 23:30 &#183; next: 2 Rosette Nebula at 23:40',
                '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', prog=81)
    st = lib.statbar('Stars grew 45 % on 1 California (Ha) since 22:40: not cloud, most likely dew or focus. <button class="link">Show</button>', 'warn new')
    return device('monitor', '', ws, rb, st, top=S['topbar']('23:11', 23.18))

def night_allnight_stars():
    body = insp_allnight()
    rule = ('<div class="rule new"><span>Stars</span><div><div class="ln">' + sw('Tell me when they grow', True)
            + '</div><div class="ln">by' + inp('40', cls='mini') + '% for' + inp('5', cls='mini') + 'frames</div>'
            '<div class="why">Only a notice: the run goes on. Frames in a row, compared with the best frames of the same filter and target. Fewer stars at the same time (cloud) is said, not counted as focus.</div></div></div>')
    body = body.replace('<div class="rule"><span>Clouds</span>', rule + '<div class="rule"><span>Clouds</span>', 1)
    TG['ros']['when'] = '23:40 to 04:40'
    nd = S['night_doc']('all').replace('clouds: hold and alert', '<span class="new">tell me when stars grow 40 %</span> &#183; clouds: hold and alert')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{nd}</div><div class="col">{insp_card(body)}</div></div>'
    return device('sequence', S['seq_toolbar'](), ws, G['RB2'], stat())

def phone_grow():
    tabs = [('Glance', 'monitor'), ('Live', 'camera'), ('Run', 'sequence'), ('Alerts', 'alert'), ('More', 'chev')]
    def phone(dest, screen, rb, statline, top_extra=''):
        pb = ''.join(f'<a class="{"on" if n == dest else ""}">{ic(i)}<span>{n}</span></a>' for n, i in tabs)
        tb = ('<header class="top2" style="height:48px"><span class="logo"><i></i></span><span class="rig"><b>Askar V80</b><span>23:12 &#183; Moon 99 %</span></span><span class="grow"></span>'
              f'<span class="ico">{ic("help")}</span><span class="ico">{ic("gear")}</span></header>')
        return (f'<div class="dev phone touch" style="display:inline-grid;vertical-align:top;margin-right:18px">{tb}<div class="pscreen">{top_extra}{screen}</div>{rb}'
                f'<footer class="stat"><span>{statline}</span></footer><nav class="pbar" style="grid-template-columns:repeat(5,1fr)">{pb}</nav></div>')
    crb = S['runbar']('Running', 'run', 'California &#183; Ha 97/120', 'next: Rosette 23:40', '<button>Pause</button><button class="stopm">Stop motion</button>', prog=81)
    glance = (G['card']('Tonight', '<div class="ihead">' + badge('Running', 'run') + '<b style="font-size:14px">1 California, Ha 97 of 120</b></div>'
                        '<div class="warnline new">Stars grew 45 % since 22:40: not cloud; most likely dew or focus. The run goes on.</div>'
                        '<div class="why">Autofocus is started from the iPad or laptop (Monitor).</div>'
                        '<div class="btnrow fill"><button class="stopm">Stop motion</button><button>Pause</button></div>'
                        '<div class="btnrow fill"><button>Skip target</button><button>More</button></div>')
              + G['card']('The night', strip2(now=23.18, h=50) + '<dl class="kv"><dt>Now</dt><dd>' + num(1) + ' California, Ha 97 of 120</dd><dt>Then</dt><dd>' + num(2) + ' Rosette at 23:40</dd></dl>'))
    p1 = phone('Glance', glance, '', 'Alert sent 23:11')
    push = ('<div class="push new" style="margin:8px"><span class="lg"></span><div><b>SkyCtl &#183; Askar V80</b>Stars grew 45 % on California (Ha). Not cloud: most likely dew or focus. The run goes on.</div><span class="t">23:11</span></div>')
    alerts = G['card']('Alerts', '<div class="ihead">' + badge('Look', 'warn') + '<b>23:11 Stars grew 45 %</b></div><div class="why">1 California, Ha, frames 93 to 97. HFR 3.2 px against 2.2. Stars, temperature and guiding as before.</div>'
                       '<div class="ihead" style="margin-top:6px">' + badge('Done', 'ok') + '<b>22:41 Flip done</b></div><div class="why">Centred 0.6&prime; off; guiding again after 52 s.</div>')
    p2 = phone('Alerts', alerts, crb, 'Nothing needs you.', top_extra=push)
    return '<div style="padding:10px 22px">' + p1 + p2 + '</div>'

def p04():
    d1 = monitor_grow(); d3 = night_allnight_stars()
    ph = phone_grow()
    notes = """<h2>Stars grew: a notice, not an autofocus (owner, 2026-12-23)</h2>
<p>When the stars of the running step grow by more than the set amount for several frames in a row (<code>hfr_alert</code>, <code>hfr_rise_pct</code> 40 %, <code>hfr_rise_frames</code> 5), the box <b>says it, says the likely reason, and changes nothing</b>. It is a LOOK, not a Needs you: the run is fine and goes on, so <b>the run bar does not change</b> (one state, said once).</p>
<ul><li><b>Monitor</b> is where it is seen: the HFR chip on the picture turns amber with the rise ("HFR 3.2 px &#183; +45 %"); <b>Sky and focus</b> draws the best of the step as a dashed line, the threshold (+40 %) in amber and the moment it was crossed; the frames since are amber in the filmstrip; the card's badge says <b>Look</b>; one sentence gives the likely reason from what the box already measures (star count, the focuser's temperature since the last autofocus, guiding): "as many stars, same temperature, guiding steady: not cloud, not the cold; most likely dew or focus" (and when the temperature fell: "most likely focus").</li>
<li><b>Status bar</b> (the place for background news, design/deepsky.md): one amber line with Show, on every workspace, and a warn dot on Monitor in the rail when you are elsewhere. Logs gets the same line in The story with LOOK.</li>
<li><b>The action</b> is offered, never taken: <i>Autofocus after this frame</i> (plain button) and <i>Not now</i> (silences it until the next autofocus or the next target). This needs a one-shot server request: question 3.</li>
<li><b>Phone</b>: status only. A push alert through Settings &gt; Notifications (a new kind, "Stars grew", on by default when the rule is on), the line on Glance and in Alerts. No autofocus button on the phone.</li>
<li><b>Where it is set</b>: Night &gt; All night, one new rule line <b>Stars</b> (switch, by 40 % for 5 frames). The same for every target, so All night (the owner's rule). Off by default as the server keeps it; a new plan could start with it on (question 3).</li></ul>"""
    body = frames(('1. Monitor at 23:11: stars grew on California from frame 93; the run goes on.', d1),
                  ('2. Night &gt; All night: the new Stars line.', d3)) + f'<div style="margin:0 0 22px"><p class="cap" style="margin:10px 22px 6px">3. Phone: Glance with the line, and the push alert over Alerts.</p>{ph}</div>'
    write('04-star-size.html', 'Stars grew: the notice on Monitor, the status bar and the phone', body, notes, 2)
    shots.append(('04-star-size#phones', 0))

def p_index():
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in NAV[1:])
    body = ('<div class="boardw"><h1 style="font-size:20px;margin:0">Deep sky limits: the horizon, the Moon and altitude, the stars-grew notice (approved 2026-12-23)</h1>'
            '<p style="color:var(--muted);margin:0">iPad landscape 1180 x 820 and laptop 1440 x 900 in the approved language (visual 2026-12-22, sequencer and planning 2026-12-23); the phone shows status only. '
            'The site, the horizon and every time are invented. A dashed ember outline (button at the foot) marks what is new.</p>'
            f'<div class="map-index" style="grid-template-columns:repeat(2,1fr)">{cards}</div></div>')
    html = S['_page']('Deep sky limits proposal', body, '')
    open(os.path.join(HERE, 'index.html'), 'w').write(html)

for fn in (p01, p02, p03, p04, p_index):
    fn()
open(os.path.join(HERE, 'shots.txt'), 'w').write('\n'.join(f'{n} {k}' for n, k in shots))
print('written; Rosette behind the roof', hhmm(ROS_END), 'vs 30 deg', hhmm(ROS_END30), '; Flaming Star', hhmm(FLA[0]), hhmm(FLA[1]))
