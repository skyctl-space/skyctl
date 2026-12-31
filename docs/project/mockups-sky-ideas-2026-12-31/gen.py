# Sky ideas of 2026-12-31 (issues #1387 to #1391, skyview #87). Static mockups, not product code.
# Reuses the approved language: ../deep-sky/visual/lib.py (CSS, icons) and the planning helpers of ../deep-sky/planning/gen.py
# (Targets page, object card, sky map), executed up to its page calls. Run: python3 gen.py
import os, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
DS = os.path.join(HERE, '..', 'deep-sky')
PLAN = os.path.join(DS, 'planning', 'gen.py')
src = open(PLAN).read().split('for fn in (p01,')[0]
P = {'__file__': PLAN, '__name__': 'planlib'}
os.environ['SKYCTL_DS'] = DS
exec(compile(src, PLAN, 'exec'), P)
lib, S = P['lib'], P['S']
ic, badge, num = lib.ic, lib.badge, lib.num
card, device, plan_pick, stat, skymap = P['card'], P['device'], P['plan_pick'], S['stat'], S['skymap']
tonight_list, SEARCH, seg_ls, alt_curve, RB2 = P['tonight_list'], P['SEARCH'], P['seg_ls'], S['alt_curve'], P['RB2']

# ---------------------------------------------------------------- additions: layouts of existing parts, plus the sky tones of the strip
lib.EXT_CSS += r"""
/* ---- 2026-12-31 sky ideas ---- */
:root{--moon-lit:#d9d2c8;--moon-dark:#3a3532;--sky-day:#4a6386;--sky-civil:#33405e;--sky-naut:#222a44;--sky-astro:#141728;--sky-dark:#05050c;--moon-line:#ece6e0}
body.red{--moon-lit:#c00000;--moon-dark:#2a0000;--sky-day:#5c0000;--sky-civil:#3a0000;--sky-naut:#240000;--sky-astro:#140000;--sky-dark:#060000;--moon-line:#e00000}
body.red .redwash>svg{filter:grayscale(1)}
body.red .redwash::after{content:"";position:absolute;inset:0;background:#ff0000;mix-blend-mode:multiply;pointer-events:none}
.redwash{position:relative}
body.red .sph{border-color:var(--line)}
/* the sky strip: the time control of the map (one component with the night strip) */
.sks{display:grid;grid-template-columns:auto 1fr auto;gap:10px;align-items:center;background:var(--map-btn);border:1px solid var(--line);border-radius:12px;padding:6px 8px 4px 12px}
.sks .read{display:flex;flex-direction:column;line-height:1.15;white-space:nowrap;font-size:12px;color:var(--muted)}
.sks .read b{font-size:14px;color:var(--fg);font-variant-numeric:tabular-nums}
.sks .trk{position:relative;height:40px}
.sks .band{position:absolute;left:0;right:0;top:6px;height:26px;border-radius:5px;overflow:hidden}
.sks .band svg{position:absolute;inset:0;width:100%;height:100%}
.sks .hrs{position:absolute;left:0;right:0;top:32px;height:12px;font-size:10.5px;color:var(--faint)}
.sks .hrs span{position:absolute;transform:translateX(-50%);font-variant-numeric:tabular-nums}
.sks .ev{position:absolute;top:1px;width:7px;height:7px;margin-left:-3.5px;border-radius:50%;background:var(--muted);border:1px solid var(--bg)}
.sks .ev.moon{background:var(--moon-line)}
.sks .ev.mer{border-radius:1px;background:var(--fg)}
.sks .nowl{position:absolute;top:4px;height:30px;width:2px;margin-left:-1px;background:var(--fg)}
.sks .lens{position:absolute;top:2px;height:34px;width:18px;margin-left:-9px;border:2px solid var(--accent);border-radius:6px;background:rgba(242,101,42,.12)}
body.red .sks .lens{background:transparent}
.sks .tip{position:absolute;top:-22px;transform:translateX(-50%);font-size:11.5px;font-weight:700;background:var(--surface);border:1px solid var(--accent);border-radius:99px;padding:0 7px;white-space:nowrap;font-variant-numeric:tabular-nums}
.sks .side{display:flex;gap:6px;align-items:center}
.sks .side button{min-height:36px}
.sks button.dis{border-style:dashed;color:var(--disabled-fg)}
.legend{display:flex;gap:14px;flex-wrap:wrap;font-size:12px;color:var(--muted);margin:6px 0 0}
.legend i{display:inline-block;width:14px;height:10px;border-radius:2px;vertical-align:-1px;margin-right:5px}
.anat{background:var(--bg);border:1px solid var(--line-soft);border-radius:12px;padding:30px 22px 16px;width:1100px;position:relative}
.anat .callout{font-size:12px;color:var(--muted)}
/* where to look */
.wtl{display:grid;grid-template-columns:44px 1fr;gap:10px;align-items:center;border:1px solid var(--line-soft);border-radius:9px;padding:8px 10px;background:var(--bg)}
.wtl b{font-size:14px;display:block}
.wtl span{font-size:12px;color:var(--faint)}
.dial{width:44px;height:44px}
/* coming up */
.pop{position:absolute;z-index:20;background:var(--surface);border:1px solid var(--line);border-radius:12px;box-shadow:var(--shadow);padding:12px;display:grid;gap:12px}
.mon{display:grid;grid-template-columns:repeat(7,40px);gap:3px;font-size:12px}
.mon .h{color:var(--faint);text-align:center;font-size:11px}
.mon .d{height:40px;border-radius:7px;border:1px solid var(--line-soft);display:flex;flex-direction:column;align-items:center;justify-content:center;gap:1px;position:relative;font-variant-numeric:tabular-nums}
.mon .d.today{border-color:var(--accent)}
.mon .d.sel{background:#211814;border-color:var(--accent);border-width:2px}
body.red .mon .d.sel{background:var(--raised)}
.mon .d .ph{width:9px;height:9px;border-radius:50%;background:#3a3532;overflow:hidden;position:relative}
.mon .d .dot{position:absolute;right:4px;top:4px;width:6px;height:6px;border-radius:50%;background:var(--info)}
.cu{display:flex;flex-direction:column;gap:0}
.cu h4{margin:0 0 4px;font-size:13.5px}
.cu .row{display:grid;grid-template-columns:56px 26px 1fr auto;gap:8px;align-items:center;min-height:44px;border-bottom:1px solid var(--line-soft);font-size:13px;cursor:pointer}
.cu .row .dt{font-size:12px;color:var(--muted);line-height:1.2;font-variant-numeric:tabular-nums}
.cu .row .dt b{display:block;color:var(--fg);font-size:13px}
.cu .row .tx{min-width:0}.cu .row .tx b{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cu .row .tx span{font-size:12px;color:var(--faint)}
.cu .row .gl{width:24px;height:24px;display:grid;place-items:center;color:var(--muted)}
.cu .row.sel{outline:1px solid var(--accent);outline-offset:-1px;border-radius:8px;background:#211814}
body.red .cu .row.sel{background:var(--raised)}
/* solar phone (16 px base, phone first): the Sky sheet as built, drawn with the shared tokens */
.sph{width:390px;height:844px;border-radius:38px;border:1px solid #2c2725;overflow:hidden;background:var(--bg);display:grid;grid-template-rows:56px 1fr 30px;position:relative;box-shadow:0 20px 60px rgba(0,0,0,.7);font-size:16px}
.sph .hd{display:flex;align-items:center;gap:8px;padding:0 10px;border-bottom:1px solid var(--line-soft)}
.sph .hd b{font-size:17px}
.sph .hd .srch{flex:1;border:1px solid var(--control-line);border-radius:10px;height:40px;display:flex;align-items:center;gap:6px;padding:0 10px;color:var(--faint);font-size:15px}
.sph .hd .q{width:40px;height:40px;border:1px solid var(--control-line);border-radius:10px;display:grid;place-items:center;font-weight:700}
.sph .body{display:grid;min-height:0;position:relative}
.sph .map{border-radius:0}
.sph .ssheet{background:var(--surface);border-top:1px solid var(--line);border-radius:14px 14px 0 0;padding:6px 12px 10px;display:flex;flex-direction:column;gap:10px;min-height:0;overflow:hidden;box-shadow:0 -12px 30px rgba(0,0,0,.55)}
.sph .grab{width:40px;height:5px;border-radius:3px;background:var(--line);align-self:center}
.sph .tabs3{display:grid;grid-template-columns:repeat(3,1fr);border:1px solid var(--control-line);border-radius:10px;overflow:hidden;font-size:14.5px;font-weight:600}
.sph .tabs3 span{min-height:44px;display:grid;place-items:center;text-align:center;line-height:1.1}
.sph .tabs3 span+span{border-left:1px solid var(--line)}
.sph .tabs3 .on{background:var(--accent);color:var(--accent-ink)}
body.red .sph .tabs3 .on{background:transparent;color:var(--fg);box-shadow:inset 0 0 0 2px var(--fg)}
.sph .sb{display:flex;align-items:center;justify-content:space-between;padding:0 14px;border-top:1px solid var(--line-soft);font-size:12.5px;color:var(--muted)}
.sph .brow2{display:flex;flex-direction:column;gap:2px;padding:6px 0;border-bottom:1px solid var(--line-soft)}
.sph .brow2 b{font-size:17px}.sph .brow2 span{font-size:14px;color:var(--muted)}
.sph h4{margin:2px 0 0;font-size:15px}
.sph .hint{font-size:13.5px;color:var(--faint)}
.sph .cu .row{grid-template-columns:58px 26px 1fr;font-size:14.5px;min-height:52px}
.sph .cu .row .tx span{font-size:13px}
.sph .sks{border-radius:12px;grid-template-columns:1fr auto;padding-left:10px}
.sph .sks .read{display:none}
.sph .sks .read b{font-size:15px}
.sph .card2{border:1px solid var(--line-soft);border-radius:10px;padding:10px;background:var(--bg);display:flex;flex-direction:column;gap:8px}
.sph .facts{display:grid;grid-template-columns:auto 1fr;gap:4px 12px;font-size:14.5px;margin:0}
.sph .facts dt{color:var(--faint)}.sph .facts dd{margin:0}
.sph button{font-size:15px;min-height:44px}
.sph .wtl b{font-size:16px}.sph .wtl span{font-size:13.5px}
.ft{display:grid;grid-template-columns:24px 1fr auto;gap:8px;align-items:center;min-height:44px;border-bottom:1px solid var(--line-soft)}
.ft .fn{width:22px;height:22px;border-radius:50%;border:1.5px solid var(--fg);display:grid;place-items:center;font-size:12px;font-weight:800}
.ft b{font-size:15.5px}.ft span{font-size:13px;color:var(--faint);display:block}
.ft .rt{font-size:13px;color:var(--muted);text-align:right}
/* settings dialog (desktop), as built */
.setdlg{display:grid;grid-template-columns:260px 1fr;width:1180px;height:780px;background:var(--surface);border:1px solid var(--line);border-radius:14px;overflow:hidden}
.setlist{border-right:1px solid var(--line-soft);padding:10px 8px;display:flex;flex-direction:column;gap:2px;overflow:hidden}
.setlist .g{font-size:11px;font-weight:700;letter-spacing:.04em;color:var(--faint);margin:10px 8px 4px;text-transform:uppercase}
.setlist a{display:grid;grid-template-columns:24px 1fr;gap:8px;padding:6px 8px;border-radius:8px;color:var(--fg);text-decoration:none;font-size:13.5px;font-weight:600}
.setlist a span{display:block;font-weight:400;font-size:12px;color:var(--muted)}
.setlist a.on{background:var(--raised);box-shadow:inset 3px 0 var(--accent)}
.setpage{padding:16px 22px;display:flex;flex-direction:column;gap:14px;overflow:hidden}
.setpage h2{margin:0;font-size:18px}
.setpage h3{margin:0;font-size:14px}
.setpage .blk{display:flex;flex-direction:column;gap:8px;border-top:1px solid var(--line-soft);padding-top:12px}
.lvl{display:grid;grid-template-columns:repeat(5,1fr);gap:6px}
.lvl .o{border:1px solid var(--control-line);border-radius:9px;padding:8px 10px;display:flex;flex-direction:column;gap:3px;font-size:12px;color:var(--muted);min-height:96px}
.lvl .o b{font-size:13.5px;color:var(--fg)}
.lvl .o.on{border:2px solid var(--accent);background:#211814}
body.red .lvl .o.on{background:var(--raised);border-color:var(--fg)}
.lvl .o .bar5{display:flex;gap:2px;margin-top:auto}.lvl .o .bar5 i{flex:1;height:5px;border-radius:2px;background:var(--line)}
.lvl .o .bar5 i.f{background:var(--muted)}
.sph .lvl{grid-template-columns:1fr;gap:6px}
.sph .lvl .o{min-height:0;display:grid;grid-template-columns:1fr 60px;align-items:center;font-size:13.5px}
.sph .lvl .o b{font-size:15.5px}
"""

# ---------------------------------------------------------------- the model night (illustrative: 40 N, 23 Dec; not computed for any site)
def sun_alt(h):  # h: hours of local clock (may exceed 24)
    return 45 * math.cos((h - 12.8) / 24 * 2 * math.pi) - 18.4

def moon_alt(h, peak=0.6, amp=58, off=8):
    return amp * math.cos((h - 24 - peak) / 24.8 * 2 * math.pi) + off if h > 12 else amp * math.cos((h - peak) / 24.8 * 2 * math.pi) + off

KEYS = [(10, (74, 99, 134)), (0, (51, 64, 94)), (-6, (34, 42, 68)), (-12, (20, 23, 40)), (-18, (5, 5, 12))]
def sky_rgb(a):
    if a >= KEYS[0][0]: return KEYS[0][1]
    if a <= KEYS[-1][0]: return KEYS[-1][1]
    for (a1, c1), (a2, c2) in zip(KEYS, KEYS[1:]):
        if a2 <= a <= a1:
            f = (a1 - a) / (a1 - a2)
            return tuple(round(c1[i] + (c2[i] - c1[i]) * f) for i in range(3))

def hh(h):
    h = h % 24
    return f'{int(h):02d}:{int(round((h % 1) * 60)) % 60:02d}'

def strip_svg(h0, h1, moon=True, uid='s', sun_curve=False, W=1000, H=26, targets=()):
    """The band: the sky's colour for the Sun's altitude every 10 minutes; the Moon's (or on a Sun profile the Sun's) altitude as a line."""
    n = int((h1 - h0) * 6)
    stops = ''.join(f'<stop offset="{i / n:.4f}" stop-color="rgb{sky_rgb(sun_alt(h0 + i / 6))}"/>' for i in range(n + 1))
    out = [f'<svg viewBox="0 0 {W} {H}" preserveAspectRatio="none"><defs><linearGradient id="g{uid}">{stops}</linearGradient></defs><rect width="{W}" height="{H}" fill="url(#g{uid})"/>']
    for (a, b, col) in targets:
        x0, x1 = (a - h0) / (h1 - h0) * W, (b - h0) / (h1 - h0) * W
        out.append(f'<rect x="{x0:.0f}" y="{H-4}" width="{x1-x0:.0f}" height="4" fill="{col}"/>')
    f = sun_alt if sun_curve else moon_alt
    pts, seg = [], []
    for i in range(n * 2 + 1):
        t = h0 + i / 12
        a = f(t)
        x = (t - h0) / (h1 - h0) * W
        if a > 0:
            seg.append(f'{x:.1f},{H - 2 - (H - 6) * min(a, 70) / 70:.1f}')
        elif seg:
            pts.append(seg); seg = []
    if seg: pts.append(seg)
    col = '#ffd27a' if sun_curve else 'var(--moon-line)'
    for s in pts:
        out.append(f'<polyline points="{" ".join(s)}" fill="none" stroke="{col}" stroke-width="2" vector-effect="non-scaling-stroke" opacity=".9"/>')
    out.append('</svg>')
    return ''.join(out)

def pct(h, h0, h1):
    return (h - h0) / (h1 - h0) * 100

def sky_strip(h0, h1, at, now, events=(), labels=(), read=('Tonight', '23:40'), side='', uid='s', sun_curve=False, tip=True, targets=()):
    ev = ''.join(f'<span class="ev {k}" style="left:{pct(t, h0, h1):.2f}%" title="{nm}"></span>' for t, k, nm in events)
    hrs = ''.join(f'<span style="left:{pct(t, h0, h1):.2f}%">{l}</span>' for t, l in labels)
    nw = f'<span class="nowl" style="left:{pct(now, h0, h1):.2f}%"></span>' if now is not None and h0 <= now <= h1 else ''
    lens = (f'<span class="lens" style="left:{pct(at, h0, h1):.2f}%"></span>' + (f'<span class="tip" style="left:{pct(at, h0, h1):.2f}%">{hh(at)}</span>' if tip else '')) if at is not None else ''
    return (f'<div class="sks new" role="slider" aria-label="Time of the map"><div class="read"><span>{read[0]}</span><b>{read[1]}</b></div>'
            f'<div class="trk"><div class="band redwash">{strip_svg(h0, h1, uid=uid, sun_curve=sun_curve, targets=targets)}</div>{ev}{nw}{lens}<div class="hrs">{hrs}</div></div>'
            f'<div class="side">{side}</div></div>')

NIGHT_EVENTS = [(17.2, '', 'Sunset 17:12'), (18.87, '', 'Dark 18:52'), (6.52 + 24, '', 'Dark ends 06:31'), (17.67, 'moon', 'Moonrise 17:40'), (23.2, 'mer', 'Flaming Star Nebula highest, 23:12')]
NIGHT_LABELS = [(18, '18:00'), (21, '21:00'), (24, '00:00'), (27, '03:00'), (30, '06:00')]

def X2(h):  # the planning pages' axis, 18:00..06:30, in hours past noon
    return h if h >= 12 else h + 24

def write(name, title, body, notes):
    below = f'<section class="below"><h1>{title}</h1>{nav(name)}{notes}</section>'
    html = S['_page'](title, body, below).replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is new</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, name), 'w').write(html)

NAV = [('index.html', 'Index'), ('01-night-strip.html', '#1387 Night strip'), ('02-where-to-look.html', '#1388 Where to look'),
       ('03-coming-up.html', '#1389 Coming up'), ('04-moon-terminator.html', '#1390 Terminator'), ('05-sky-darkness.html', '#1391 Sky darkness'),
       ('06-detail-hint.html', 'skyview #87 Lower detail')]
def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def frames(*devs):
    return ''.join(f'<div style="margin:0 0 22px"><p class="cap" style="margin:10px 22px 6px">{c}</p>{d}</div>' for c, d in devs)

def row(*items, gap=26):
    return f'<div style="display:flex;gap:{gap}px;align-items:flex-start;flex-wrap:wrap">' + ''.join(f'<div><p class="cap" style="margin:10px 0 6px">{c}</p>{d}</div>' for c, d in items) + '</div>'

# ---------------------------------------------------------------- deep sky: the Targets page with the sky as the picture
def targets_sky(strip_html, extra_ov='', card_html=None, popover=''):
    m = skymap(720, 620, third=True, sel=0, picked=True)
    ov = ('<div class="ov" style="left:10px;top:10px;flex-direction:column;align-items:flex-start;gap:6px">'
          f'<span class="inp search" style="width:300px">{ic("search","s")}<span style="color:var(--faint)">Search the sky</span></span>'
          '<div class="btnrow" style="gap:6px"><span class="chip acc">Tonight&#39;s best</span><span class="chip">Fits the free time</span><span class="chip">Searched before</span><span class="chip">My lists</span></div></div>'
          '<div class="ov" style="right:10px;top:10px"><span class="seg small"><button>List</button><button class="on">Sky</button></span></div>'
          '<div class="ov" style="right:10px;bottom:88px;flex-direction:column"><span class="mapbtn">+</span><span class="mapbtn">&minus;</span><span class="mapbtn">&#8982;</span></div>'
          f'<div class="ov" style="left:10px;right:10px;bottom:10px;display:block">{strip_html}</div>{extra_ov}')
    main = f'<section class="card grow" style="overflow:hidden"><div class="map" style="border-radius:9px">{m}{ov}</div></section>'
    return f'<div class="ws" style="grid-template-columns:1fr 372px;position:relative"><div class="col">{main}</div><div class="col">{card_html or P["object_card"]()}</div>{popover}</div>'

DS_STRIP = lambda at=23.67, now=18.52, tip=True: sky_strip(16.95, 32.1, at, now, NIGHT_EVENTS, NIGHT_LABELS, read=('Tonight', hh(at)),
    side='<button>Now</button>', targets=((18.92, 23.5, 'var(--c1)'), (23.67, 28.67, 'var(--c2)')), tip=tip)

TOOLBAR = plan_pick('<span class="sp" style="flex:1"></span><span class="quiet">2 targets &#183; 1 h 15 free before dawn</span>')

# ---------------------------------------------------------------- solar phone
def phone(map_h, map_inner, sheet, status='Ready to record', title='Sky'):
    return (f'<div class="sph"><div class="hd"><span style="font-size:15px">&#8249; <b>Camera</b></span><b style="margin-left:6px">{title}</b>'
            f'<span class="srch">{ic("search","s")}Search the sky</span><span class="q">?</span></div>'
            f'<div class="body" style="grid-template-rows:{map_h}px minmax(0,1fr)"><div class="map">{map_inner}</div><div class="ssheet">{sheet}</div></div>'
            f'<div class="sb"><span>{status}</span><span>v0.32.0</span></div></div>')

def phone_map(w=390, h=360, strip='', chips='', seed=5):
    r = random.Random(seed)
    s = [f'<svg viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid slice"><rect width="{w}" height="{h}" fill="#070812"/>']
    for _ in range(260):
        x, y = r.random() * w, r.random() * h; m = r.random() ** 3
        s.append(f'<circle cx="{x:.0f}" cy="{y:.0f}" r="{.5+1.7*m:.1f}" fill="#fff" opacity="{.35+.6*m:.2f}"/>')
    s.append(f'<path d="M0 {h*.80} Q {w*.5} {h*.70} {w} {h*.82} L{w} {h} L0 {h}Z" fill="#0f0c0a"/>')
    s.append(f'<circle cx="{w*.66:.0f}" cy="{h*.30:.0f}" r="9" fill="#f2d9a6"/><text x="{w*.66+14:.0f}" y="{h*.30+4:.0f}" fill="#fff" font-size="13" font-weight="700" font-family="system-ui">Jupiter</text>')
    s.append(f'<circle cx="{w*.28:.0f}" cy="{h*.48:.0f}" r="12" fill="#ece6e0"/><text x="{w*.28+16:.0f}" y="{h*.48+4:.0f}" fill="#cdc5c0" font-size="13" font-family="system-ui">Moon</text></svg>')
    ov = ('<div class="ov" style="left:10px;top:10px"><span class="chip" style="min-height:40px;font-size:14px">&#9776; Layers</span></div>'
          '<div class="ov" style="right:10px;top:10px;flex-direction:column"><span class="chip">90&deg; wide</span><span class="mapbtn" style="width:44px;height:44px">+</span><span class="mapbtn" style="width:44px;height:44px">&minus;</span></div>')
    return ''.join(s) + ov + chips + (f'<div class="ov" style="left:8px;right:8px;bottom:8px;display:block">{strip}</div>' if strip else '')

PH_LABELS = [(15, '15:00'), (18, '18:00'), (21, '21:00'), (24, '00:00'), (27, '03:00'), (30, '06:00'), (33, '09:00')]
PH_LABELS_S = [(18, '18:00'), (24, '00:00'), (30, '06:00')]

def phone_strip(at, now, read, uid, sun=False, side='<button class="dis">Now</button>'):
    if sun:
        ev = [(7.85, '', 'Sunrise 07:51'), (12.8, 'mer', 'Sun highest 12:48, 26°'), (17.2, '', 'Sunset 17:12')]
        return sky_strip(0, 24, at, now, ev, [(6, '06:00'), (12, '12:00'), (18, '18:00')], read=read, side=side, uid=uid, sun_curve=True)
    ev = [(17.2, '', 'Sunset 17:12'), (18.87, '', 'Dark 18:52'), (30.52, '', 'Dark ends 06:31'), (17.67, 'moon', 'Moonrise'), (24.4, 'mer', 'Jupiter highest 00:24')]
    return sky_strip(12, 36, at, now, ev, PH_LABELS_S, read=read, side=side, uid=uid)

# ================================================================ 01 night strip (#1387)
def p01():
    d1 = device('plan', TOOLBAR, targets_sky(DS_STRIP()), RB2, stat())
    # anatomy
    an_events = NIGHT_EVENTS
    big = sky_strip(16.95, 32.1, 23.67, 18.52, an_events, NIGHT_LABELS, read=('Tonight', '23:40'), side='<button>Now</button>', uid='an', targets=((18.92, 23.5, 'var(--c1)'), (23.67, 28.67, 'var(--c2)')))
    leg = ('<div class="legend"><span><i style="background:var(--sky-day)"></i>Day</span><span><i style="background:var(--sky-civil)"></i>Civil twilight</span>'
           '<span><i style="background:var(--sky-naut)"></i>Nautical</span><span><i style="background:var(--sky-astro)"></i>Astronomical</span><span><i style="background:var(--sky-dark);border:1px solid var(--line)"></i>Dark</span>'
           '<span><i style="background:transparent;border-top:2px solid var(--moon-line);height:0;width:16px"></i>Moon&#39;s altitude</span><span><i style="background:var(--fg);width:2px"></i>Now</span>'
           '<span><i style="border:2px solid var(--accent);width:10px;height:12px;background:transparent"></i>The map&#39;s time (drag, or arrows)</span>'
           '<span><i style="background:var(--c1);height:4px"></i>The night&#39;s targets (deep sky)</span></div>')
    anat = f'<div class="anat"><div style="position:relative">{big}</div>{leg}</div>'
    sun_day = sky_strip(0, 24, 11.5, 11.5, [(7.85, '', 'Sunrise'), (12.8, 'mer', 'Sun highest'), (17.2, '', 'Sunset')], [(0, '00:00'), (6, '06:00'), (12, '12:00'), (18, '18:00'), (24, '24:00')],
                        read=('Today', 'Now'), side='<button>&#8249;</button><button>&#8250;</button><button class="dis">Now</button>', uid='sd', sun_curve=True, tip=False)
    plan_strip = S['strip'](now=18.52)
    anat2 = (f'<div class="anat" style="display:flex;flex-direction:column;gap:18px"><div><p class="callout">Sun profiles: midnight to midnight, the Sun&#39;s altitude as the line (the Sun is the target), the day steps with &#8249; &#8250;.</p>{sun_day}</div>'
             f'<div><p class="callout">For comparison, the approved night strip of Monitor and Night (built: <code>NightStrip</code>). The new strip is the same component with the sky tones in place of the flat gradient and a handle; the bars stay.</p><div style="width:700px">{plan_strip}</div></div></div>')
    # phone: Moon profile, evening
    sheet = ('<div class="grab"></div><div class="tabs3"><span class="on">&#10003; Solar system</span><span>Searched before</span><span>My lists</span></div>'
             '<div class="brow2"><b>Moon</b><span>Up &#183; 62&deg; &#183; south-east &#183; 61 % lit, growing</span></div>'
             '<div class="brow2"><b>Jupiter</b><span>Up &#183; 31&deg; &#183; east &#183; highest 00:24</span></div>'
             '<div class="brow2"><b>Saturn</b><span>Up &#183; 22&deg; &#183; south-west &#183; sets 22:05</span></div>')
    ph1 = phone(400, phone_map(390, 400, phone_strip(21.67, 19.0, ('Tonight', '21:40'), 'p1', side='<button>Now</button>')), sheet, status='Ready to record')
    ph2 = phone(400, phone_map(390, 400, phone_strip(11.5, 11.5, ('Today', 'Now'), 'p2', sun=True, side='<button>&#8249;</button><button>&#8250;</button>')), sheet.replace('Moon</b>', 'Sun</b><span>Up &#183; 24&deg; &#183; south &#183; sets 17:12</span></div><div class="brow2"><b>Moon</b>', 1), status='Ready to record')
    body = frames(('1. Deep sky, Targets, Sky (iPad 1180 x 820): the time slider becomes the night strip, on the same axis as the List and Night (18:00 to 06:30 here). The handle is the map&#39;s time; the white line is now; the bars at the foot are the night&#39;s targets in their colours; the dots on top are sunset, dark, Moonrise, the selected object&#39;s highest point.', d1),
                  ('2. The strip, enlarged (anatomy). Hover or a long press on a dot names it; a tap on a dot moves the map there.', anat),
                  ('3. The two other shapes of the same component.', anat2))
    body += row(('4. Phone, Moon or planet profile: noon to noon, Moonrise to Moonset as the line.', ph1), ('5. Phone, Sun profile: the day, with the Sun&#39;s altitude.', ph2))
    notes = """<h2>Proposal</h2><p>One component, <b>the sky strip</b>: the night strip (<code>NightStrip</code>, approved 2026-12-22) gains the sky's tones (five tones by the Sun's altitude, blended every 10 minutes), the Moon's altitude as a line, event dots and a handle, and becomes the map's time control everywhere the map has one (deep-sky Targets Sky, the solar Sky sheet). The data is <code>GET /api/sky/night</code>; the Moon's curve needs its altitude every 10 minutes added to that answer (small, server). Red theme: the band is drawn in red luminance only (the map's multiply), the handle is a 2 px outline: see the red shots.</p>
<ul><li>Keyboard: <kbd>&larr;</kbd> <kbd>&rarr;</kbd> 10 minutes, with <kbd>Shift</kbd> one hour, <kbd>Home</kbd> / <kbd>End</kbd> dusk and dawn, <kbd>PageUp</kbd> / <kbd>PageDown</kbd> the night before and after (where the strip owns its date). <code>role="slider"</code> with the time as <code>aria-valuetext</code>.</li>
<li>Deep sky: the strip shows the night of the toolbar's night picker (one control for the date, none on the strip). The Sky sheet: &#8249; &#8250; step a day, replacing the three-day scrub.</li>
<li>Nothing moves the mount; <b>Now</b> is greyed (dashed) at the present time, as today.</li></ul>"""
    write('01-night-strip.html', '#1387 The sky map&#39;s time as a night strip in the sky&#39;s colours', body, notes)

# ================================================================ 02 where to look (#1388)
def dial(az, alt, size=44):
    c = size / 2
    a = math.radians(az)
    x, y = c + (c - 9) * math.sin(a), c - (c - 9) * math.cos(a)
    ticks = ''.join(f'<line x1="{c + (c-3)*math.sin(math.radians(k)):.1f}" y1="{c - (c-3)*math.cos(math.radians(k)):.1f}" x2="{c + (c-6)*math.sin(math.radians(k)):.1f}" y2="{c - (c-6)*math.cos(math.radians(k)):.1f}" stroke="var(--faint)" stroke-width="1"/>' for k in range(0, 360, 45))
    return (f'<svg class="dial" viewBox="0 0 {size} {size}" aria-hidden="true"><circle cx="{c}" cy="{c}" r="{c-2}" fill="none" stroke="var(--line)" stroke-width="1.2"/>{ticks}'
            f'<text x="{c}" y="9" text-anchor="middle" font-size="8" font-weight="700" fill="var(--muted)" font-family="system-ui">N</text>'
            f'<line x1="{c}" y1="{c}" x2="{x:.1f}" y2="{y:.1f}" stroke="var(--fg)" stroke-width="2.2" stroke-linecap="round"/><circle cx="{x:.1f}" cy="{y:.1f}" r="3.2" fill="var(--fg)"/>'
            f'<circle cx="{c}" cy="{c}" r="2" fill="var(--fg)"/></svg>')

def wtl(az, alt, sentence, sub, cls='new'):
    return f'<div class="wtl {cls}">{dial(az, alt)}<div><b>{sentence}</b><span>{sub}</span></div></div>'

def p02():
    t = lib.picture(340, 150, 'california', seed=9, uid='fs', zoom=1.6)
    thumb = (f'<div class="thumb">{t}<div class="fr" style="left:96px;top:34px;width:150px;height:100px;transform:rotate(-14deg)"></div>'
             '<span class="cap2">your field 1.9&deg; &#215; 1.3&deg; &#183; the nebula fills a third</span></div>')
    head = '<div class="ihead"><b>Flaming Star Nebula</b><span class="why">IC 405 &#183; C 31</span></div>'
    look = wtl(118, 34, 'East-south-east, about three fists up', 'Now, 18:31 &#183; azimuth 118&deg;, altitude 34&deg;')
    curve = alt_curve('var(--c3)', (0.06, 0.93), h=52, moon=.62)
    kv = ('<dl class="kv"><dt>Tonight</dt><dd>above 30&deg; 18:40 to 05:40</dd><dt>Moon</dt><dd>31&deg; away at 02:00, 99 % lit: Ha is fine</dd>'
          '<dt>Fits</dt><dd>after 2 Rosette: 04:40 to 05:55</dd></dl>')
    btn = '<div class="btnrow"><button>Add to the night</button><button>Frame it</button><span style="flex:1"></span><button class="ghost" style="width:36px;padding:0">&#8943;</button></div>'
    c1 = card('Object', head + thumb + look + curve + kv + btn, cls='grow insp')
    d1 = device('plan', TOOLBAR, targets_sky(DS_STRIP(18.52, 18.52, tip=False).replace('<b>18:31</b>', '<b>Now</b>'), card_html=c1), RB2, stat())
    # map time moved: the sentence follows the map's time
    look2 = wtl(181, 64, 'South, about six fists up', 'At 23:40 on the map&#39;s time &#183; azimuth 181&deg;, altitude 64&deg;')
    c2 = card('Object', head + thumb + look2 + curve + kv + btn, cls='grow insp')
    d2 = device('plan', TOOLBAR, targets_sky(DS_STRIP(23.67, 18.52), card_html=c2), RB2, stat())
    # phone object card (solar sheet)
    sheet = ('<div class="grab"></div><div style="display:flex;justify-content:space-between;align-items:flex-start"><div><b style="font-size:19px">Jupiter</b>'
             '<div class="hint">Planet &#183; Gemini &#183; mag &minus;2.7 &#183; 46.8&Prime;</div></div><span class="q" style="border:1px solid var(--control-line);border-radius:10px;width:40px;height:40px;display:grid;place-items:center">&#215;</span></div>'
             + wtl(95, 21, 'East, about two fists up', 'Now &#183; azimuth 95&deg;, altitude 21&deg;') +
             '<dl class="facts"><dt>Highest</dt><dd>66&deg; at 00:24</dd><dt>Sets</dt><dd>07:58</dd><dt>Moon</dt><dd>38&deg; away</dd></dl>'
             '<button class="pri" style="margin-top:auto">Go to Jupiter&#8230;</button>')
    ph = phone(330, phone_map(390, 330), sheet)
    low = wtl(300, 4, 'West-north-west, low: under one fist', 'Now &#183; azimuth 300&deg;, altitude 4&deg; &#183; trees and roofs may hide it')
    high = wtl(10, 84, 'Nearly overhead', 'Now &#183; altitude 84&deg;: look straight up')
    down = '<div class="wtl new"><svg class="dial" viewBox="0 0 44 44"><circle cx="22" cy="22" r="20" fill="none" stroke="var(--line)" stroke-dasharray="3 3"/></svg><div><b>Below the horizon</b><span>Rises 21:14 in the east-north-east</span></div></div>'
    cases = f'<div class="anat" style="width:520px;display:flex;flex-direction:column;gap:8px;padding:16px">{low}{high}{down}</div>'
    body = frames(('1. Deep sky, Targets: the object card says where to look in words, with a dial (north up, the arrow is the direction). It follows the clock: "Now, 18:31".', d1),
                  ('2. The map&#39;s time moved to 23:40 on the strip: the sentence says so and follows it.', d2))
    body += row(('3. Phone, the Sky sheet&#39;s card (solar and planetary).', ph), ('4. The edge cases: low, overhead, down.', cases))
    notes = """<h2>Proposal</h2><p>One line on the object card, right under the picture (deep sky) or the name (Sky sheet): a 44 px dial (north up, an arrow for the direction, no text but N) and one sentence, <b>direction to 16 points, height in fists</b> (one fist at arm's length is about 10 degrees), with the numbers under it. It replaces the compass word that the card's verdict line already carries (<code>sky.dir.*</code>, 8 points today). Tonight's rows keep their numbers; the dial does not go into lists (it would be noise in 20 rows).</p>
<ul><li>i18n (ADR 0053): one key per height band with <code>{direction}</code>: <code>sky.look.fists_one</code>/<code>_other</code> with <code>count</code>, <code>sky.look.low</code>, <code>sky.look.overhead</code>, <code>sky.look.down</code>; the 16 directions are keys. No sentence from pieces.</li>
<li>Bands: under 5&deg; "low: under one fist" plus the trees note; 5 to 80&deg; round(alt/10) fists (minimum one); over 80&deg; "nearly overhead". Below the horizon: the rise time and its direction.</li>
<li>The time is the map's time when the strip is moved (otherwise now), and the line says which. Nothing moves the mount; the site and time are the ones already known.</li></ul>"""
    write('02-where-to-look.html', '#1388 Where to look, in words', body, notes)

# ================================================================ 03 coming up (#1389)
EVENTS = [  # day label, weekday, glyph, title, sub, kind
    ('3 Jan', 'Sun', '&#9732;', 'Quadrantids peak', 'Meteors, up to 80 an hour before dawn &#183; Moon 62 %, rises 23:50', 'shower'),
    ('7 Jan', 'Thu', '&#9679;', 'New Moon', 'Darkest nights 4 to 11 Jan', 'moon'),
    ('12 Jan', 'Tue', '&#9675;', 'Moon near Saturn', '2&deg; apart at 18:40, south-west, low', 'conj'),
    ('15 Jan', 'Fri', '&#9686;', 'First quarter', 'The terminator crosses the middle of the Moon', 'moon'),
    ('22 Jan', 'Fri', '&#9675;', 'Full Moon', 'Narrowband only for deep sky', 'moon'),
    ('10 Feb', 'Wed', '&#9737;', 'Jupiter at opposition', 'Up all night, 46.9&Prime;, its biggest of the year', 'opp'),
    ('17 Feb', 'Wed', '&#9681;', 'Annular solar eclipse', 'Not visible from your site &#183; see Eclipses', 'ecl'),
    ('19 Feb', 'Fri', '&#9737;', 'Mars at opposition', '13.8&Prime; &#183; best 19 Jan to 20 Mar', 'opp'),
]
def cu_rows(sel=None, n=8, skip=(), chev=True):
    out = ''
    for i, (d, wd, g, tt, sub, k) in enumerate(EVENTS[:n]):
        if k in skip: continue
        dis = ' style="opacity:.62"' if k == 'ecl' else ''
        out += f'<div class="row{" sel" if i == sel else ""}"{dis}><span class="dt"><b>{d}</b>{wd}</span><span class="gl">{g}</span><span class="tx"><b>{tt}</b><span>{sub}</span></span>' + ('<span class="why">&#8250;</span>' if chev else '') + '</div>'
    return out

def month():
    hd = ''.join(f'<span class="h">{x}</span>' for x in ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'])
    cells = ''
    # Dec 2026 starts Tuesday 1; show 28 Dec .. 31 Jan
    days = [(28, 'Dec'), (29, 'Dec'), (30, 'Dec'), (31, 'Dec')] + [(k, 'Jan') for k in range(1, 32)]
    for d, m in days:
        cls = ' today' if (d, m) == (31, 'Dec') else ''
        cls += ' sel' if (d, m) == (12, 'Jan') else ''
        dot = '<span class="dot"></span>' if m == 'Jan' and d in (3, 7, 12, 15, 22) else ''
        lit = abs(((d + (0 if m == 'Jan' else -31)) - 7) % 29.5 - 14.75) / 14.75  # 0 full .. 1 new (illustrative)
        shade = f'<span class="ph" style="background:linear-gradient(90deg,var(--moon-lit) {int((1-lit)*100)}%,var(--moon-dark) 0)"></span>'
        cells += f'<span class="d{cls}" style="{"color:var(--faint)" if m == "Dec" else ""}">{d}{shade}{dot}</span>'
    return f'<div><div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px"><button class="ghost">&#8249;</button><b>January 2027</b><button class="ghost">&#8250;</button></div><div class="mon">{hd}{cells}</div></div>'

def p03():
    pop = (f'<div class="pop new" style="left:236px;top:-2px;width:740px;grid-template-columns:300px 1fr">{month()}'
           f'<div class="cu"><h4>Coming up</h4><span class="why" style="margin-bottom:4px">The next eight weeks from your site. Tap one to plan that night.</span>{cu_rows(sel=2)}</div></div>')
    tb = plan_pick('<span class="sp" style="flex:1"></span><span class="quiet">2 targets &#183; 1 h 15 free before dawn</span>').replace('Tonight, Wed 23 Dec', 'Night: Tue 12 Jan')
    ws = targets_sky(sky_strip(16.95, 32.1, 18.67, None, [(17.2, '', 'Sunset'), (18.67, 'mer', 'Moon near Saturn 18:40'), (18.87, '', 'Dark')], NIGHT_LABELS, read=('Tue 12 Jan', '18:40'), side='<button>Tonight</button>', uid='cu'))
    d1 = device('plan', tb, f'<div style="position:relative;display:grid;min-height:0">{pop}{ws}</div>', RB2, stat())
    # after the tap: the night is 12 Jan, the map at 18:40 looking south-west
    chip = '<div class="ov" style="left:50%;top:96px;transform:translateX(-50%)"><span class="chip acc new">Tue 12 Jan, 18:40 &#183; Moon near Saturn &#183; <b>Back to tonight</b></span></div>'
    d2 = device('plan', tb, targets_sky(sky_strip(16.95, 32.1, 18.67, None, [(17.2, '', 'Sunset'), (18.67, 'mer', 'Moon near Saturn 18:40'), (18.87, '', 'Dark')], NIGHT_LABELS, read=('Tue 12 Jan', '18:40'), side='<button>Tonight</button>', uid='cu2'), extra_ov=chip), RB2, stat())
    # phone: planet profile, Solar system tab with Coming up under the bodies
    sheet = ('<div class="grab"></div><div class="tabs3"><span class="on">&#10003; Solar system</span><span>Searched before</span><span>My lists</span></div>'
             '<div class="brow2"><b>Jupiter</b><span>Up &#183; 31&deg; &#183; east &#183; highest 00:24</span></div>'
             '<div class="brow2"><b>Saturn</b><span>Up &#183; 22&deg; &#183; south-west &#183; sets 22:05</span></div>'
             '<div class="cu new"><h4>Coming up</h4>' + cu_rows(n=8, skip=('shower', 'ecl'), chev=False) + '</div>')
    ph1 = phone(300, phone_map(390, 300), sheet)
    chip2 = '<div class="ov" style="left:10px;right:70px;top:62px"><span class="chip acc new" style="font-size:13.5px;min-height:36px">10 Feb &#183; Jupiter at opposition &#183; <b>Back</b></span></div>'
    ph2 = phone(420, phone_map(390, 420, phone_strip(24.4, None, ('Wed 10 Feb', '00:24'), 'cu3', side='<button>Now</button>'), chips=chip2),
                '<div class="grab"></div><div><b style="font-size:19px">Jupiter</b><div class="hint">Planet &#183; Cancer &#183; mag &minus;2.7 &#183; 46.9&Prime;</div></div>'
                '<dl class="facts"><dt>On 10 Feb</dt><dd>opposite the Sun: up all night</dd><dt>Highest</dt><dd>71&deg; at 00:24</dd></dl><button class="pri" style="margin-top:auto" disabled>Go to Jupiter&#8230;</button><span class="hint">Go to is for now: the map shows 10 Feb.</span>')
    body = frames(('1. Deep sky, Targets: the night picker opens the month (as built: Moon per evening) with <b>Coming up</b> beside it; a dot marks a day with an event. One tap on a row sets the night and the map&#39;s time.', d1),
                  ('2. After the tap: Targets ranks for 12 Jan, the strip shows that night with the event&#39;s dot, a chip says what is shown and goes back.', d2))
    body += row(('3. Phone, planet profile: Coming up under the bodies in the Solar system tab (the profile filters: no meteor showers here).', ph1), ('4. After a tap: the map at that date and time; Go to stays for now, greyed with its reason.', ph2))
    notes = """<h2>Proposal</h2><p><b>Coming up</b> is a list of the next eight weeks of sky events, computed on the computer from the ephemeris it has (offline). It lives in two places that already deal with dates: deep sky's <b>night picker</b> (beside the month, which already shows the Moon per evening) and the Sky sheet's <b>Solar system</b> tab (under the bodies). A row sets the night (deep sky) or the map's date and time (Sky sheet); a chip on the map says what is shown and goes back. Nothing moves the mount.</p>
<ul><li>Events (first release): Moon phases (the four), Moon within 3&deg; of a bright planet, two planets within 1&deg;, oppositions (Mars to Neptune), greatest elongations of Mercury and Venus, the peaks of eight major meteor showers (a static table), lunar and solar eclipses (dates only, each with a link to the eclipse work of #141; not duplicated).</li>
<li>The profile orders and filters, never hides the list: planets first on the planet profile, phases and the terminator on the Moon, eclipses first on the Sun, new Moons and the dark windows on deep sky. An event not visible from the site is shown dimmed with the reason.</li>
<li>Route: <code>GET /api/sky/events?from=&amp;days=</code> (read), keys and parameters per event (ADR 0053), cached per night like Tonight.</li></ul>"""
    write('03-coming-up.html', '#1389 Coming up in the sky', body, notes)

# ================================================================ 04 Moon terminator (#1390)
FEATS = [('Rupes Recta', 'The Straight Wall: its shadow is a dark line today only', 'best now', 'scarp, 110 km'),
         ('Plato', 'Dark floor, the Alps beside it', 'lit 1 day', 'crater, 101 km'),
         ('Alphonsus', 'Central peak and floor rilles', 'lit 1 day', 'crater, 119 km'),
         ('Arzachel', 'Terraced walls, central peak', 'lit 1 day', 'crater, 97 km'),
         ('Archimedes', 'Flat floor in the Imbrium plain', 'lit 2 days', 'crater, 81 km'),
         ('Clavius', 'Rises tomorrow evening', 'tomorrow', 'crater, 231 km')]
def moon_disc(size=150, term_lon=-8, marks=True):
    c = size / 2; r = c - 4
    # waxing: lit to the east (right as seen, north up); terminator ellipse at lon term_lon
    k = math.sin(math.radians(term_lon))
    path = f'M{c} {c-r} A{r} {r} 0 0 1 {c} {c+r} A{abs(k*r):.1f} {r} 0 0 {0 if k > 0 else 1} {c} {c-r}Z'
    s = [f'<span class="redwash" style="display:inline-block;flex:none;width:{size}px;height:{size}px"><svg viewBox="0 0 {size} {size}" width="{size}" height="{size}" aria-hidden="true"><circle cx="{c}" cy="{c}" r="{r}" fill="#24201e"/><path d="{path}" fill="#d9d2c8"/>']
    # the terminator band
    s.append(f'<ellipse cx="{c + k*r:.1f}" cy="{c}" rx="5" ry="{r-2}" fill="none" stroke="var(--accent)" stroke-width="1" stroke-dasharray="3 3" opacity=".9"/>')
    if marks:
        spots = [(-7.8, -22), (-9.4, 51.6), (-2.8, -13.4), (-1.9, -18.2), (-4, 29.7), (-14.4, -58.4)]
        for i, (lon, lat) in enumerate(spots):
            x = c + r * math.cos(math.radians(lat)) * math.sin(math.radians(lon)); y = c - r * math.sin(math.radians(lat))
            s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="6" fill="#0e0c0b" stroke="#fff" stroke-width="1.2"/><text x="{x:.1f}" y="{y+3.5:.1f}" text-anchor="middle" font-size="8.5" font-weight="800" fill="#fff" font-family="system-ui">{i+1}</text>')
    s.append('</svg></span>')
    return ''.join(s)

def p04():
    rows = ''.join(f'<div class="ft"><span class="fn">{i+1}</span><div><b>{n}</b><span>{why}</span></div><div class="rt">{when}<span>{size}</span></div></div>' for i, (n, why, when, size) in enumerate(FEATS[:5]))
    block = (f'<div class="card2 new"><div style="display:flex;gap:10px;align-items:center"><div style="flex:none;width:118px;height:118px">{moon_disc(118)}</div>'
             '<div><b style="font-size:16px">On the terminator tonight</b><div class="hint">61 % lit, growing &#183; colongitude 8&deg; &#183; the sunrise line is at 8&deg; west</div></div></div>'
             f'{rows}<span class="hint">Positions from the IAU names (USGS gazetteer). North up, as seen by eye; your camera may show it turned.</span></div>')
    sheet = ('<div class="grab"></div><div class="tabs3"><span class="on">&#10003; Solar system</span><span>Searched before</span><span>My lists</span></div>'
             '<div class="brow2"><b>Moon</b><span>Up &#183; 48&deg; &#183; south &#183; 61 % lit, growing &#183; sets 01:52</span></div>' + block)
    ph = phone(230, phone_map(390, 230), sheet)
    # desktop: the solar screen's Sky sheet on a laptop is a side panel; show the block at its width
    big = (f'<div class="anat" style="width:560px;display:flex;flex-direction:column;gap:10px;padding:16px;font-size:14px">'
           f'<div style="display:flex;gap:16px;align-items:center">{moon_disc(190)}<div><b style="font-size:17px">On the terminator tonight</b><p class="why" style="margin:4px 0">61 % lit, growing &#183; colongitude 8&deg;. The sunrise line moves about 12&deg; (some 360 km at the equator) a day: tomorrow it reaches Clavius and Copernicus&#39; east wall.</p><span class="badge new">Profile: Moon</span></div></div>'
           + ''.join(f'<div class="ft" style="grid-template-columns:24px 1fr 110px"><span class="fn">{i+1}</span><div><b>{n}</b><span>{why}</span></div><div class="rt">{when}<span>{size}</span></div></div>' for i, (n, why, when, size) in enumerate(FEATS)) +
           '<span class="why">A row selects: its number lights on the drawing. Nothing moves the mount (pointing at one crater is a later idea, see the note).</span></div>')
    other = (f'<div class="anat" style="width:460px;display:flex;flex-direction:column;gap:10px;padding:16px">'
             '<div class="brow2" style="border:0"><b>Moon</b><span style="color:var(--muted)">Up &#183; 22&deg; &#183; east &#183; 61 % lit, growing</span></div>'
             '<div style="border:1px dashed var(--line);border-radius:9px;padding:10px;color:var(--disabled-fg)"><b>On the terminator tonight</b><div class="why">Shown on the Moon profile. <a href="#">Show it here</a></div></div></div>')
    body = row(('1. Phone, Moon profile, Sky sheet, Solar system: under the Moon row, the terminator block. A small drawing (north up), the five features nearest the sunrise line, best first.', ph),
               ('2. Wider (the sheet on a laptop or iPad): six features, tomorrow&#39;s first in the list.', big), ('3. Other profiles: the block folded to one line (greyed with its reason, ADR 0021), opened with a tap.', other))
    notes = """<h2>Proposal</h2><p>A block <b>On the terminator tonight</b> in the Sky sheet's Solar system tab, under the Moon row, open on the Moon profile and folded to one line on the others. A drawing of the Moon (north up) with the sunrise (or sunset) line and numbered marks, and the five or six features nearest it in good light now, best first: a feature is best when the line is 1 to 4 degrees of longitude past it (low Sun, long shadows). Computed on the computer from the Sun's <b>selenographic colongitude</b> (Meeus, chapter 53) from the Moon and Sun models it already has.</p>
<ul><li>Data: a static table of some 300 features (name, selenographic latitude and longitude, diameter, kind) taken from the <b>Gazetteer of Planetary Nomenclature</b> (IAU WGPSN, published by the USGS Astrogeology Science Center). The USGS work is in the public domain; the names are the IAU's. We credit it in NOTICE.md. The one-line descriptions ("its shadow is a dark line today only") are ours, written per feature for about 40 notable ones; the rest show kind and size only.</li>
<li>The list is a time of the map like the rest: it follows the strip's time when it is moved (tomorrow's terminator on tomorrow's evening).</li>
<li>Not in this step: labels on the live picture (needs the picture's angle and scale, and the Moon's libration), Go to a feature.</li></ul>"""
    write('04-moon-terminator.html', '#1390 Moon profile: on the terminator tonight', body, notes)

# ================================================================ 05 sky darkness (#1391)
LEVELS = [('Not set', 'Tonight ranks as today', 0, 'unset'), ('City', 'Few stars; the Milky Way never shows', 1, ''), ('Suburb', 'The Milky Way faint overhead', 2, ''),
          ('Rural', 'The Milky Way clear; light domes on the horizon', 3, ''), ('Dark', 'The Milky Way casts detail; no light domes', 4, '')]
def levels(sel, phone=False):
    out = ''
    for i, (n, d, k, _) in enumerate(LEVELS):
        bars = ''.join(f'<i class="{"f" if j < k else ""}"></i>' for j in range(4))
        sqm = ['', 'about 18', 'about 19.5', 'about 21', 'over 21.5'][i]
        sub = f'<span>{d}</span>' + (f'<span>SQM {sqm}</span>' if sqm and not phone else '')
        out += f'<div class="o{" on" if i == sel else ""}"><b>{n}</b>{sub}' + (f'<div class="bar5">{bars}</div>' if not phone else '') + (f'<span style="text-align:right">{"SQM " + sqm if sqm else ""}</span>' if phone else '') + '</div>'
    return f'<div class="lvl new">{out}</div>'

def setlist(on='site'):
    items = [('ACCESS', None), ('Name and mode', 'skybox &#183; Deep sky'), ('Security', 'Password set'), ('Language &#183; this device', 'English'),
             ('PLACE AND COMPUTER', None), ('Site and clock', '40.00&deg;, &minus;3.00&deg; &#183; suburb sky'), ('Sky', 'The map, its layers and the data credits'), ('Storage', '1.53 TB free'),
             ('Power', ''), ('Computer', 'Raspberry Pi 5 &#183; 53 &deg;C'), ('Advanced', 'RAM buffer automatic'), ('HELP', None), ('Help and records', 'log off')]
    out = ''
    for t, s in items:
        if s is None: out += f'<div class="g">{t}</div>'; continue
        o = (on == 'site' and t == 'Site and clock') or (on == 'sky' and t == 'Sky')
        out += f'<a class="{"on" if o else ""}"><span style="color:var(--muted)">&#9675;</span><div>{t}<span>{s}</span></div></a>'
    return f'<nav class="setlist">{out}</nav>'

def p05():
    page = ('<div class="setpage"><h2>Site and clock</h2>'
            '<div class="blk" style="border:0;padding:0"><h3>Site</h3><div class="btnrow"><span class="inp" style="width:160px">40.0000</span><span class="inp" style="width:160px">&minus;3.0000</span><button>Use this device&#39;s location</button><button class="pri">Save</button></div>'
            '<span class="why">The clock is synchronised to a time server.</span></div>'
            '<div class="blk new"><h3>Sky darkness</h3><span class="why">How dark the sky is at this site on a clear, moonless night. Tonight uses it to rank faint galaxies and nebulae lower under a bright sky. Not set ranks as today.</span>'
            + levels(2) +
            '<div class="btnrow"><span class="why">Measured it?</span><span class="inp" style="width:120px;color:var(--faint)">SQM, e.g. 20.4</span><span class="why">A reading from a sky quality meter replaces the level.</span></div></div>'
            '<div class="blk"><h3>Horizon</h3><span class="why">Drawn: trees to the east up to 25&deg;.</span><div class="btnrow"><button>Edit the horizon</button></div></div></div>')
    dlg = f'<div class="setdlg">{setlist()}{page}</div>'
    # Targets list with the ranking line
    lst = P['tonight_list'](0)
    lst = lst.replace('<div class="sc ">too big</div>', '<div class="sc ">too big</div>')
    rows_extra = ('<div class="lane2 new"><div class="nm"><b>Pinwheel Galaxy</b><span>M 101 &#183; galaxy &#183; 29&prime; &#183; faint</span></div>'
                  f'<div class="tr"><i style="left:{P["P"](1.5):.1f}%;width:{P["P"](5.8)-P["P"](1.5):.1f}%"></i></div><div class="sc warn">faint, suburb</div></div>')
    lst = lst.replace('</div></div></div>', '</div></div>' + rows_extra + '</div>', 1) if False else lst.replace('<div class="lane2"><div class="nm"><b>Pleiades', rows_extra + '<div class="lane2"><div class="nm"><b>Pleiades', 1)
    main = card('Tonight &#183; Wed 23 Dec', SEARCH + lst, extra='<span class="why new">ranked for a 99 % Moon and a suburb sky</span>' + seg_ls('List'), cls='grow')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{main}</div><div class="col">{P["object_card"]()}</div></div>'
    d1 = device('plan', TOOLBAR, ws, RB2, stat())
    phs = ('<div class="setpage" style="padding:0;gap:10px"><h2 style="font-size:20px">Sky darkness</h2><span class="hint">How dark the sky is at this site on a clear, moonless night. Tonight ranks faint objects lower under a bright sky.</span>'
           + levels(2, phone=True) + '</div>')
    ph = (f'<div class="sph" style="grid-template-rows:56px 1fr 30px"><div class="hd"><span style="font-size:15px">&#8249; <b>Settings</b></span><b style="margin-left:6px">Site and clock</b></div>'
          f'<div style="padding:12px;overflow:hidden">{phs}</div><div class="sb"><span>Ready to record</span><span>v0.32.0</span></div></div>')
    body = frames(('1. Settings, Site and clock (laptop): a Sky darkness block under the site; five choices, Not set the default; an SQM reading replaces the level.', dlg),
                  ('2. Deep sky, Targets: the ranking line names the sky, and a faint galaxy that would have ranked high says why it is lower.', d1))
    body += row(('3. Phone: the same block, one choice per row.', ph))
    notes = """<h2>Proposal</h2><p>A box-level setting with the site (ADR 0056): <b>Sky darkness</b> in Settings, Site and clock, five choices (Not set, City, Suburb, Rural, Dark) each with a one-line description a person can judge by eye, and an optional SQM reading in magnitudes per square arcsecond that replaces the choice. Also offered once in first-time setup, after the site, skippable (it stays Not set).</p>
<h2>The model</h2><ul><li>Each level is a zenith sky brightness: City 18.0, Suburb 19.5, Rural 21.0, Dark 21.7 mag/arcsec&sup2; (an SQM reading is used as given).</li>
<li>An object's mean surface brightness from its magnitude and size (catalogue): <code>SB = m + 2.5 log10(&pi;/4 &#183; a &#183; b)</code>, sizes in arcseconds; no size: treated as a point (clusters, stars, small planetary nebulae).</li>
<li>Light-pollution penalty <code>lp = s(kind) &#183; clamp((SB &minus; sky + 2) / 4, 0, 1) &#183; 0.8</code>, with <code>s(kind)</code> the same sensitivity table as the Moon's (narrowband targets 0.3, clusters 0.5, broadband 1.0).</li>
<li>Combined with the Moon's penalty as two losses: <code>1 &minus; (1 &minus; moon)(1 &minus; lp)</code>, applied to the half hours as today. Not set: <code>lp = 0</code>, the ranking is bit for bit today's (a test pins it).</li>
<li>A row whose penalty is over 0.5 says <i>faint, {sky}</i> in amber; the header says <i>ranked for a {percent} % Moon and a {sky} sky</i>.</li></ul>"""
    write('05-sky-darkness.html', '#1391 Sky darkness refines Tonight&#39;s ranking', body, notes)

# ================================================================ 06 lower detail (skyview #87)
def p06():
    chip = ('<div class="ov new" style="left:50%;top:96px;transform:translateX(-50%)"><span class="chip" style="gap:10px">Drawn less finely to keep up on this device'
            '<a style="color:var(--link)">Why</a><span style="color:var(--muted);font-size:15px">&#215;</span></span></div>')
    d1 = device('plan', TOOLBAR, targets_sky(DS_STRIP(), extra_ov=chip), RB2, stat())
    chip2 = ('<div class="ov new" style="left:10px;right:70px;top:62px"><span class="chip" style="font-size:13.5px;min-height:36px;white-space:normal;text-align:center">'
             'Drawn less finely to keep up <a style="color:var(--link)">Why</a> &#215;</span></div>')
    sheet = ('<div class="grab"></div><div class="tabs3"><span class="on">&#10003; Solar system</span><span>Searched before</span><span>My lists</span></div>'
             '<div class="brow2"><b>Moon</b><span>Up &#183; 62&deg; &#183; south-east</span></div><div class="brow2"><b>Jupiter</b><span>Up &#183; 31&deg; &#183; east</span></div>')
    ph = phone(400, phone_map(390, 400, phone_strip(21.67, 19.0, ('Tonight', '21:40'), 'p6', side='<button>Now</button>'), chips=chip2), sheet)
    setpage = ('<div class="setpage"><h2>Sky</h2><div class="blk" style="border:0;padding:0"><h3>Slow mode</h3>'
               '<span class="seg"><button class="on">Automatic</button><button>Always</button><button>Never</button></span>'
               '<span class="why new">Automatic: on a page that is not secure, Safari runs the map without its fast engine, and the map draws fewer stars and labels (as today). On any device, when drawing falls behind for a few seconds, the map draws <b>less finely</b> (a lower resolution, no glow) and says so; it goes back when it keeps up again. Never: neither.</span></div>'
               '<div class="blk"><h3>Star density</h3><span class="seg"><button>Fewer</button><button class="on">Standard</button><button>More</button></span></div></div>')
    dlg = f'<div class="setdlg" style="height:420px">{setlist("sky")}{setpage}</div>'
    body = frames(('1. Deep sky, Targets, Sky: the hint, a chip at the top centre of the map (ADR 0022: nothing moves). Shown once per visit when the map lowers its detail; closing it keeps the lower detail.', d1))
    body += row(('2. Phone: the same chip, two lines at most.', ph))
    body += frames(('3. Settings, Sky: Slow mode&#39;s Automatic covers both, Never turns both off. No new control.', dlg))
    notes = """<h2>Proposal</h2><p>skyview's render loop watches the time of its frames while the view moves; when 40 frames in a row are over budget (45 ms) it lowers its pixel ratio a step (2, 1.5, 1) and turns the costly effects off (glow, the Milky Way picture's full resolution); after 5 seconds of fast frames at rest it steps back up. It never changes WHAT is drawn (objects, labels, layers): that remains slow mode's job. It emits <code>sky-detail</code> with the level; the app shows one chip.</p>
<ul><li>The chip: <i>Drawn less finely to keep up on this device</i>, <b>Why</b> (the guide's slow-mode section), &#215;. Once per visit; never at the same time as slow mode's chip (slow mode's wins, it says more).</li>
<li>Settings, Sky, Slow mode: <b>Automatic</b> allows both, <b>Always</b> also starts at the lower detail, <b>Never</b> turns both off. One hint text is updated; no new control.</li>
<li>Thresholds are tested with a throttled browser (CPU 6x in Chromium) and on Safari over plain HTTP.</li></ul>"""
    write('06-detail-hint.html', 'skyview #87 The map lowers its detail on a slow device, and says so', body, notes)

def p_index():
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in NAV[1:])
    body = ('<div class="boardw"><h1 style="font-size:20px;margin:0">Sky ideas (design step, 2026-12-31): skyctl #1387 to #1391, skyview #87</h1>'
            '<p style="color:var(--muted);margin:0">The approved language (DESIGN.md, deep-sky/visual, deep-sky/planning). Deep sky at iPad landscape 1180 x 820; the solar and planetary Sky sheet at 390 x 844; Settings at 1180 x 780. Dates, times and sky positions are illustrative, not computed. The red theme is the button at the foot of each page (or <code>#red</code>). Ideas credited to the MIT-licensed project roofless; nothing of its code or data is used. README.md has the decisions for the owner.</p>'
            f'<div class="map-index">{cards}</div></div>')
    open(os.path.join(HERE, 'index.html'), 'w').write(S['_page']('Sky ideas, 2026-12-31', body, ''))

for fn in (p01, p02, p03, p04, p05, p06, p_index):
    fn()
print('written')
