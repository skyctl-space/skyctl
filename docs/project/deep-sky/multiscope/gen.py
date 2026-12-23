# Several telescopes: the fleet of independent scopes and the joined scope, in the approved deep-sky language (2026-12-23).
# Static mockups, not product code. Reuses the CSS, icons, pictures and telescope drawings of the approved visual mockups
# (docs/project/deep-sky/visual on main; the local copy mockups-deepsky-visual-2026-12-22 is used when that is absent). Run: python3 gen.py
import os, sys, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
for cand in (os.environ.get('SKYCTL_VISUAL'), os.path.join(HERE, '..', 'visual')):
    if cand and os.path.exists(os.path.join(cand, 'lib.py')):
        VIS = cand; break
sys.path.insert(0, VIS)
import lib
from lib import ic, badge, num, fl, picture, rail, series, walk, Draw, page as _page

lib.IC['scopes'] = '<rect x="3" y="4" width="8" height="7" rx="1.5"/><rect x="13" y="4" width="8" height="7" rx="1.5"/><rect x="3" y="13" width="8" height="7" rx="1.5"/><rect x="13" y="13" width="8" height="7" rx="1.5"/>'
lib.IC['plus'] = '<path d="M12 5v14M5 12h14"/>'
lib.IC['qr'] = '<rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/><path d="M14 14h3v3h-3zM18 18h3v3h-3zM14 20h2M20 14v2"/>'

# ---------------------------------------------------------------- extensions: layouts of existing parts only (no new colour, radius or type)
lib.EXT_CSS += r"""
/* ---- 2026-12-23 several-scopes mockups ---- */
.dev.laptop2{width:1280px;height:800px;border-radius:0;border:0;box-shadow:none}
.dev.fleet{grid-template-rows:var(--tb-h) 1fr var(--sb-h)}
.fleetws{display:grid;gap:var(--gap);padding:var(--gap);min-height:0;min-width:0}
.sc{background:var(--surface);border:1px solid var(--line-soft);border-radius:var(--radius);display:flex;flex-direction:column;gap:7px;padding:8px 10px 10px;min-height:0;min-width:0;overflow:hidden;position:relative}
.sc.need{border-color:#7a6220}
body.red .sc.need{border-color:var(--fg);border-width:2px}
.sc.off{opacity:.62}
.sc .hd{display:flex;align-items:center;gap:8px;min-width:0}
.sc .hd b{font-size:14.5px;white-space:nowrap}
.sc .hd .who{font-size:12px;color:var(--faint);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.sc .hd .badge{margin-left:auto}
.sc .vis{display:grid;grid-template-columns:1fr 116px;gap:8px;align-items:stretch;height:84px;flex:none}
.sc .draw{position:relative;border:1px solid var(--line-soft);border-radius:7px;background:var(--bg);overflow:hidden}
.sc .draw svg{position:absolute;inset:0;width:100%;height:100%}
.sc .shot{position:relative;border:1px solid var(--line-soft);border-radius:7px;overflow:hidden;background:#000}
.sc .shot>svg{position:absolute;inset:0;width:100%;height:100%}
.sc .shot .age{position:absolute;right:4px;bottom:3px;font-size:10.5px;color:#ddd;background:rgba(0,0,0,.6);padding:0 4px;border-radius:4px;z-index:4}
body.red .sc .shot{isolation:isolate}body.red .sc .shot>svg{filter:grayscale(1)}
body.red .sc .shot::after{content:"";position:absolute;inset:0;background:#ff0000;mix-blend-mode:multiply;pointer-events:none;z-index:3}
.sc .now{display:flex;align-items:center;gap:8px;font-size:13px;white-space:nowrap;min-width:0}
.sc .now .prog{flex:1;min-width:40px}
.sc .nums{display:grid;grid-template-columns:1.25fr 1fr 1fr;gap:8px;align-items:end}
.sc .nums .big b{font-size:22px}
.sc .nums small{display:block;font-size:11.5px;color:var(--faint)}
.sc .nums .v{font-size:14px;font-weight:700}
.sc .spark{height:20px;position:relative}
.sc .spark svg{position:absolute;inset:0;width:100%;height:100%}
.sc .night{height:40px}
.sc .night .bars{top:6px}
.sc .night .flip{top:2px;height:22px}
.sc .line{font-size:12.5px;color:var(--muted);overflow:hidden;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;line-height:1.3}
.sc .foot{display:flex;gap:8px;align-items:center;margin-top:auto}
.sc .foot .why{flex:1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.sc .foot .line{flex:1}
.film2{display:grid;grid-auto-flow:column;grid-auto-columns:1fr;gap:6px}
.film2 .g{display:flex;flex-direction:column;gap:4px;align-items:stretch;font-size:11px;color:var(--faint);text-align:center}
.film2 .th{height:58px;border-radius:5px;overflow:hidden;border:1px solid var(--line-soft);position:relative;background:#000}
.film2 .th svg{position:absolute;inset:0;width:100%;height:100%}
.film2 .th.miss{background:repeating-linear-gradient(135deg,transparent 0 4px,var(--line) 4px 8px);border-style:dashed;display:grid;place-items:center;color:var(--warn);font-size:10.5px}
.film2 .q{height:4px;border-radius:2px;background:var(--ok)}
.film2 .dsep{border-left:2px dotted var(--info)}
body.red .film2 .th{isolation:isolate}body.red .film2 .th svg{filter:grayscale(1)}body.red .film2 .th:not(.miss)::after{content:"";position:absolute;inset:0;background:#ff0000;mix-blend-mode:multiply;z-index:3}
.sc.add{border-style:dashed;background:transparent;align-items:center;justify-content:center;color:var(--muted);gap:10px;text-align:center}
.bx{display:inline-grid;place-items:center;min-width:18px;height:18px;padding:0 4px;border-radius:5px;border:1px solid var(--line);font-size:11px;font-weight:800;color:var(--muted);flex:none}
.bx.m{border-color:var(--accent);color:var(--accent)}
.nodes{display:inline-flex;gap:3px}
.al{display:grid;grid-template-columns:44px 1fr;gap:2px 8px;padding:7px 4px;border-bottom:1px solid var(--line-soft);font-size:12.5px}
.al time{color:var(--faint);font-size:12px}
.al b{font-weight:600}
.al .w{color:var(--warn)}.al .b{color:var(--bad)}
.al .why{grid-column:2}
.lanes{position:relative}
.lanes .lane{height:28px}
.lanes .lt i{position:absolute;top:6px;height:16px;border-radius:4px;font-style:normal;font-size:10.5px;font-weight:800;color:#0e0c0b;padding-left:4px;line-height:16px;overflow:hidden;white-space:nowrap}
.lanes .lt i.miss{background:repeating-linear-gradient(135deg,var(--surface) 0 5px,var(--line-soft) 5px 8px);border:1px dashed var(--faint);color:var(--muted);font-weight:600}
.lanes .lt b.mk{position:absolute;top:7px;font-size:11px;transform:translateX(-50%);color:var(--warn)}
.lanes .qw{position:absolute;top:0;bottom:20px;background:repeating-linear-gradient(135deg,transparent 0 4px,rgba(95,216,238,.16) 4px 8px);border-left:1px dashed var(--info);border-right:1px dashed var(--info);pointer-events:none}
body.red .lanes .qw{background:repeating-linear-gradient(135deg,transparent 0 4px,rgba(255,0,0,.18) 4px 8px);border-color:var(--fg)}
.lanes .nowl{position:absolute;top:0;bottom:20px;width:2px;background:var(--fg)}
.lanes .qlab{position:absolute;top:-1px;font-size:10.5px;color:var(--info);white-space:nowrap;transform:translateX(-50%);background:var(--surface);padding:0 3px}
body.red .lanes .qlab{color:var(--fg)}
.pair{display:grid;grid-template-columns:1fr 1fr;gap:var(--gap);min-height:0}
.topo{display:block;width:100%;height:96px}
.topo rect{fill:var(--bg);stroke:var(--line)}
.topo rect.m{stroke:var(--accent)}
.topo text{fill:var(--fg);font-size:12px;font-family:system-ui}
.topo text.f{fill:var(--faint);font-size:11px}
.topo line{stroke:var(--ok);stroke-width:2}
.topo line.lost{stroke:var(--bad);stroke-dasharray:5 4}
body.red .topo line{stroke:var(--fg)}
.steps3{display:grid;grid-template-columns:repeat(3,1fr);gap:12px}
.code6{display:flex;gap:6px}.code6 span{width:40px;height:48px;border:1px solid var(--control-line);border-radius:8px;display:grid;place-items:center;font-size:22px;font-weight:700;background:var(--bg)}
.code6 span.c{border-color:var(--accent)}
.found{display:flex;flex-direction:column;gap:6px}
.toggle-new{position:fixed;right:170px;bottom:14px;z-index:50}
body.shownew .new{outline:2px dashed var(--accent);outline-offset:-2px}
body.red.shownew .new{outline-color:var(--fg)}
.boardw{width:1180px;background:var(--bg);padding:18px 22px;display:flex;flex-direction:column;gap:12px}
.maptbl{border-collapse:collapse;font-size:12.5px;width:100%}
.maptbl th,.maptbl td{border-bottom:1px solid var(--line-soft);padding:5px 8px;text-align:left;vertical-align:top}
.maptbl th{color:var(--faint);font-weight:600;font-size:11.5px;text-transform:uppercase;letter-spacing:.03em}
.maptbl td{color:var(--muted)}.maptbl td:first-child{color:var(--fg)}
.files td.n{text-align:right}
.tick{color:var(--ok);font-weight:800}
.hold{position:absolute;top:4px;height:20px;background:repeating-linear-gradient(135deg,transparent 0 3px,rgba(255,208,77,.55) 3px 6px)}
body.red .hold{background:repeating-linear-gradient(135deg,transparent 0 3px,rgba(255,0,0,.6) 3px 6px)}
body.red .pri{background:transparent;color:var(--fg);border:2px solid var(--fg)}
body.red .tick{color:var(--fg)}
"""

NAV = [('index.html', 'Index'), ('01-recovered.html', 'What was decided and drawn'), ('02-fleet-ipad.html', 'All scopes (iPad)'),
       ('03-fleet-laptop.html', 'All scopes (laptop)'), ('04-switch.html', 'Switching scopes'), ('05-add-scope.html', 'Adding a scope'),
       ('06-joined-equipment.html', 'Joined: the rig'), ('07-joined-monitor.html', 'Joined: Monitor'), ('08-joined-night.html', 'Joined: plan and files'),
       ('09-phone.html', 'Phone')]

def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def write(name, title, body, notes):
    below = f'<section class="below"><h1>{title}</h1>{nav(name)}{notes}</section>'
    html = _page(title, body, below)
    html = html.replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is to be built</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, name), 'w').write(html)

def frames(*devs):
    return ''.join(f'<div style="margin:0 0 22px"><p class="cap" style="margin:10px 22px 6px">{cap}</p>{d}</div>' for cap, d in devs)

def card(title, body, b=None, cls='', menu=True, extra=''):
    bb = badge(*b) if b else ''
    m = '<span class="menu">&#8943;</span>' if menu else ''
    return f'<section class="card {cls}"><header><h3>{title}</h3>{extra}{bb}{m}</header><div class="bd">{body}</div></section>'

def bx(letter, master=False):
    return f'<span class="bx{" m" if master else ""}" title="box {letter}">{letter}</span>'

NOW = 22.52  # 22:31, fictitious
CLOCK = 'Dark 18:52 &#8211; 06:31 &#183; Moon 31 %'

def X(t, a=18.0, span=12.5):
    t = t + 24 if t < 12 else t
    return (t - a) / span * 100

def strip(bars, flips=(), now=NOW, h=40, labels=True, hold=None):
    b = ''.join(f'<i style="left:{X(s):.1f}%;width:{X(e)-X(s):.1f}%;background:{c}">{l}</i>' for s, e, c, l in bars)
    f = ''.join(f'<div class="flip" style="left:{X(t):.1f}%"></div>' for t in flips)
    hd = f'<span class="hold" style="left:{X(hold[0]):.1f}%;width:{X(hold[1])-X(hold[0]):.1f}%"></span>' if hold else ''
    lab = ('<span class="lab" style="left:4px">18:00</span><span class="lab" style="left:%.1f%%">00:00</span><span class="lab" style="right:4px">06:30</span>' % X(0)) if labels else ''
    nw = f'<div class="now" style="left:{X(now):.1f}%"></div>' if now else ''
    return f'<div class="night" style="height:{h}px"><div class="bars">{b}</div>{hd}{f}{nw}{lab}</div>'

# ---------------------------------------------------------------- telescope drawings: the approved ones, plus a dual rig built from the same parts
class Off:
    """Draws into d with a vertical offset and a suffix on part and anchor names (a second tube on the same mount)."""
    def __init__(s, d, dy, suf): s.d, s.dy, s.suf = d, dy, suf
    def p(s, part): return (part + s.suf) if part else None
    def R(s, x0, y0, x1, y1, cls='dl', rx=0, part=None): s.d.R(x0, y0 + s.dy, x1, y1 + s.dy, cls, rx, s.p(part))
    def L(s, x0, y0, x1, y1, cls='dd', part=None): s.d.L(x0, y0 + s.dy, x1, y1 + s.dy, cls, s.p(part))
    def C(s, cx, cy, r, cls='dl', part=None): s.d.C(cx, cy + s.dy, r, cls, s.p(part))
    def P(s, pts, cls='dl', part=None, close=True): s.d.P([(x, y + s.dy) for x, y in pts], cls, s.p(part), close)
    def A(s, name, x, y): s.d.A(name + s.suf, x, y + s.dy)

def ota(o, handle=True):
    o.R(0, -57, 112, 57, rx=2, part='optics'); o.L(8, -57, 8, 57)
    o.R(112, -54, 130, 54, rx=2, part='optics')
    o.R(130, -50, 432, 50, part='optics'); o.A('optics', 160, -57)
    for x in (192, 332): o.R(x, -58, x + 22, 58, rx=2, part='optics')
    if handle: o.R(180, -72, 366, -58, rx=3, part='optics')
    o.R(160, 58, 382, 72, rx=1, part='optics')
    o.R(432, -41, 492, 41, rx=4, part='focuser'); o.L(462, -41, 462, 41)
    o.R(492, -31, 512, 31, rx=1, part='focuser')
    o.R(438, 46, 488, 96, rx=6, part='focuser'); o.C(463, 71, 9, cls='dd'); o.L(463, 41, 463, 46)
    o.A('focuser', 463, 96)
    lib.eaf_train(o, 512)

def rig_dual(two_boxes=True):
    d = Draw()
    d.L(-30, 0, 760, 0, cls='axis'); d.L(-30, -200, 760, -200, cls='axis')
    ota(Off(d, 0, ''))
    ota(Off(d, -200, 'B'))
    for x in (206, 334): d.R(x, -128, x + 18, -72, rx=2, part='optics')  # the side-by-side plate's posts
    lib.guidescope(d, 168, -272, 232, 330)
    by, bx_ = lib.mount(d, 271, 72)
    d.R(bx_ + 100, by + 48, bx_ + 166, by + 80, rx=3, part='box'); d.L(bx_ + 88, by + 58, bx_ + 100, by + 58); d.A('box', bx_ + 133, by + 48)
    if two_boxes:
        d.R(bx_ + 186, by + 48, bx_ + 252, by + 80, rx=3, part='boxB'); d.L(bx_ + 166, by + 64, bx_ + 186, by + 64, cls='dl'); d.A('boxB', bx_ + 219, by + 48)
    return d

lib.RIGS['dual'] = rig_dual

def thumb(kind, W=200, H=84):
    svg, _ = lib.rig_svg(lib.RIGS[kind](), W, H, pad=4)
    return svg

# ---------------------------------------------------------------- the fleet: invented scopes on an invented night (22:31)
SC = [
  dict(k='c11', name='C11', who='dome-nuc &#183; Tailscale 41 ms', kind='sct', st=('Needs you', 'need'), cls='need',
       now=(1, 'Crab Nebula', 'L', '12 of 90'), prog=13, rms=None, rms_note='guiding lost', temp='&minus;10.0 &deg;C', drive='388 GB',
       bars=[(19.3, 0.5, 'var(--c1)', '1 Crab'), (0.6, 5.4, 'var(--c2)', '2 M 97')], flips=(0.1,), hold=(22.15, 22.52),
       line='&#9650; Guiding lost 22:09 (no guide star: cloud?). Waiting 4 of 15 min, then skips to 2 M 97.', pic=('stars', 11, .7), age='22 min'),
  dict(k='twin', name='Twin Askar', who='garden-pi + garden-pi-2 &#183; LAN 2 ms', kind='dual', st=('Running', 'run'), cls='', joined=True,
       now=(1, 'Rosette Nebula', 'Ha', '34 of 60'), now2=('O', '34 of 60'), prog=57, rms='0.48', temp='&minus;10.0 &deg;C', drive='A 212 &#183; B 186 GB',
       bars=[(19.2, 2.9, 'var(--c1)', '1 Rosette, Ha + OIII'), (3.0, 6.2, 'var(--c2)', '2 Cone')], flips=(1.2,),
       line='Both heads in step: dither 11 at 22:26, settled in 22 s.', pic=('rosette', 4, 0), age='40 s'),
  dict(k='askar', name='Askar V80', who='garden-pi-3 &#183; LAN 4 ms', kind='refractor', st=('Running', 'run'), cls='',
       now=(1, 'California Nebula', 'Ha', '85 of 120'), prog=71, rms='0.62', temp='0.0 &deg;C', drive='SD card, 125 frames',
       bars=[(18.92, 23.5, 'var(--c1)', '1 California'), (23.67, 4.67, 'var(--c2)', '2 Jellyfish')], flips=(22.68,),
       line='Flip at 22:41, then 2 Jellyfish Nebula at 23:40.', pic=('california', 3, 0), age='1 min'),
  dict(k='club', name='Newton 200', who='club-roof &#183; Tailscale', kind='newton', st=('Offline', 'off'), cls='off',
       now=(2, 'Horsehead Nebula', 'Ha', '20 of 40 (at 22:25)'), prog=50, rms=None, rms_note='no data since 22:25', temp='&#8212;', drive='&#8212;',
       bars=[(19.0, 21.4, 'var(--c1)', '1 M 1'), (21.5, 22.42, 'var(--c2)', '2 Horsehead')], flips=(),
       line='No answer since 22:25. The box carries on with its night; this card shows what it said last.', pic=('stars', 7, 0), age='6 min, dimmed'),
  dict(k='sun', name='Lunt 60', who='sunpi &#183; solar &#183; LAN 6 ms', kind='refractor', st=('Parked', 'off'), cls='', solar=True,
       line='Parked since 17:20. Sun rises 08:12; the solar screen opens from here.', rms=None, pic=None, bars=[], flips=()),
]

def spark(seed, w=150, h=20, bad=False):
    v = [abs(x) for x in walk(60, seed, .2, .7)]
    if bad: v = v[:38]
    return f'<div class="spark"><svg viewBox="0 0 {w} {h}" preserveAspectRatio="none">' + series(v, w * (len(v) / 60), h, 0, 1.2, 'stroke="var(--info)" stroke-width="1.4"') + '</svg></div>'

def scope_card(s, compact=False, sel=False):
    hd = f'<div class="hd"><b>{s["name"]}</b><span class="who">{s["who"]}</span>{badge(*s["st"])}</div>'
    if s.get('solar'):
        draw = f'<div class="draw">{thumb("refractor")}</div>'
        body = (f'<div class="vis" style="grid-template-columns:1fr">{draw}</div><div class="line">{s["line"]}</div>'
                '<div class="foot"><span class="why">Solar box: no night strip</span><button>Open</button></div>')
        return f'<div class="sc">{hd}{body}</div>'
    pic = ''
    if s['pic']:
        k, seed, cl = s['pic']
        pic = f'<div class="shot">{picture(232, 168, k, seed=seed, uid="sc" + s["k"], nstars=60, cloud=cl)}<span class="age">{s["age"]}</span></div>'
    vis = f'<div class="vis"><div class="draw">{thumb(s["kind"])}</div>{pic}</div>' if not compact else f'<div class="vis" style="height:70px"><div class="draw">{thumb(s["kind"], 200, 70)}</div>{pic}</div>'
    n, tname, f, cnt = s['now']
    second = ''
    if s.get('now2'):
        f2, c2 = s['now2']
        nowl = (f'<div class="now">{num(n)}<b>{tname}</b><span class="why">2 heads</span></div>'
                f'<div class="now">{bx("A", True)}{fl(f)}<span>{cnt.replace(" of ", "/")}</span><span class="prog"><i style="width:{s["prog"]}%"></i></span>'
                f'{bx("B")}{fl(f2)}<span>{c2.replace(" of ", "/")}</span><span class="prog"><i style="width:{s["prog"]}%"></i></span></div>')
    else:
        nowl = f'<div class="now">{num(n)}<b>{tname}</b>{fl(f)}<span>{cnt}</span><span class="prog"><i style="width:{s["prog"]}%"></i></span></div>'
    if s['rms']:
        g = f'<div><small>Guiding RMS</small><div class="big"><b>{s["rms"]}&Prime;</b></div>{spark(len(s["k"]))}</div>'
    else:
        g = f'<div><small>Guiding</small><div class="v" style="color:var(--{"warn" if s["cls"]=="need" else "faint"})">{s["rms_note"]}</div>{spark(3, bad=True)}</div>'
    nums = f'<div class="nums">{g}<div><small>Sensor</small><div class="v">{s["temp"]}</div></div><div><small>Drive</small><div class="v" style="font-size:12.5px">{s["drive"]}</div></div></div>'
    st = strip(s['bars'], s['flips'], hold=s.get('hold'), labels=not compact)
    linecls = ' style="color:var(--warn)"' if s['cls'] == 'need' else ''
    primary = s['cls'] == 'need'
    foot = f'<div class="foot"><div class="line"{linecls}>{s["line"]}</div><button class="{"pri" if primary else ""}">Open</button></div>'
    if compact:
        return f'<div class="sc {s["cls"]}{" sel" if sel else ""}">{hd}{vis}{nowl}{nums}{st}{foot}</div>'
    return f'<div class="sc {s["cls"]}">{hd}{vis}{nowl}{nums}{st}{foot}</div>'

ALERTS = [('22:25', 'Newton 200', 'b', 'No answer from club-roof', 'It carries on alone. Last: Horsehead, Ha 20 of 40.'),
          ('22:09', 'C11', 'w', 'Guiding lost: no guide star', 'Waiting 4 of 15 min, then skips to M 97.'),
          ('21:40', 'Askar V80', '', 'Clouds: held 6 min, went on', '2 frames left out.'),
          ('20:02', 'Twin Askar', 'w', 'Autofocus of head B failed', 'Kept the last position (HFR 2.4).')]

def alerts_card(n=4):
    rows = ''.join(f'<div class="al"><time>{t}</time><div><b>{who}</b> &#183; <span class="{c}">{what}</span></div><span class="why">{why}</span></div>' for t, who, c, what, why in ALERTS[:n])
    return card('Alerts, all scopes', rows + '<div class="why" style="margin-top:4px">From each box&#39;s journal, warn and up, newest first. Sent to this device: warn and up, quiet 07:00 to 18:00 (Settings &gt; Alerts).</div>', menu=True)

def fleet_top(sub='5 scopes &#183; 1 needs you'):
    t = lib.topbar('22:31', NOW, rig='All scopes', sub=sub, rig_multi=True, clock_note=CLOCK)
    return t

def statline(msg, cls='warn'):
    return f'<div class="stat"><span class="{cls}">{msg}</span><span style="flex:1"></span><span>this page is served by garden-pi</span><span>v0.33.0</span></div>'

# ---------------------------------------------------------------- 02 fleet on an iPad
def p02(red=False):
    cards = ''.join(scope_card(s) for s in SC[:4])
    ws = (f'<div class="fleetws" style="grid-template-columns:1fr 1fr 330px;grid-template-rows:1fr 1fr">'
          f'{scope_card(SC[0])}{scope_card(SC[1])}<div style="grid-row:1 / span 2;grid-column:3;display:flex;flex-direction:column;gap:var(--gap);min-height:0">'
          + alerts_card() + card('Other scopes', '<div class="row" style="min-height:40px"><div class="nm"><b>Lunt 60</b><span>solar &#183; parked since 17:20</span></div><button>Open</button></div>'
                                 '<button class="ghost new" style="justify-content:flex-start">' + ic('plus', 's') + 'Add a scope</button>', menu=False)
          + f'</div>{scope_card(SC[2])}{scope_card(SC[3])}</div>')
    return f'<div class="dev ipadl touch fleet">{fleet_top()}{ws}{statline("1 needs you: C11, guiding lost 22:09")}</div>'

# ---------------------------------------------------------------- 03 fleet on a laptop: cards plus the night of every scope on one time line
def lanes_all(w=1240):
    rows = ''
    for s in SC:
        if s.get('solar'):
            bars = '<i style="left:0;width:0"></i>'
            label = f'{s["name"]}'
            rows += f'<div class="lane"><span>{label}</span><div class="lt"><span class="why" style="position:absolute;left:8px;top:6px">solar box: parked, nothing tonight</span></div></div>'
            continue
        bars = ''.join(f'<i style="left:{X(a):.1f}%;width:{X(b)-X(a):.1f}%;background:{c}">{l}</i>' for a, b, c, l in s['bars'])
        mk = ''.join(f'<b class="mk" style="left:{X(t):.1f}%;color:var(--warn)">&#9671;</b>' for t in s['flips'])
        if s['k'] == 'c11':
            mk += f'<b class="mk" style="left:{X(22.15):.1f}%">&#9650;</b>'
        if s['k'] == 'club':
            bars += f'<i class="miss" style="left:{X(22.42):.1f}%;width:{X(2.0)-X(22.42):.1f}%">not heard from since 22:25 (plan: Horsehead until 02:00)</i>'
        rows += f'<div class="lane"><span>{s["name"]}</span><div class="lt">{bars}{mk}</div></div>'
    ax = ''.join(f'<b style="left:{X(t):.1f}%">{int(t):02d}:00</b>' for t in (19, 20, 21, 22, 23, 0, 1, 2, 3, 4, 5, 6))
    return (f'<div class="lanes">{rows}<div class="tax"><span></span><div class="lt">{ax}</div></div>'
            f'<div class="nowl" style="left:calc(86px + (100% - 86px) * {X(NOW)/100:.3f})"></div></div>')

def p03():
    cards = ''.join(scope_card(s, compact=True) for s in SC[:4])
    tl = card('Tonight, every scope', lanes_all() + '<div class="legend"><span>&#9671; flip</span><span>&#9650; needs you</span><span>hatched: the plan, not heard from</span></div>', menu=False)
    ws = (f'<div class="fleetws" style="grid-template-columns:repeat(4,1fr);grid-template-rows:auto 1fr">{cards}'
          f'<div style="grid-column:1 / span 4">{tl}</div></div>')
    return f'<div class="dev laptop2 fleet">{fleet_top()}{ws}{statline("1 needs you: C11, guiding lost 22:09")}</div>'

# ---------------------------------------------------------------- 04 switching: the rig name is the switcher (approved top bar), every action names its scope
def monitor_body(target_chip, pic_kind='california', seed=3):
    pic = picture(738, 560, pic_kind, seed=seed, uid='m4')
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    left = (f'<section class="card grow"><header><h3>Live view</h3><div class="seg"><button class="on">Follows the run</button><button>Focus assist</button></div><span class="menu">&#8943;</span></header>'
            f'<div class="pic">{pic}<div class="ov" style="left:10px;top:10px">{target_chip}</div>'
            f'<div class="ov" style="right:10px;top:10px">{chip("HFR 2.3 px")}{chip("1 480 stars")}</div>'
            f'<div class="ov" style="left:10px;bottom:10px">{chip(ic("thermo","s")+"0.0 &deg;C &#183; 83 %")}{chip(ic("guide","s")+"0.62&Prime;")}{chip(ic("flip","s")+"Flip 22:41")}</div></div></section>')
    right = (f'<div class="col">{card("Tonight", strip(SC[2]["bars"], SC[2]["flips"], h=58) + "<dl class=kv><dt>Next</dt><dd>Flip at 22:41</dd><dt>Then</dt><dd>" + num(2) + " Jellyfish Nebula at 23:40</dd></dl>")}'
             f'{card("Guiding", "<div class=big><b>0.62&Prime;</b><span>RMS</span></div>" + spark(5, 330, 60), ("Guiding", "run"))}</div>')
    return f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{left}</div>{right}</div>'

def switcher_pop():
    def row(s, on=False):
        col = {'need': 'var(--warn)', 'run': 'var(--accent)', 'off': 'var(--faint)'}[s['st'][1]]
        return (f'<div class="row{" sel" if on else ""}" style="min-height:48px"><span class="dot" style="background:{col}"></span>'
                f'<div class="nm"><b>{s["name"]}</b><span>{s["st"][0]} &#183; {s["who"]}</span></div>'
                f'<span style="width:88px;height:36px;position:relative;flex:none">{thumb(s["kind"], 88, 36)}</span></div>')
    order = [SC[0], SC[2], SC[1], SC[3], SC[4]]
    rows = ''.join(row(s, s['k'] == 'askar') for s in order)
    return (f'<div class="pop2" style="left:84px;top:46px;width:420px"><div class="row" style="min-height:40px">{ic("scopes")}<div class="nm"><b>All scopes</b><span>5 scopes &#183; 1 needs you</span></div></div>'
            f'{rows}<div class="row new" style="min-height:40px;border-style:dashed;background:transparent">{ic("plus","s")}<div class="nm"><b>Add a scope</b></div></div></div>')

def p04():
    top = lib.topbar('22:31', NOW, rig='Askar V80', sub='ASI2600MM &#183; AM5 &#183; garden-pi-3', rig_multi=True, clock_note=CLOCK,
                     right_extra=f'<span class="trouble w new">{ic("alert","s")}C11 needs you</span>')
    chip = f'<span class="chip acc">{num(1)}<b>California Nebula</b></span><span class="chip">{fl("Ha")} 85 of 120 &#183; 120 s</span>'
    rb = lib.runbar('Running', 'run', 'Askar V80 &#183; 1 California Nebula &#183; Ha 85 of 120', 'Ends 04:40 &#183; next: 2 Jellyfish Nebula at 23:40',
                    '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', 71)
    d1 = (f'<div class="dev ipadl touch">{top}<div class="app">{rail("monitor")}<div class="wsp" style="grid-template-rows:1fr;position:relative">{monitor_body(chip)}</div></div>'
          f'{rb}<div class="stat"><span class="ok">Nothing needs you on Askar V80.</span><span style="flex:1"></span><span>v0.33.0</span></div>{switcher_pop()}</div>')
    # the confirm of an action that moves, with the scope named
    sheet = ('<div class="pop" style="left:50%;top:40%;transform:translate(-50%,-50%);width:440px">'
             '<h4>Park <u>C11</u>?</h4><div class="why">You are looking at C11 (dome-nuc), not at Askar V80. Its night ends and the mount goes to its park position.</div>'
             '<div class="btnrow"><span style="flex:1"></span><button>Go back</button><button class="pri">Park C11</button></div></div>')
    top2 = lib.topbar('22:31', NOW, rig='C11', sub='ASI2600MC &#183; CEM70 &#183; dome-nuc', rig_multi=True, clock_note=CLOCK)
    chip2 = f'<span class="chip acc">{num(1)}<b>Crab Nebula</b></span><span class="chip warn">{ic("alert","s")}Guiding lost 22:09 &#183; waiting 4 of 15 min</span>'
    rb2 = lib.runbar('Needs you', 'need', 'C11 &#183; 1 Crab Nebula &#183; waiting for the guide star', 'Skips to 2 M 97 at 22:24 if no star comes back',
                     '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', 13)
    body2 = monitor_body(chip2, 'stars', 11).replace('0.62&Prime;', 'lost')
    d2 = (f'<div class="dev ipadl touch">{top2}<div class="app">{rail("monitor")}<div class="wsp" style="grid-template-rows:1fr;position:relative">{body2}'
          f'<div style="position:absolute;inset:0;background:var(--scrim,rgba(0,0,0,.55))"></div>{sheet}</div></div>{rb2}'
          '<div class="stat"><span class="warn">C11: guiding lost 22:09</span><span style="flex:1"></span><span>v0.33.0</span></div></div>')
    return d1, d2

# ---------------------------------------------------------------- 05 add a scope
def p05():
    found = (f'<div class="found"><div class="row"><span style="width:70px;height:30px;position:relative;flex:none">{thumb("sct", 70, 30)}</span><div class="nm"><b>dome-nuc</b><span>deep sky &#183; 0.33.0 &#183; asks for pairing</span></div><button class="pri">Add</button></div>'
             f'<div class="row"><span style="width:70px;height:30px;position:relative;flex:none">{thumb("refractor", 70, 30)}</span><div class="nm"><b>sunpi</b><span>solar &#183; 0.32.1 &#183; asks for pairing</span></div><button>Add</button></div>'
             '<div class="why">Found by garden-pi on this network (it listens for other boxes&#39; announcements). Not here? Type its address, or scan the QR on its screen.</div>'
             '<div class="btnrow"><span class="inp" style="flex:1;color:var(--faint)">Address, e.g. dome-nuc.local or a Tailscale name</span><button>' + ic('qr', 's') + 'Scan</button></div></div>')
    code = ('<div class="why">On <b>dome-nuc</b>, open <b>Settings &gt; Security &gt; Add a device</b>: it shows a 6-digit code for 5 minutes. Type it here.</div>'
            '<div class="code6"><span>4</span><span>8</span><span>1</span><span>0</span><span class="c">7</span><span></span></div>'
            '<div class="field">What this page may do on dome-nuc<span class="seg"><button class="on">Watch and drive</button><button>Watch only</button></span></div>'
            '<div class="why">This page keeps a key for dome-nuc on this device (never its password). dome-nuc lets pages from garden-pi talk to it. Remove it any time on either box.</div>'
            '<div class="btnrow"><span style="flex:1"></span><button>Back</button><button class="pri">Pair</button></div>')
    done = (f'<div class="row sel"><span style="width:70px;height:30px;position:relative;flex:none">{thumb("sct", 70, 30)}</span><div class="nm"><b>C11</b><span>dome-nuc &#183; Watch and drive</span></div></div>'
            '<div class="why">Named after its rig (Equipment on that box). It shows up in All scopes and in the switcher; its alerts come to this device as set in Settings &gt; Alerts.</div>'
            '<div class="okline">&#10003; Its own screen opens from here, on this page, with its own connection.</div>'
            '<div class="btnrow"><span style="flex:1"></span><button>Add another</button><button class="pri">Open C11</button></div>')
    task = (f'<div class="task"><header><h3>Add a scope</h3><span class="ico">{ic("x")}</span></header><div class="steps"><i class="done"></i><i class="on"></i><i></i></div>'
            f'<div style="padding:12px;display:flex;flex-direction:column;gap:12px">{code}</div></div>')
    ws = (f'<div class="fleetws" style="grid-template-columns:1fr 1fr;grid-template-rows:1fr 1fr">{scope_card(SC[1])}{scope_card(SC[2])}{scope_card(SC[3])}'
          f'<div class="sc add">{ic("plus","l")}<b>Add a scope</b><span class="why">Another box on this network or on your Tailscale</span></div></div>')
    dev = f'<div class="dev ipadl touch fleet">{fleet_top("3 scopes")}<div style="position:relative;min-height:0;display:grid">{ws}<div style="position:absolute;inset:0;background:rgba(0,0,0,.45)"></div>{task}</div>{statline("Nothing needs you.", "ok")}</div>'
    board = (f'<div class="boardw"><h1 style="font-size:19px;margin:0">Add a scope: three steps, on the page you already use</h1>'
             f'<div class="steps3"><div class="spec"><h2>1. Find the box</h2>{found}</div><div class="spec"><h2>2. Pair with its code</h2>{code}</div><div class="spec"><h2>3. It is in the list</h2>{done}</div></div></div>')
    return dev, board

# ---------------------------------------------------------------- 06 joined: the rig drawing of two tubes on one mount
PW, PH = 712, 640
def co(x, y, title, icon, letter, master, s, m, sel=False, bad=False):
    b = bx(letter, master) if letter else ''
    st = ' style="border-color:#7a2a24"' if bad else ''
    return (f'<div class="co {"sel" if sel else ""}" style="left:{x}px;top:{y}px"{st}><div class="t">{ic(icon, "s")}{title}<span style="margin-left:auto">{b}</span></div>'
            f'<div class="s">{s}</div><div class="m">{m}</div></div>')

def dual_panel(two_boxes=True, sel=None, bad_b=False):
    d = rig_dual(two_boxes)
    top_y, bot_y, ch = 6, PH - 72, 66
    ox, oy, s = d.fit(PW, bot_y - top_y - ch - 24, 6)
    oy += top_y + ch + 12
    svg = d.svg(ox, oy, s, sel)
    B = 'B' if two_boxes else 'A'
    tops = [(6, 'guide', 'Guide camera', 'guide', 'A', True, 'ASI462MM &#183; 32/120', 'star SNR 41'),
            (182, 'cameraB', 'Camera B', 'camera', B, False, 'ASI2600MM &#183; OIII', '&minus;10.0 &deg;C &#183; 34 of 60'),
            (358, 'wheelB', 'Wheel B', 'wheel', B, False, 'EFW 7 &#183; OIII', 'slot 7'),
            (534, 'focuserB', 'Focuser B', 'focuser', B, False, 'EAF &#183; 11 240', 'autofocus 22:02')]
    bots = [(6, 'mount', 'Mount', 'mount', 'A', True, 'AM5 &#183; tracking', 'flip 01:12'),
            (182, 'focuser', 'Focuser A', 'focuser', 'A', True, 'EAF &#183; 12 480', 'autofocus 22:02'),
            (358, 'wheel', 'Wheel A', 'wheel', 'A', True, 'EFW 7 &#183; Ha', 'slot 5'),
            (534, 'camera', 'Camera A', 'camera', 'A', True, 'ASI2600MM &#183; Ha', '&minus;10.0 &deg;C &#183; 34 of 60')]
    boxes = ''; lead = ''
    for row, items in ((0, tops), (1, bots)):
        for x, part, t, icn, L, M, s1, m1 in items:
            y = top_y if row == 0 else bot_y
            bad = bad_b and L == 'B' and two_boxes
            if bad: s1 = 'not answering since 22:33'; m1 = 'its box is not reachable'
            boxes += co(x, y, t, icn, L if two_boxes else '', M, s1, m1, sel == part, bad)
            if part in d.anch:
                ax, ay = d.anch[part]; ax = ox + ax * s; ay = oy + ay * s
                bxp = x + 84; byp = y + ch if row == 0 else y
                c = 'sel' if part == sel else ''
                lead += f'<path class="cl {c}" d="M{bxp} {byp} L{ax:.1f} {ay:.1f}"/><circle class="ca {c}" cx="{ax:.1f}" cy="{ay:.1f}" r="3.2"/>'
    tags = ''
    for part, lab in ((('box', 'A'), ('boxB', 'B')) if two_boxes else (('box', 'box'),)):
        if part in d.anch:
            ax, ay = d.anch[part]
            tags += f'<span class="dimtag" style="left:{ox+ax*s-4:.0f}px;top:{oy+ay*s-18:.0f}px;font-weight:800;font-size:12px">{lab}</span>'
    return f'<div class="rigwrap" style="width:{PW}px;height:{PH}px;flex:none"><svg viewBox="0 0 {PW} {PH}">{svg}{lead}</svg>{boxes}{tags}</div>'

def topo_svg(lost=False, one=False):
    if one:
        return ('<svg class="topo" viewBox="0 0 330 96"><rect class="m" x="30" y="14" width="270" height="62" rx="8"/>'
                '<text x="165" y="38" text-anchor="middle">garden-pi</text><text class="f" x="165" y="56" text-anchor="middle">mount, guide, camera A and camera B</text></svg>')
    lc = 'lost' if lost else ''
    return (f'<svg class="topo" viewBox="0 0 330 96"><rect class="m" x="6" y="14" width="128" height="62" rx="8"/><rect x="196" y="14" width="128" height="62" rx="8"/>'
            f'<line class="{lc}" x1="134" y1="45" x2="196" y2="45"/><text class="f" x="165" y="38" text-anchor="middle">{"lost 22:33" if lost else "cable 2 ms"}</text>'
            '<text x="70" y="36" text-anchor="middle">A &#183; garden-pi</text><text class="f" x="70" y="54" text-anchor="middle">master</text><text class="f" x="70" y="68" text-anchor="middle">212 GB free</text>'
            f'<text x="260" y="36" text-anchor="middle">B &#183; garden-pi-2</text><text class="f" x="260" y="54" text-anchor="middle">head</text><text class="f" x="260" y="68" text-anchor="middle">{"last seen 22:33" if lost else "186 GB free"}</text></svg>')

def joined_card(one=False):
    if one:
        body = (topo_svg(one=True) + '<dl class="kv"><dt>Camera A</dt><dd>main, blue port 1</dd><dt>Camera B</dt><dd>main 2, blue port 2 (its own USB controller)</dd>'
                '<dt>Frames</dt><dd>both on garden-pi&#39;s drive, one folder per camera</dd><dt>Together</dt><dd>start at once, one dither, one flip</dd></dl>'
                '<div class="why">Two imaging cameras on one box: no link, no pairing, no box letters. Heads A and B are the two cameras.</div>'
                '<div class="btnrow"><button>Move camera B to another box&#8230;</button></div>')
        return card('Two cameras, one box', body, ('2 cameras', 'ok'))
    body = (topo_svg() + '<dl class="kv"><dt>Box A</dt><dd>mount, night, guiding, dithers, flip, clock</dd><dt>Box B</dt><dd>camera, wheel, focuser of head B</dd>'
            '<dt>Frames</dt><dd>each box keeps its own; nothing is copied</dd><dt>Clock</dt><dd>B is +0.4 ms against A</dd></dl>'
            '<div class="why">B never moves the mount. If B stops answering, A goes on with head A; B finishes the frame it has.</div>'
            '<div class="btnrow"><button>Add a head&#8230;</button><button>Split the scope&#8230;</button></div>')
    return card('Joined scope', body, ('2 boxes', 'ok'))

def joined_top(rb_sub='ASI2600MM x 2 &#183; AM5 &#183; boxes A + B'):
    return lib.topbar('22:31', NOW, rig='Twin Askar', sub=rb_sub, rig_multi=True, clock_note=CLOCK)

RB_J = lib.runbar('Running', 'run', 'Twin Askar &#183; 1 Rosette Nebula &#183; A Ha 34 of 60 &#183; B OIII 34 of 60', 'Ends 02:55 &#183; dither every 3, both heads wait &#183; flip 01:12',
                  '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', 57)

def p06():
    insp_cam = card('Camera B', f'<div class="ihead" style="display:flex;gap:8px;align-items:center">{bx("B")}<b>ASI2600MM Pro</b><span class="why">on garden-pi-2</span></div>'
                    '<dl class="kv"><dt>Cooler</dt><dd>&minus;10.0 &deg;C &#183; 41 %</dd><dt>Gain</dt><dd>100 (from the plan)</dd><dt>Saves to</dt><dd>garden-pi-2: USB drive, 186 GB free</dd></dl>'
                    '<div class="btnrow"><button>Open on garden-pi-2</button></div>', ('Exposing', 'run'))
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col"><section class="card grow"><header><h3>Rig</h3><span class="why">two tubes, one mount</span><span class="menu">&#8943;</span></header>{dual_panel(True, "cameraB")}</section></div><div class="col">{joined_card()}{insp_cam}</div></div>'
    d1 = f'<div class="dev ipadl touch">{joined_top()}<div class="app">{rail("equipment")}<div class="wsp" style="grid-template-rows:1fr">{ws}</div></div>{RB_J}<div class="stat"><span class="ok">Nothing needs you.</span><span style="flex:1"></span><span>v0.33.0</span></div></div>'
    ws2 = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col"><section class="card grow"><header><h3>Rig</h3><span class="why">two tubes, one mount, one box</span><span class="menu">&#8943;</span></header>{dual_panel(False)}</section></div><div class="col">{joined_card(one=True)}</div></div>'
    d2 = f'<div class="dev ipadl touch">{joined_top("ASI2600MM x 2 &#183; AM5 &#183; garden-pi")}<div class="app">{rail("equipment")}<div class="wsp" style="grid-template-rows:1fr">{ws2}</div></div>{RB_J}<div class="stat"><span class="ok">Nothing needs you.</span><span style="flex:1"></span><span>v0.33.0</span></div></div>'
    return d1, d2

# ---------------------------------------------------------------- 07 joined Monitor: two pictures and the time line that shows they move together
T0, T1 = 21.92, 22.62  # 21:55 .. 22:37
def tx(t): return (t - T0) / (T1 - T0) * 100

def together(lost=False):
    now = 22.6 if lost else NOW
    exp = 300 / 3600; dither = 40 / 3600; gap = 6 / 3600
    rows = {'A': '', 'B': ''}; qw = ''; mk = ''
    t = 21.93; i = 28; k = 0
    while t < T1:
        for L, f in (('A', 'Ha'), ('B', 'O')):
            start = t + (0.0002 if L == 'B' else 0)
            if start >= now: continue
            end = min(start + exp, now)
            if lost and L == 'B' and start > 22.55: continue
            if lost and L == 'B' and end > 22.55:
                rows[L] += f'<i class="miss" style="left:{tx(start):.1f}%;width:{tx(T1)-tx(start):.1f}%">{i} and on: not taken, box B not answering since 22:33</i>'
                continue
            col = 'var(--fHa)' if f == 'Ha' else 'var(--fO)'
            rows[L] += f'<i style="left:{tx(start):.2f}%;width:{tx(end)-tx(start)-.4:.2f}%;background:{col}">{i if end - start > .02 else ""}</i>'
        t += exp + gap; i += 1; k += 1
        if k % 3 == 0 and t < T1:
            qw += f'<div class="qw" style="left:calc(86px + (100% - 86px) * {tx(t)/100:.4f});width:calc((100% - 86px) * {(tx(t + dither) - tx(t))/100:.4f})"></div>'
            qw += f'<span class="qlab" style="left:calc(86px + (100% - 86px) * {tx(t + dither/2)/100:.4f})">dither {9 + k//3}</span>'
            mk += f'<b class="mk" style="left:{tx(t + 0.002):.1f}%;color:var(--info)">&#9670;</b>'
            t += dither
    gv = [abs(v) * .6 + .25 for v in walk(140, 9, .18, .75)]
    gsvg = '<svg viewBox="0 0 1000 28" preserveAspectRatio="none">' + series(gv[:int(140 * tx(now) / 100)], 1000 * tx(now) / 100, 28, 0, 1.6, 'stroke="var(--info)" stroke-width="1.4" vector-effect="non-scaling-stroke"') + '</svg>'
    ax = ''.join(f'<b style="left:{tx(h + m/60):.1f}%">{h:02d}:{m:02d}</b>' for h, m in ((22, 0), (22, 10), (22, 20), (22, 30)))
    lane = lambda name, inner: f'<div class="lane"><span>{name}</span><div class="lt">{inner}</div></div>'
    b_name = f'{bx("B")} OIII' + (' <span style="color:var(--bad)">&#10005;</span>' if lost else '')
    body = (lane(f'{bx("A", True)} Ha', rows['A']) + lane(b_name, rows['B']) + lane('Guiding', gsvg) + lane('Mount', mk)
            + f'<div class="tax"><span></span><div class="lt">{ax}</div></div>{qw}'
            + f'<div class="nowl" style="left:calc(86px + (100% - 86px) * {tx(now)/100:.4f})"></div>')
    return f'<div class="lanes">{body}</div>'

def head_pic(L, f, kind, seed, w, h, lost=False, later=False):
    pic = picture(w, h, kind, seed=seed, uid='h' + L + ('x' if lost else ''), nstars=int(w * h / 700))
    chip = lambda hh, c='': f'<span class="chip {c}">{hh}</span>'
    stale = '<div class="stale"></div>' if lost else ''
    master = L == 'A'
    cnt = '35' if later else '34'
    tl = chip(f'{bx(L, master)}{fl(f)} {cnt} of 60 &#183; 300 s')
    tr = chip('last frame 22:32' if lost else ('HFR 2.2 px' if L == 'A' else 'HFR 2.4 px'), 'warn' if lost else '')
    bl = chip(f'{ic("drive","s")}{"garden-pi" if L == "A" else "garden-pi-2"} &#183; {"212" if L == "A" else "186"} GB')
    title = f'Head {L} &#183; {"Ha" if f == "Ha" else "OIII"}'
    extra = '<span class="badge bad" style="margin-right:6px">' + ic('x') + 'not answering</span>' if lost else ''
    return (f'<section class="card grow"><header><h3>{title}</h3>{extra}<span class="menu">&#8943;</span></header><div class="pic">{pic}{stale}'
            f'<div class="ov" style="left:8px;top:8px">{tl}</div><div class="ov" style="right:8px;top:8px">{tr}</div><div class="ov" style="left:8px;bottom:8px">{bl}</div></div></section>')

def p07(lost=False):
    pics = f'<div class="pair" style="flex:1">{head_pic("A", "Ha", "rosette", 4, 360, 300, False, lost)}{head_pic("B", "O", "rosette", 5, 360, 300, lost)}</div>'
    sub = ('Head B stopped answering at 22:33, after it saved frame 34: frame 35 is not taken on B. A goes on; B joins at the next start when it is back.' if lost
           else 'Both heads start together; a dither waits for both to close (hatched), then both start again.')
    tl = card('Together', together(lost) + f'<div class="why">{sub}</div>', menu=False)
    left = f'<div class="col">{pics}{tl}</div>'
    tonight = card('Tonight', strip(SC[1]['bars'], SC[1]['flips'], h=58) + f'<dl class="kv"><dt>Next</dt><dd>dither 12 at 22:42</dd><dt>Then</dt><dd>flip at 01:12, {num(2)} Cone at 03:00</dd></dl>')
    guide = card('Guiding', '<div class="big"><b>0.48&Prime;</b><span>RMS</span></div><div class="why">One guider, on box A: ASI462MM on the guide scope. Both heads are guided by it.</div>', ('Guiding', 'run'))
    if lost:
        boxes = card('Boxes', topo_svg(lost=True) + '<div class="warnline">Head B not answering since 22:33. The night goes on with head A.</div>'
                     '<div class="btnrow fill"><button>Wait for B</button><button class="pri">Go on without B</button></div>'
                     '<div class="why">Going on is what happens by itself after 5 min (the plan&#39;s rule). B finishes and keeps the frame it was taking.</div>', ('Needs you', 'need'))
    else:
        boxes = card('Boxes', topo_svg() + '<div class="okline">&#10003; In step: last start 22:27:44, B 0.7 s after A.</div>', ('2 boxes', 'ok'))
    right = f'<div class="col">{tonight}{guide}{boxes}</div>'
    ws = f'<div class="ws" style="grid-template-columns:1fr 352px">{left}{right}</div>'
    rb = RB_J
    st = '<div class="stat"><span class="ok">Nothing needs you.</span><span style="flex:1"></span><span>v0.33.0</span></div>'
    top = joined_top()
    if lost:
        rb = lib.runbar('Needs you', 'need', 'Twin Askar &#183; 1 Rosette Nebula &#183; A Ha 35 of 60 &#183; B not answering', 'Going on with head A at 22:38 unless you choose',
                        '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', 57)
        st = '<div class="stat"><span class="warn">Head B (garden-pi-2) not answering since 22:33</span><span style="flex:1"></span><span>v0.33.0</span></div>'
        top = lib.topbar('22:36', 22.6, rig='Twin Askar', sub='ASI2600MM x 2 &#183; AM5 &#183; boxes A + B', rig_multi=True, clock_note='',
                         right_extra=f'<span class="trouble">{ic("link","s")}Box B not answering</span>')
    return f'<div class="dev ipadl touch">{top}<div class="app">{rail("monitor")}<div class="wsp" style="grid-template-rows:1fr">{ws}</div></div>{rb}{st}</div>'

# ---------------------------------------------------------------- 08 joined: the night (a row per head) and where the files are
def p08():
    def blk(L, f, d, n, s, goal):
        return (f'<div class="blk" style="grid-template-columns:62px 1fr 110px 74px"><span style="display:flex;gap:4px;align-items:center">{bx(L, L=="A")}{fl(f)}</span>'
                f'<span class="prog"><i style="width:{d/n*100:.0f}%"></i></span><span class="n">{d} of {n} &#183; {s} s</span><span class="n" style="font-size:11.5px;color:var(--faint)">goal {goal} h</span></div>')
    t1 = (f'<div class="tgt sel"><div class="hd">{num(1)}<b>Rosette Nebula</b><span class="why">NGC 2244</span><span class="when">{badge("Now", "run")} 19:12 to 02:55</span></div>'
          + blk('A', 'Ha', 34, 60, 300, 6) + blk('B', 'O', 34, 60, 300, 6)
          + '<div class="why" style="padding-left:32px">Together: both heads start at once &#183; one dither every 3 &#183; B uses the same seconds, its own gain</div></div>')
    t2 = (f'<div class="tgt"><div class="hd">{num(2)}<b>Cone Nebula</b><span class="why">NGC 2264</span><span class="when">{badge("Planned")} 03:00 to 06:10</span></div>'
          + blk('A', 'Ha', 0, 36, 300, 3) + blk('B', 'S', 0, 36, 300, 3) + '</div>')
    night = (f'<section class="card grow"><header><h3>Night</h3><span class="why">2 targets &#183; 2 heads &#183; 192 frames</span><span class="menu">&#8943;</span></header>'
             f'<div class="bd" style="gap:8px">{strip(SC[1]["bars"], SC[1]["flips"], h=58)}'
             '<div class="step"><b>Start</b>cool both cameras to &minus;10 &deg;C &#183; wait for dark</div>' + t1 + t2 +
             '<div class="step"><b>End</b>at 06:31 or when done &#183; park &#183; both coolers off</div>'
             '<div class="step"><b>All night</b>guide on A &#183; dither every 3, both wait &#183; autofocus each head every 60 min, one at a time while the other waits</div></div></section>')
    insp = card('Head B in this target', f'<div style="display:flex;gap:8px;align-items:center">{bx("B")}{fl("O")}<b>OIII</b><span class="why">on garden-pi-2</span></div>'
                '<div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:8px"><div class="field">Seconds<span class="inp lock" style="border-style:dashed;color:var(--disabled-fg)">300</span></div>'
                '<div class="field">Frames<span class="inp">60</span></div><div class="field">Gain<span class="inp">100</span></div></div>'
                '<div class="why">Seconds follow head A: the heads start and stop together. For a different length, make head B free (Advanced).</div>'
                '<details class="adv"><summary>Advanced <span>in step with A</span></summary></details>', menu=False)
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night}</div><div class="col">{insp}</div></div>'
    d1 = f'<div class="dev ipadl touch">{joined_top()}<div class="app">{rail("sequence")}<div class="wsp" style="grid-template-rows:1fr">{ws}</div></div>{RB_J}<div class="stat"><span class="ok">Nothing needs you.</span><span style="flex:1"></span><span>v0.33.0</span></div></div>'
    data = [(28, '21:55:48', 9, '0.46'), (29, '22:00:54', 9, '0.45'), (30, '22:06:00', 9, '0.50'), (31, '22:11:46', 10, '0.47'), (32, '22:16:52', 10, '0.44'),
            (33, '22:21:58', 10, '0.49'), (34, '22:27:44', 11, '0.51'), (35, '22:32:50', 11, '0.48'), (36, '22:37:56', 11, '0.46'), (37, '22:43:42', 12, '0.47')]
    cols = ''
    for g, t, dth, rms in data:
        sep = ' dsep' if g in (31, 34, 37) else ''
        tha = f'<div class="th">{picture(96, 58, "rosette", seed=4, uid=f"ga{g}", nstars=14)}</div>'
        thb = ('<div class="th miss">not taken</div>' if g == 35 else f'<div class="th">{picture(96, 58, "rosette", seed=5, uid=f"gb{g}", nstars=14)}</div>')
        cols += (f'<div class="g{sep}" style="padding-left:4px"><b style="color:var(--fg)">g{g:04d}</b><span>{t[:5]}</span>{tha}<div class="q"></div>{thb}'
                 f'<div class="q" style="{"background:transparent" if g == 35 else ""}"></div><span>dither {dth}</span><span>{rms}&Prime;</span></div>')
    lab = f'<div class="g" style="justify-content:flex-start;gap:4px"><b>&nbsp;</b><span>&nbsp;</span><div style="height:58px;display:grid;place-items:center">{bx("A", True)}</div><div style="height:4px"></div><div style="height:58px;display:grid;place-items:center">{bx("B")}</div></div>'
    film = f'<div class="film2" style="grid-template-columns:28px">{lab}{cols}</div>'
    rows = ''
    for g, t, dth, rms in data[3:9]:
        bcell = '<span style="color:var(--warn)">not taken: B was not answering</span>' if g == 35 else '<span class="tick">&#10003;</span> 52 MB' + (' &#183; B back' if g == 36 else '')
        rows += f'<tr><td>g{g:04d}</td><td>{t}</td><td class="n">{dth}</td><td class="n">{rms}&Prime;</td><td><span class="tick">&#10003;</span> 52 MB</td><td>{bcell}</td></tr>'
    files = ('<table class="maptbl files"><tr><th>Group</th><th>Start</th><th>Dither</th><th>Guide</th><th>' + bx('A', True) + ' Ha on garden-pi</th><th>' + bx('B') + ' OIII on garden-pi-2</th></tr>' + rows + '</table>')
    files = film + files
    where = card('Where the files are', '<dl class="kv"><dt>' + bx('A', True) + '</dt><dd>garden-pi: 37 Ha frames, 1.9 GB, SD card</dd><dt>' + bx('B') + '</dt><dd>garden-pi-2: 36 OIII frames, 1.9 GB, USB drive</dd></dl>'
                 '<div class="btnrow"><button>' + ic('download', 's') + 'Download from A</button><button>' + ic('download', 's') + 'Download from B</button><button class="ghost">The night&#39;s list (JSON)</button></div>'
                 '<div class="why">Each box sends its own files. The list names every frame, its box and its group, so a stacking program pairs them.</div>', menu=False)
    ws2 = (f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{card("Rosette Nebula tonight, by group", files + "<div class=why>A group is one start of both heads: same pointing, same dither, same guiding. Dotted line: a dither. Frames of the same group pair; the group number is in each file&#39;s header and in each box&#39;s list of the night.</div>", menu=True, cls="grow")}</div>'
           f'<div class="col">{where}</div></div>')
    rb8 = RB_J.replace('A Ha 34 of 60 &#183; B OIII 34 of 60', 'A Ha 37 of 60 &#183; B OIII 37 of 60')
    top8 = lib.topbar('22:45', 22.75, rig='Twin Askar', sub='ASI2600MM x 2 &#183; AM5 &#183; boxes A + B', rig_multi=True, clock_note=CLOCK)
    d2 = f'<div class="dev ipadl touch">{top8}<div class="app">{rail("review")}<div class="wsp" style="grid-template-rows:1fr">{ws2}</div></div>{rb8}<div class="stat"><span class="ok">Nothing needs you.</span><span style="flex:1"></span><span>v0.33.0</span></div></div>'
    return d1, d2

# ---------------------------------------------------------------- 09 phone: the scopes ordered by need, one scope's Glance, the joined Glance
def phone(dest, title, sub, screen, rb, statline):
    tabs = [('Glance', 'monitor'), ('Live', 'camera'), ('Run', 'sequence'), ('Alerts', 'alert'), ('Scopes', 'scopes'), ('More', 'chev')]
    pb = ''.join(f'<a class="{"on" if n == dest else ""}">{ic(i)}<span>{n}</span></a>' for n, i in tabs)
    tb = (f'<header class="top2" style="height:48px"><span class="logo"><i></i></span><span class="rig multi"><b style="display:flex;align-items:center;gap:4px">{title}{ic("chev","s")}</b><span>{sub}</span></span><span class="grow"></span>'
          f'<span class="ico">{ic("help")}</span><span class="ico">{ic("gear")}</span></header>')
    return (f'<div class="dev phone touch" style="display:inline-grid;vertical-align:top;margin-right:18px">{tb}<div class="pscreen">{screen}</div>{rb}'
            f'<footer class="stat"><span>{statline}</span></footer><nav class="pbar">{pb}</nav></div>')

def p09():
    def prow(s):
        col = {'need': 'var(--warn)', 'run': 'var(--accent)', 'off': 'var(--faint)'}[s['st'][1]]
        sub = s['line'] if s['cls'] == 'need' or s.get('solar') or s['cls'] == 'off' else f'{s["now"][1]} &#183; {s["now"][2]} {s["now"][3]}'
        pr = '' if s.get('solar') else f'<span class="prog" style="display:block;margin-top:4px"><i style="width:{s["prog"]}%"></i></span>'
        return (f'<div class="row{" sel" if s["cls"] == "need" else ""}" style="align-items:flex-start;{"opacity:.62" if s["cls"]=="off" else ""}"><span style="width:64px;height:30px;position:relative;flex:none;margin-top:2px">{thumb(s["kind"], 64, 30)}</span>'
                f'<div class="nm"><b style="display:flex;gap:6px;align-items:center">{s["name"]}<span style="margin-left:auto">{badge(*s["st"])}</span></b>'
                f'<span style="white-space:normal;display:block;{"color:var(--warn)" if s["cls"]=="need" else ""}">{sub}</span>{pr}</div></div>')
    lst = ''.join(prow(s) for s in SC) + f'<button class="ghost" style="justify-content:flex-start">{ic("plus","s")}Add a scope</button>'
    p1 = phone('Scopes', 'All scopes', '5 &#183; 1 needs you', lst, '', 'Alert sent 22:09')
    gl = (card('C11', '<div style="display:flex;gap:8px;align-items:center">' + badge('Needs you', 'need') + '<b>Guiding lost 22:09</b></div>'
               '<div class="why">No guide star (cloud?). Waiting 4 of 15 min; then it skips to M 97. The mount keeps tracking.</div>'
               '<div class="btnrow fill"><button class="stopm">Stop motion</button><button>Pause</button></div><div class="btnrow fill"><button>Skip target</button><button>More</button></div>', menu=False)
          + card('The night', strip(SC[0]['bars'], SC[0]['flips'], h=50, hold=SC[0]['hold']) + f'<dl class="kv"><dt>Now</dt><dd>{num(1)} Crab, L 12 of 90</dd><dt>Then</dt><dd>{num(2)} M 97</dd><dt>Sensor</dt><dd>&minus;10.0 &deg;C</dd></dl>', menu=False))
    rb2 = '<div class="runbar" style="height:auto;padding:8px 10px">' + badge('Needs you', 'need') + '<div class="what" style="flex:1"><b>C11 &#183; waiting for the guide star</b><span>4 of 15 min</span></div></div>'
    p2 = phone('Glance', 'C11', 'dome-nuc &#183; 22:31', gl, rb2, 'Opened from the alert')
    jg = (card('Twin Askar', '<div style="display:flex;gap:8px;align-items:center">' + badge('Running', 'run') + f'<b>{num(1)} Rosette Nebula</b></div>'
               f'<div class="now" style="display:flex;gap:6px;align-items:center;font-size:13px">{bx("A", True)}{fl("Ha")}<span>34 of 60</span><span class="prog" style="flex:1"><i style="width:57%"></i></span></div>'
               f'<div class="now" style="display:flex;gap:6px;align-items:center;font-size:13px">{bx("B")}{fl("O")}<span>34 of 60</span><span class="prog" style="flex:1"><i style="width:57%"></i></span></div>'
               '<div style="display:grid;grid-template-columns:1fr 1fr;gap:6px">'
               + ''.join(f'<div class="picbox" style="height:92px">{picture(170, 92, "rosette", seed=sd, uid="ph" + L, nstars=20)}<span class="chip" style="position:absolute;left:4px;top:4px;min-height:24px;padding:0 7px;z-index:4">{bx(L, L == "A")}{fl(f)}</span></div>' for L, f, sd in (("A", "Ha", 4), ("B", "O", 5)))
               + '</div>'
               '<dl class="kv"><dt>Guiding</dt><dd>0.48&Prime; on box A</dd><dt>Boxes</dt><dd>A and B in step, cable 2 ms</dd><dt>Next</dt><dd>dither 12 at 22:42, flip 01:12</dd></dl>'
               '<div class="btnrow fill"><button class="stopm">Stop motion</button><button>Pause</button></div>', menu=False)
          + card('The night', strip(SC[1]['bars'], SC[1]['flips'], h=50), menu=False))
    rb3 = '<div class="runbar" style="height:auto;padding:8px 10px">' + badge('Running', 'run') + '<div class="what" style="flex:1"><b>Twin Askar &#183; A 34/60 &#183; B 34/60</b><span>ends 02:55</span></div></div>'
    p3 = phone('Glance', 'Twin Askar', 'boxes A + B &#183; 22:31', jg, rb3, 'Nothing needs you.')
    return '<div style="padding:10px 22px">' + p1 + p2 + p3 + '</div>'

# ---------------------------------------------------------------- 01 recovered: what was decided and drawn
def p01():
    rows = [
        ('2026-12-14', 'deep-sky-idea, section "Several scopes at once"', 'Two modes: a multi-headed scope (several boxes as one instrument) and several independent scopes on one dashboard.', 'Kept'),
        ('2026-12-14', 'architecture proposal rev. 3, section 4', 'Owner&#39;s order: one box &#8594; the fleet of independent scopes (possibly at several sites) &#8594; a guide box only if still wanted &#8594; joined heads only if hardware appears. Never a Pi per device.', 'Kept'),
        ('2026-12-14', 'same, 4.1 and 4.8', 'Every box records locally; the user collects the frames from each box. Coordination is for the capture only; boxes share ids (session, barrier, dither) so a tool pairs the files.', 'Kept'),
        ('2026-12-14', 'same, 4.2 to 4.7', 'Joined scope: the master owns the mount, the sequence, guiding, dithers, flips and the clock; heads never move the mount. A link over the HTTP server (one WebSocket, dialled by the master); exposure barriers and quiet windows; failure table.', 'Kept, redrawn'),
        ('2026-12-14', 'same, 5.1 to 5.4', 'Across scopes the page aggregates: it connects to each box directly with a token per box; a glance object per box; fleet list on the device; security edges (origins, pinning, epoch in requests).', 'Kept; most of the security is now built'),
        ('2026-12-14', 'UI top level 5.1 to 5.4 + 23-frame design canvas (claude.ai artifact, owner only)', 'Drawn: Fleet-Desktop, Fleet-Phone, Scope-Switcher, Joined-Topology, Joined-Degraded (plus shell, remote seat, mode choice). Cards with RMS sparkline, alerts column, Open / Pause; joined: topology panel with node boxes, sync group table, lost-node choices.', 'Redrawn here in the 2026-12-22 language'),
        ('2026-12-14', 'UI review F44, F61g, F61r, F86', 'Fleet not a rail item; reconnection rules; a fleet action needs a named box; a wrong-scope action is the worst mis-tap: name the scope when acting.', 'Applied'),
        ('2026-12-21', 'cohesion mockups, 14-settings and the phone', 'Settings drops "Scopes" until the fleet exists; the phone has a Scopes tab.', 'Applied'),
        ('2026-12-22', 'visual mockups, 02-topbar', 'Two boxes: the rig name gets a border and a chevron and opens the switcher (rig, camera, mount, box name).', 'Used as the switcher'),
    ]
    tr = ''.join(f'<tr><td>{a}</td><td>{b}</td><td>{c}</td><td>{d}</td></tr>' for a, b, c, d in rows)
    old = ('<div class="bgrid two" style="display:grid;grid-template-columns:1fr 1fr;gap:12px"><div class="spec"><h2>The 2026-12-14 drawings, in words (the canvas is not in the repository)</h2><ul style="margin:0;padding-left:16px;font-size:12.5px;color:var(--muted)">'
           '<li><b>Fleet-Desktop</b>: five cards (North pier, Roof east, Twin RASA joined, Club C14 unreachable, astropi solar); each: kind chip, link chip, target and step, last still, RMS sparkline, sensor, sky, worst alert, Open / Pause&#8230;; an alerts column with push routing.</li>'
           '<li><b>Fleet-Phone</b>: a list ordered by need, tabs Glance, Live, Run, Alerts, Scopes.</li>'
           '<li><b>Scope-Switcher</b>: the scope name with a state dot and "joined, 3 boxes"; a list, All scopes, Add a scope.</li>'
           '<li><b>Joined-Topology</b>: three boxes (master with mount and guide loop, imaging head, guide head), storage per box, clock offsets, sync group by barrier.</li>'
           '<li><b>Joined-Degraded</b>: the guide head lost; choices: use A&#39;s camera as guide, continue unguided (30 s max), wait.</li></ul></div>'
           '<div class="spec"><h2>What changes in this redraw</h2><ul style="margin:0;padding-left:16px;font-size:12.5px;color:var(--muted)">'
           '<li>Each card shows <b>the rig drawing</b> and <b>tonight&#39;s strip</b> (numbered target bars, flips, now) instead of generic rows; the last frame is a real thumbnail with its age.</li>'
           '<li>No Pause on the card: Open is the one action (a fleet card acted on the wrong box in review F61r/F86); rescue is in the scope&#39;s own run bar and phone Glance, which name the scope.</li>'
           '<li>The switcher is the approved rig name in the top bar, not a new control.</li>'
           '<li>Joined: the topology boxes become <b>the rig drawing with a box letter on every device</b>, and the sync group table becomes <b>a time line of both cameras</b> with the dither windows.</li>'
           '<li>The guide head (topology A) is left out (deferred by the owner); the cheapest joined scope, <b>two cameras on one box</b>, is drawn next to two boxes.</li></ul></div></div>')
    return (f'<div class="boardw"><h1 style="font-size:19px;margin:0">Several telescopes: what was decided and what was drawn</h1>'
            f'<table class="maptbl"><tr><th>Date</th><th>Where</th><th>What</th><th>Now</th></tr>{tr}</table>{old}</div>')

def p_index():
    items = NAV[1:]
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in items)
    body = (f'<div class="boardw"><h1 style="font-size:20px;margin:0">Deep sky: several telescopes, 2026-12-23</h1>'
            '<p style="color:var(--muted);margin:0">Proposed, not approved. The fleet of independent scopes and the joined scope, redrawn from the 2026-12-14 design in the approved 2026-12-22 language. iPad landscape 1180 x 820, laptop 1280 x 800, phone 390 x 844; night and strict red (button at the foot). Invented boxes, rigs, times and frames. Dashed ember outlines mark what is new.</p>'
            f'<div class="map-index">{cards}</div></div>')
    html = _page('Several telescopes', body, '').replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is new</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, 'index.html'), 'w').write(html)

# ---------------------------------------------------------------- pages
write('01-recovered.html', 'What was decided and drawn', p01(), '<p>Sources: docs/project/deep-sky-idea-2026-12-14.md, deep-sky-architecture-proposal-2026-12-14.md (sections 4, 5), deep-sky-architecture-review-2026-12-14.md (finding 1), deep-sky-ui-top-level-2026-12-14.md (section 5), deep-sky-ui-review-2026-12-14.md, event-system-and-security-2026-12-14.md, the 2026-12-14 design canvas (claude.ai artifact, private).</p>')

write('02-fleet-ipad.html', 'All scopes on an iPad', frames(('All scopes, 22:31. Each card: the rig drawing, the last frame with its age, what it takes now, guiding RMS (the one big number), sensor and drive, tonight&#39;s strip, the sentence that matters, Open. Order: needs you, running, offline; the solar box is a line on the right.', p02())),
      """<h2>What it is for</h2><p>"Do I need to get up, and which scope?" in one look, for several scopes that have nothing to do with each other except their owner (at home, at a club, at another site over Tailscale).</p>
<h2>Rules</h2><ul>
<li>The page connects to <b>each box directly</b> with that box's key; no box knows about the others and no box is a single point of failure for the view. A box that does not answer is a dimmed card with "No answer since 22:25" and what it said last (<b>the box carries on</b>).</li>
<li>One action per card: <b>Open</b> (ember only on the card that needs you). Pause, Park and Stop motion live in the scope's own run bar and Glance, which name the scope (review F61r, F86).</li>
<li>No rail and no run bar on this screen: it is above the workspaces. The top bar's rig slot says "All scopes" and is the switcher.</li>
<li>Alerts: each box's journal, warn and up, merged by time on this device; routing in Settings &gt; Alerts.</li></ul>""")

write('03-fleet-laptop.html', 'All scopes on a laptop', frames(('Laptop 1280 x 800: four cards in a row and the night of every scope on one time line (the Logs lane style): flips, holds, and the hatched plan of a box not heard from.', p03())),
      '<h2>Notes</h2><ul><li>The time line is the same component as Logs and the night strip, one lane per scope, so a clash (two flips at once, a box silent since 22:25) shows as shapes.</li><li>Cards are the iPad ones without the strip labels. A fleet of more than eight: the lanes stay, the cards scroll inside their row.</li></ul>')

d1, d2 = p04()
write('04-switch.html', 'Switching scopes, and acting on the right one', frames(('On Askar V80&#39;s Monitor: the rig name opens the switcher (approved top bar). A quiet chip says another scope needs you.', d1),
      ('On C11: an action that moves names the scope in its question and its button.', d2)),
      """<h2>Rules</h2><ul><li>With two or more scopes the run bar starts with the rig name, and every question that moves or ends something names the scope in the title and in the button ("Park C11").</li>
<li>Stop motion never asks (unchanged) and always acts on the scope on screen.</li><li>A chip in the top bar tells you when <b>another</b> scope needs you; tapping it switches.</li><li>Switching opens the other box's own screen with its own connection; this box's page stays the host.</li></ul>""")

dev5, board5 = p05()
write('05-add-scope.html', 'Adding a scope', frames(('Step 2 of 3, on the iPad.', dev5), ('The three steps.', board5)),
      """<h2>Rules</h2><ul><li>The box serving the page lists boxes it hears on the network (it already announces itself; listening is new). A box at another site is typed by its Tailscale name.</li>
<li>Pairing reuses the built 6-digit code of Settings &gt; Security &gt; Add a device. The new box gets a key with a role; it also lets pages from this box talk to it (its allowed origins), so nobody types an origin.</li>
<li>Watch only needs a new role (Observer, reserved in ADR 0065 for this work).</li><li>Removing a scope from the list touches nothing on that box; revoking is on that box's Security page.</li></ul>""")

j1, j2 = p06()
write('06-joined-equipment.html', 'Joined scope: the rig', frames(('Two boxes: every device carries the letter of the box it is plugged into; A (ember) is the master and owns the mount.', j1),
      ('One box, two cameras: the same drawing; with one box there are no box letters. No link, no pairing.', j2)),
      """<h2>Rules</h2><ul><li>Joined means one mount and two imaging cameras (or more). The master owns the mount, the night, guiding, dithers, flips and the clock; a head never moves the mount.</li>
<li>Every box records its own frames on its own drive; nothing is copied between boxes (owner, 2026-12-14).</li>
<li>The guide box (topology A) is not drawn: deferred by the owner.</li></ul>""")

write('07-joined-monitor.html', 'Joined scope: Monitor', frames(('Both heads in step at 22:31: two pictures, and the time line of both cameras with the dither windows.', p07()),
      ('22:36: box B stopped answering. B&#39;s picture dims with the time of its last frame; its lane shows what is not taken; A goes on.', p07(lost=True))),
      """<h2>Rules</h2><ul><li>Dither coordination is a picture: a hatched window across both lanes, from the moment both shutters are closed to the end of the settle.</li>
<li>A lost head: the night goes on with the other head after 5 min (the plan's rule), or at once with "Go on without B"; B finishes and keeps the frame it was taking, and joins at the next start when it is back.</li>
<li>A lost master: the heads finish their frame and wait; the mount keeps tracking; nothing moves.</li></ul>""")

n1, n2 = p08()
write('08-joined-night.html', 'Joined scope: the plan and the files', frames(('Sequence: a row per head in each target; head B follows A&#39;s seconds, its own frames and gain.', n1),
      ('Review: frames by group (one start of both heads), where each file is, a download per box.', n2)),
      '<h2>Rules</h2><ul><li>A group is one start of both heads: same pointing, same dither, same guiding. The group number is in each frame&#39;s header and in each box&#39;s list of the night, so files pair without being moved.</li><li>Downloads go to the box that holds the files.</li></ul>')

write('09-phone.html', 'Phone: the scopes, one Glance, the joined Glance', p09(),
      '<h2>Rules</h2><ul><li>The phone gets a Scopes tab (already in the cohesion phone). It is a list ordered by need; a tap opens that scope&#39;s Glance.</li><li>The rig name at the top is the switcher here too. Glance keeps the rescue set: Stop motion, Pause, Skip target, More, all acting on the named scope.</li></ul>')

p_index()
print('written')
