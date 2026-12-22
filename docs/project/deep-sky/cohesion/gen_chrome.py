# Shared pieces of the cohesive deep-sky mockups (2026-12-21). Writes nothing itself; gen.py builds the pages.
# One sample night through the whole set: plan "Winter three", Monday 21 Dec 2026, dark 18:31 to 05:47 (box clock, local).
#   1 M 31 Andromeda Galaxy  LRGB  L 36x120 s, R/G/B 12x120 s   19:05-22:20  done
#   2 M 42 Orion Nebula      L 40x60 s, not before 22:30          22:30-00:40  running, frame 24 of 40, flip 23:58
#   3 NGC 2244 Rosette       Ha 30x300 s, OIII 30x300 s           00:45-05:30  waiting (warning: below 30 deg after 04:50)
# The clock in the running state is 23:40. Moon 95 % lit, 48 deg from M 42. Guiding 0.62" RMS. Drive 1.62 TB free. Box "skybox".
import math, random, html

ICONS = {
 'plan': '<circle cx="12" cy="12" r="8"/><path d="M4 12h16M12 4c3 3 3 13 0 16M12 4c-3 3-3 13 0 16"/>',
 'frame': '<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4"/><rect x="9" y="9" width="6" height="6"/>',
 'sequence': '<path d="M5 6h14M5 12h14M5 18h9"/>',
 'monitor': '<path d="M3 12h4l3-7 4 14 3-7h4"/>',
 'review': '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 16 5-5 4 4 3-3 6 6"/>',
 'equipment': '<path d="M9 3v5M15 3v5M6 8h12v4a6 6 0 0 1-12 0zM12 18v3"/>',
 'logs': '<path d="M6 3h9l4 4v14H6z"/><path d="M9 11h7M9 15h7"/>',
 'bell': '<path d="M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 20h4"/>',
 'theme': '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 0 0 0 16z" fill="currentColor"/>',
 'help': '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .8-1 1.5V14M12 17h.01"/>',
 'gear': '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1 7 17M17 7l2.1-2.1"/>',
 'glance': '<rect x="3" y="3" width="8" height="8" rx="1"/><rect x="13" y="3" width="8" height="8" rx="1"/><rect x="3" y="13" width="8" height="8" rx="1"/><rect x="13" y="13" width="8" height="8" rx="1"/>',
 'live': '<rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="12" cy="12" r="3"/>',
 'run': '<path d="M7 4v16l13-8z"/>',
 'alerts': '<path d="M12 3 2 20h20zM12 10v4M12 17h.01"/>',
 'scopes': '<circle cx="7" cy="7" r="3"/><circle cx="17" cy="17" r="3"/><path d="M9 9l6 6"/>',
 'more': '<path d="M4 7h16M4 12h16M4 17h16"/>',
}
def icon(n):
    return f'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{ICONS[n]}</svg>'

WS = [('plan', 'Plan'), ('frame', 'Frame'), ('sequence', 'Sequence'), ('monitor', 'Monitor'), ('review', 'Review'), ('equipment', 'Equipment'), ('logs', 'Logs')]

def page(title, h1, intro, nav_current, body, notes=''):
    nav = ' '.join(f'<b>{t}</b>' if f == nav_current else f'<a href="{f}">{t}</a>' for f, t in NAV)
    return f'''<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{html.escape(title)}</title><link rel="stylesheet" href="ds.css"></head>
<body class="shownew">
<div class="page-head"><h1>{h1}</h1>{intro}
<div class="nav">{nav}</div>
<div class="tools"><label><input type="checkbox" onchange="document.body.classList.toggle('red',this.checked)"> Red night theme (strict red, G = B = 0)</label><label><input type="checkbox" checked onchange="document.body.classList.toggle('shownew',this.checked)"> Outline what changes from the built app (dashed orange)</label><span>Static mockup, fictitious data, one sample night through the whole set (plan <i>Winter three</i>).</span></div></div>
{body}
<div class="notes">{notes}</div>
</body></html>'''

NAV = [('index.html', 'Index'), ('00-language.html', 'Language'), ('01-monitor.html', 'Monitor'), ('02-eaa.html', 'EAA'), ('03-plan.html', 'Plan'), ('04-frame.html', 'Frame'),
       ('05-sequence.html', 'Sequence A'), ('06-sequence-flows.html', 'Sequence flows'), ('07-sequence-alternatives.html', 'Sequence B, C'), ('08-equipment.html', 'Equipment'),
       ('09-tasks.html', 'Tasks (polar, focus)'), ('10-review.html', 'Review'), ('11-run.html', 'Run states'), ('12-guiding.html', 'Guiding'), ('13-logs.html', 'Logs'),
       ('14-settings.html', 'Settings'), ('15-phone.html', 'Phone'), ('16-sequence-detail.html', 'Sequence detail')]

def top(device='laptop'):
    if device == 'phone':
        return f'<header class="top"><span class="logo"><i></i></span><span class="scope"><b>skybox</b>Deep sky</span><span class="sp"></span><span class="dot" title="Online"></span><span class="ico">{icon("bell")}</span><span class="ico">{icon("gear")}</span></header>'
    return (f'<header class="top"><span class="logo"><i></i>SkyCtl</span><span class="scope"><b>skybox</b>Deep sky</span><span class="sp"></span>'
            f'<span style="font-size:12.5px;color:var(--muted)"><span class="dot"></span>Online</span><span class="ico">{icon("bell")}</span><span class="ico">{icon("theme")}</span><span class="ico">{icon("help")}</span><span class="ico">{icon("gear")}</span></header>')

def rail(current, pips=()):
    out = []
    for k, t in WS:
        pip = '<span class="pip"></span>' if k in pips else ''
        out.append(f'<a href="#" class="{"on" if k == current else ""}">{icon(k)}<span>{t}</span>{pip}</a>')
    return '<nav class="rail" aria-label="Workspaces">' + ''.join(out) + '</nav>'

def status(running=True, extra=''):
    if running:
        s = '<span class="ok">&#9679; Running: M 42, frame 24 of 40</span><span>Guiding 0.62&Prime;</span><span>Moon 95 % lit, 48&deg; away</span>'
    else:
        s = '<span>Nothing running. Winter three is ready for tonight: 3 targets, 7 h 10 min of frames</span>'
    return f'<footer class="stat">{s}{extra}<span class="sp"></span><span>1.62 TB free</span><span>23:40</span><span>skybox &#183; 0.31.0</span></footer>'

def runbar(state='running', compact=False, new=True):
    cls = 'runbar new' if new else 'runbar'
    if state == 'running':
        if compact:
            return f'<div class="{cls}"><span class="badge run">Running</span><div class="what"><b>M 42 &#183; L 24 of 40</b><span>ends 00:40</span></div><span class="sp"></span><button>Pause</button><button class="stopm">Stop motion</button></div>'
        return (f'<div class="{cls}"><span class="badge run">Running</span><div class="what"><b>2 &#183; M 42, L frame 24 of 40 &#183; 60 s</b><span>then 3 &#183; NGC 2244 at 00:45 &#183; flip at 23:58</span></div>'
                f'<div class="prog bar"><i style="width:60%"></i></div><span class="sp"></span><button>Pause</button><button>Skip target</button><button class="icon-btn" title="More: Refocus, Park, Abort, End the night now">&#8943;</button><button class="stopm">Stop motion</button></div>')
    if state == 'idle':
        return (f'<div class="{cls}"><span class="badge">Ready</span><div class="what"><b>Winter three &#183; 3 targets &#183; 18:31 to 05:47</b><span>Starts with the cooler at &minus;10 &deg;C, then waits for dark</span></div><span class="sp"></span>'
                f'<button class="ghost" style="color:var(--warn)">&#9650; 1 warning</button><button class="pri">Start the night</button><button class="stopm">Stop motion</button></div>')
    if state == 'idle-compact':
        return f'<div class="{cls}"><span class="badge">Ready</span><div class="what"><b>Winter three</b><span>3 targets</span></div><span class="sp"></span><button class="pri">Start</button><button class="stopm">Stop motion</button></div>'
    if state == 'paused':
        return (f'<div class="{cls}"><span class="badge warn">Paused</span><div class="what"><b>2 &#183; M 42 paused after frame 24 &#183; tracking and guiding kept</b><span>Paused by you at 23:41</span></div><span class="sp"></span>'
                f'<button class="pri">Resume</button><button>Skip target</button><button class="icon-btn">&#8943;</button><button class="stopm">Stop motion</button></div>')
    if state == 'waiting':
        return (f'<div class="{cls}"><span class="badge">Waiting</span><div class="what"><b>Waiting for dark: the Sun is 9&deg; below the horizon</b><span>Starts 1 &#183; M 31 at about 18:31 &#183; cooler at &minus;10 &deg;C, reached</span></div><span class="sp"></span>'
                f'<button>Start now anyway</button><button class="icon-btn">&#8943;</button><button class="stopm">Stop motion</button></div>')
    if state == 'recover':
        return (f'<div class="{cls}" style="border-top:2px solid var(--warn)"><span class="badge warn">Needs you</span><div class="what"><b>The box restarted at 01:12 during 3 &#183; NGC 2244</b><span>The run is held. Nothing moved since.</span></div><span class="sp"></span>'
                f'<button class="pri">Carry on the night</button><button>See what happened</button><button class="stopm">Stop motion</button></div>')
    if state == 'ended':
        return (f'<div class="{cls}"><span class="badge ok">Ended</span><div class="what"><b>Night ended at 05:47: 214 frames, 7 h 02 min</b><span>Mount parked, cooler warmed. 6 frames lost to cloud.</span></div><span class="sp"></span><button class="pri">Open the report</button></div>')
    return ''

def device(kind, ws, main, toolbar='', run='running', running=True, cols=None, pips=()):
    """A tablet or laptop screen: top bar, rail, workspace (toolbar + regions), run bar, status bar."""
    tb = f'<div class="tbar">{toolbar}</div>' if toolbar else '<div></div>'
    rb = runbar(run, compact=(kind in ('ipadp',))) if run else ''
    return (f'<div class="dev {kind}{" touch" if kind != "laptop" else ""}">{top(kind)}<div class="app">{rail(ws, pips)}<div class="wsp">{tb}{main}</div></div>'
            f'{rb if rb else "<div></div>"}{status(running)}</div>')

def phone(dest, screen, run=None):
    tabs = [('glance', 'Glance'), ('live', 'Live'), ('run', 'Run'), ('alerts', 'Alerts'), ('scopes', 'Scopes'), ('more', 'More')]
    pb = ''.join(f'<a href="#" class="{"on" if k == dest else ""}">{icon(k)}<span>{t}</span></a>' for k, t in tabs)
    rb = runbar(run, compact=True) if run else '<div></div>'
    return (f'<div class="dev phone touch">{top("phone")}<div class="pscreen">{screen}</div>{rb}'
            f'<footer class="stat"><span class="ok">&#9679; M 42, 24 of 40</span><span class="sp"></span><span>23:40</span></footer><nav class="pbar">{pb}</nav></div>')

def card(title, body, badge='', cls='', menu=True, aria=None):
    b = f'<span class="badge {badge[0]}">{badge[1]}</span>' if badge else ''
    m = '<span class="menu" aria-label="Panel menu">&#8943;</span>' if menu else ''
    return f'<section class="card {cls}" aria-label="{aria or title}"><header><h3>{title}</h3>{b}{m}</header><div class="bd">{body}</div></section>'

# ---------- drawings ----------
def starfield(w, h, seed=7, n=420, milky=True, cons=True):
    r = random.Random(seed)
    s = [f'<svg viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><defs><radialGradient id="mw{seed}" cx="50%" cy="50%" r="60%"><stop offset="0" stop-color="#1b1d33"/><stop offset="1" stop-color="#05060d"/></radialGradient></defs><rect width="{w}" height="{h}" fill="url(#mw{seed})"/>']
    if milky:
        s.append(f'<path d="M{-50} {h*0.2} C {w*0.3} {h*0.05}, {w*0.6} {h*0.7}, {w+50} {h*0.55}" stroke="#2a2a44" stroke-width="{h*0.22:.0f}" fill="none" opacity=".55"/>')
    for _ in range(n):
        x, y = r.random() * w, r.random() * h
        m = r.random() ** 3
        c = r.choice(['#fff', '#cfd8ff', '#ffe3c4', '#fff'])
        s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{0.5 + m * 2.0:.2f}" fill="{c}" opacity="{0.45 + m * 0.55:.2f}"/>')
    if cons:
        pts = [(w * 0.18, h * 0.30), (w * 0.27, h * 0.22), (w * 0.33, h * 0.36), (w * 0.24, h * 0.47), (w * 0.18, h * 0.30)]
        s.append('<polyline points="' + ' '.join(f'{x:.0f},{y:.0f}' for x, y in pts) + '" stroke="#3d5a8a" stroke-width="1" fill="none" opacity=".8"/>')
        s.append(f'<text x="{w*0.22:.0f}" y="{h*0.52:.0f}" fill="#6f7fa8" font-size="12" font-family="system-ui">Orion</text>')
        s.append(f'<text x="{w*0.70:.0f}" y="{h*0.16:.0f}" fill="#6f7fa8" font-size="12" font-family="system-ui">Andromeda</text>')
        s.append(f'<text x="{w*0.48:.0f}" y="{h*0.60:.0f}" fill="#6f7fa8" font-size="12" font-family="system-ui">Monoceros</text>')
    s.append(f'<path d="M{w*0.55:.0f} 0 L{w*0.55:.0f} {h}" stroke="#2f6a43" stroke-dasharray="4 5" opacity=".7"/><text x="{w*0.55+5:.0f}" y="16" fill="#62e38f" font-size="11" font-family="system-ui" opacity=".8">meridian</text>')
    return s

TPOS = [(0.74, 0.24), (0.30, 0.42), (0.46, 0.66)]
def skymap(w, h, frame_on=2, path=True, crosshair=True, sel=None):
    s = starfield(w, h)
    pts = [(w * a, h * b) for a, b in TPOS]
    if path:
        s.append('<polyline points="' + ' '.join(f'{x:.0f},{y:.0f}' for x, y in pts) + '" stroke="#5fd8ee" stroke-width="2" stroke-dasharray="7 6" fill="none" opacity=".75"/>')
    cols = ['#e8894f', '#5fd8ee', '#b48cff']
    names = ['M 31', 'M 42', 'NGC 2244']
    for i, (x, y) in enumerate(pts):
        s.append(f'<circle cx="{x:.0f}" cy="{y:.0f}" r="15" fill="none" stroke="{cols[i]}" stroke-width="2"/>'
                 f'<circle cx="{x-22:.0f}" cy="{y-20:.0f}" r="11" fill="{cols[i]}"/><text x="{x-22:.0f}" y="{y-16:.0f}" text-anchor="middle" font-size="12" font-weight="800" fill="#0e0c0b" font-family="system-ui">{i+1}</text>'
                 f'<text x="{x+20:.0f}" y="{y+5:.0f}" fill="#fff" font-size="14" font-weight="700" font-family="system-ui">{names[i]}</text>')
    if frame_on:
        x, y = pts[frame_on - 1]
        s.append(f'<g transform="rotate(-14 {x:.0f} {y:.0f})"><rect x="{x-70:.0f}" y="{y-48:.0f}" width="140" height="96" fill="rgba(242,101,42,.10)" stroke="#F2652A" stroke-width="2"/></g>')
    if sel:
        x, y = w * sel[0], h * sel[1]
        s.append(f'<circle cx="{x:.0f}" cy="{y:.0f}" r="20" fill="none" stroke="#F2652A" stroke-width="2.5"/><path d="M{x:.0f} {y-30:.0f}v8M{x:.0f} {y+22:.0f}v8M{x-30:.0f} {y:.0f}h8M{x+22:.0f} {y:.0f}h8" stroke="#F2652A" stroke-width="2.5"/>'
                 f'<text x="{x+26:.0f}" y="{y-14:.0f}" fill="#fff" font-size="13" font-family="system-ui">M 78</text>')
    if crosshair:
        x, y = pts[1]
        s.append(f'<path d="M{x-9:.0f} {y:.0f}h18M{x:.0f} {y-9:.0f}v18" stroke="#62e38f" stroke-width="2"/>')
    s.append('</svg>')
    return ''.join(s)

def galaxy_pic(w, h, kind='m42', seed=3, stack=1.0):
    r = random.Random(seed)
    s = [f'<svg viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><defs>'
         f'<radialGradient id="neb{seed}" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="#ffe9f2" stop-opacity=".95"/><stop offset=".25" stop-color="#ff7aa8" stop-opacity=".55"/><stop offset=".6" stop-color="#7a3d8f" stop-opacity=".25"/><stop offset="1" stop-color="#000" stop-opacity="0"/></radialGradient>'
         f'<radialGradient id="neb2{seed}" cx="50%" cy="50%" r="50%"><stop offset="0" stop-color="#9ad7ff" stop-opacity=".5"/><stop offset="1" stop-color="#000" stop-opacity="0"/></radialGradient></defs><rect width="{w}" height="{h}" fill="#020203"/>']
    noise = 1 - stack
    s.append(f'<ellipse cx="{w*0.52:.0f}" cy="{h*0.5:.0f}" rx="{w*0.30:.0f}" ry="{h*0.36:.0f}" fill="url(#neb{seed})" opacity="{0.5 + 0.5*stack:.2f}"/>')
    s.append(f'<ellipse cx="{w*0.45:.0f}" cy="{h*0.42:.0f}" rx="{w*0.16:.0f}" ry="{h*0.2:.0f}" fill="url(#neb2{seed})"/>')
    for _ in range(260):
        x, y = r.random() * w, r.random() * h
        m = r.random() ** 4
        s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{0.6 + m*2.6:.2f}" fill="#fff" opacity="{0.5 + m*0.5:.2f}"/>')
    if noise > 0:
        for _ in range(int(900 * noise)):
            s.append(f'<rect x="{r.random()*w:.0f}" y="{r.random()*h:.0f}" width="1.5" height="1.5" fill="#8a8a8a" opacity=".35"/>')
    s.append('</svg>')
    return ''.join(s)

def night_strip(label=True, now=0.62, flip=True, warn3=True, compact=False):
    # 18:31 .. 05:47 = 676 min. M31 19:05-22:20, M42 22:30-00:40, NGC 2244 00:45-05:30
    def p(hh, mm):
        t = (hh * 60 + mm - (18 * 60 + 31)) % (24 * 60)
        return t / 676 * 100
    bars = [(1, p(19, 5), p(22, 20), 'M 31'), (2, p(22, 30), p(0, 40), 'M 42'), (3, p(0, 45), p(5, 30), 'NGC 2244')]
    b = ''.join(f'<i class="n{n}" style="left:{a:.1f}%;width:{c-a:.1f}%">{n} {nm}</i>' for n, a, c, nm in bars)
    w3 = f'<span class="lab" style="left:{p(4,50):.1f}%;bottom:30px;color:var(--warn)">&#9650;</span>' if warn3 else ''
    fl = f'<span class="flip" style="left:{p(23,58):.1f}%" title="Meridian flip 23:58"></span>' if flip else ''
    labs = (f'<span class="lab" style="left:6px">Dark 18:31</span><span class="lab" style="left:{p(0,0):.1f}%">00:00</span><span class="lab" style="right:6px">Dawn 05:47</span>'
            f'<span class="lab" style="left:{now*100+0.6:.1f}%;bottom:auto;top:31px;color:#fff">now</span>') if label else ''
    return f'<div class="night"><div class="bars">{b}</div>{fl}{w3}<span class="now" style="left:{now*100:.1f}%"></span>{labs}</div>'

def alt_curve(color='#5fd8ee', now=0.55, window=(0.36, 0.56), limit=0.35, h=84):
    pts = ' '.join(f'{x*3:.0f},{h - 6 - (h-14) * max(0, math.sin(math.pi * (x/100*1.15 - 0.05))):.0f}' for x in range(0, 101, 4))
    return (f'<div class="curve"><svg viewBox="0 0 300 {h}" preserveAspectRatio="none"><rect x="{window[0]*300:.0f}" y="0" width="{(window[1]-window[0])*300:.0f}" height="{h}" fill="{color}" opacity=".16"/>'
            f'<line x1="0" x2="300" y1="{h - 6 - (h-14)*limit:.0f}" y2="{h - 6 - (h-14)*limit:.0f}" stroke="#a39a95" stroke-dasharray="3 4"/>'
            f'<polyline points="{pts}" fill="none" stroke="{color}" stroke-width="2.2"/><line x1="{now*300:.0f}" x2="{now*300:.0f}" y1="0" y2="{h}" stroke="#fff" stroke-width="1.5"/>'
            f'<text x="4" y="{h-4}" font-size="10" fill="#a39a95" font-family="system-ui">18:31</text><text x="296" y="{h-4}" font-size="10" fill="#a39a95" text-anchor="end" font-family="system-ui">05:47</text>'
            f'<text x="298" y="{h - 9 - (h-14)*limit:.0f}" font-size="10" fill="#a39a95" text-anchor="end" font-family="system-ui">30&deg;</text></svg></div>')

def guide_graph(w=330, h=70, seed=5):
    r = random.Random(seed)
    ra = ' '.join(f'{i*w/60:.0f},{h/2 + r.gauss(0, 7):.0f}' for i in range(61))
    de = ' '.join(f'{i*w/60:.0f},{h/2 + r.gauss(0, 5):.0f}' for i in range(61))
    return (f'<div class="curve" style="height:{h}px"><svg viewBox="0 0 {w} {h}" preserveAspectRatio="none"><line x1="0" x2="{w}" y1="{h/2}" y2="{h/2}" stroke="#473f3b"/>'
            f'<polyline points="{ra}" fill="none" stroke="#5fd8ee" stroke-width="1.6"/><polyline points="{de}" fill="none" stroke="#ffd04d" stroke-width="1.6" stroke-dasharray="4 3"/></svg></div>')

def hfr_strip(w=330, h=46, seed=9):
    r = random.Random(seed)
    pts = ' '.join(f'{i*w/40:.0f},{h*0.55 + r.gauss(0, 3) + (8 if 22 < i < 25 else 0):.0f}' for i in range(41))
    return (f'<div class="curve" style="height:{h}px"><svg viewBox="0 0 {w} {h}" preserveAspectRatio="none"><polyline points="{pts}" fill="none" stroke="#62e38f" stroke-width="1.8"/>'
            f'<line x1="{w*0.6:.0f}" x2="{w*0.6:.0f}" y1="0" y2="{h}" stroke="#F2652A" stroke-dasharray="3 3"/></svg></div>')

def bullseye(x=-0.55, y=0.32, rings=('10′', '20′'), good=0.12, size=230, stale=False, rim=False):
    """The approved PA bullseye (PA-Adjust): pole at the centre, the axis as a dot, four rings, a dashed good-enough circle, too high/low, W/E.
    x, y are fractions of the outer ring radius."""
    c = size / 2; R = size / 2 - 22
    s = [f'<svg viewBox="0 0 {size} {size}" width="{size}" height="{size}" aria-label="Bullseye" style="flex:none">']
    for i in range(1, 5):
        s.append(f'<circle cx="{c}" cy="{c}" r="{R*i/4:.0f}" fill="none" stroke="#5b6370" stroke-width="{1.6 if i == 4 else 1}"/>')
    s.append(f'<circle cx="{c}" cy="{c}" r="{max(5, R*good):.0f}" fill="none" stroke="#62e38f" stroke-dasharray="4 3" stroke-width="1.6"/>')
    s.append(f'<path d="M{c} {c-R-6}V{c+R+6}M{c-R-6} {c}H{c+R+6}" stroke="#473f3b"/>')
    s.append(f'<text x="{c+R/2+4}" y="{c-4}" fill="#a39a95" font-size="10" font-family="system-ui">{rings[0]}</text><text x="{c+R+2}" y="{c-4}" fill="#a39a95" font-size="10" font-family="system-ui" text-anchor="end">{rings[1]}</text>')
    s.append(f'<text x="{c}" y="11" fill="#a39a95" font-size="10.5" text-anchor="middle" font-family="system-ui">too high</text><text x="{c}" y="{size-3}" fill="#a39a95" font-size="10.5" text-anchor="middle" font-family="system-ui">too low</text>')
    s.append(f'<text x="4" y="{c+4}" fill="#a39a95" font-size="11" font-family="system-ui">W</text><text x="{size-4}" y="{c+4}" fill="#a39a95" font-size="11" text-anchor="end" font-family="system-ui">E</text>')
    dx, dy = c + x * R, c + y * R
    s.append(f'<line x1="{c}" y1="{c}" x2="{dx:.0f}" y2="{dy:.0f}" stroke="#F2652A" stroke-dasharray="3 3"/>')
    s.append(f'<circle cx="{dx:.0f}" cy="{dy:.0f}" r="8" fill="{"#7a4a35" if stale else "#F2652A"}" stroke="#fff" stroke-width="2"/>')
    s.append(f'<path d="M{c-5} {c}h10M{c} {c-5}v10" stroke="#fff" stroke-width="1.6"/></svg>')
    return ''.join(s)
