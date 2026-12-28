#!/usr/bin/env python3
"""Mockups of the collimation aid (issue #562, 2026-12-28). Reuses the screen helpers of ../mockups-focus-2026-12-27/src/gen.py
and its mock.css / focus.css; render.mjs turns the pages into PNG. Not product code.

The numbers are made up but consistent: the learned screw vectors, the offset and the recommendations below are computed by the
same rule the design doc describes (one screw at a time, at most a quarter turn per step, rounded to an eighth)."""
import io, contextlib, math, os, sys

HERE = os.path.dirname(os.path.abspath(__file__))
FOCUS = os.path.join(HERE, '..', 'mockups-focus-2026-12-27', 'src')
sys.path.insert(0, FOCUS)
sys.dont_write_bytecode = True
with contextlib.redirect_stdout(io.StringIO()):
    import gen as g

# ------------------------------------------------------------------------------------------------ the maths, as in the design doc
# Learned: where a quarter turn CLOCKWISE (seen from the screw's head) moves the shadow, in % of the disc radius, image x right / y down.
V = {'A': (2.6, 0.9), 'B': (-2.0, 2.4)}
V['C'] = (-(V['A'][0] + V['B'][0]), -(V['A'][1] + V['B'][1]))   # predicted from A and B (three screws at 120 degrees)
O1 = (2.9, -3.0)        # the offset now: shadow centre minus disc centre, % of the radius
NOISE = 0.3


def mag(v): return math.hypot(*v)


def best(o, cap=1.0):
    """One screw at a time: the turn t (quarter turns, + = clockwise) that best cancels o, capped and rounded to an eighth."""
    out = []
    for k, v in V.items():
        t = -(o[0] * v[0] + o[1] * v[1]) / (v[0] ** 2 + v[1] ** 2)
        a = abs(t)
        t = 0.0 if a < 0.125 else min((1.0, 0.5, 0.25), key=lambda x: abs(x - min(a, cap))) * (1 if t > 0 else -1)   # a quarter, an eighth or a sixteenth of a turn
        r = (o[0] + t * v[0], o[1] + t * v[1])
        out.append((mag(r), k, t, r))
    return sorted(out)[0]


def turn_words(t):
    amount = {0.25: 'a sixteenth', 0.5: 'an eighth', 1.0: 'a quarter'}[abs(t)]
    return amount, ('clockwise' if t > 0 else 'anticlockwise'), ('tighten' if t > 0 else 'loosen')


R1 = best(O1)                                   # (residual, screw, turn, vector)
O2 = (1.0, -0.8)                                 # what was seen after the first turn (expected R1[3])
R2 = best(O2)
HIST = [9.8, 7.4, 6.9, 7.6, 4.2]                 # offsets after the teaching turns and the first turns
print('first:', R1[1], R1[2], f'{mag(O1):.1f} -> {R1[0]:.1f}', ' second:', R2[1], R2[2], f'{mag(O2):.1f} -> {R2[0]:.1f}')


# ------------------------------------------------------------------------------------------------ drawings
def ring(cx, cy, R, off, kind='newt', boil=False, uid='r', overlay=True, arrow=True, tags=None, hot=None, scale=1.0):
    """A defocused star: a bright pupil, the secondary's shadow offset by `off` (% of R), the spider's vanes on a Newtonian."""
    sr = R * (0.36 if kind == 'sct' else 0.30)
    sx, sy = cx + off[0] / 100 * R, cy + off[1] / 100 * R
    f = f' filter="url(#b{uid})"' if boil else f' filter="url(#s{uid})"'
    s = [f'<defs><radialGradient id="g{uid}"><stop offset="0" stop-color="#f4f1ea"/><stop offset=".8" stop-color="#ddd7cc"/><stop offset=".97" stop-color="#b9b2a6"/><stop offset="1" stop-color="#3a3632"/></radialGradient>'
         f'<filter id="s{uid}"><feGaussianBlur stdDeviation="{0.8*scale}"/></filter>'
         f'<filter id="b{uid}"><feTurbulence type="fractalNoise" baseFrequency=".09" numOctaves="2" seed="4"/><feDisplacementMap in="SourceGraphic" scale="{9*scale}"/><feGaussianBlur stdDeviation=".9"/></filter></defs>',
         f'<g{f}><circle cx="{cx}" cy="{cy}" r="{R}" fill="url(#g{uid})"/><circle cx="{sx:.1f}" cy="{sy:.1f}" r="{sr:.1f}" fill="#050403"/>']
    if kind == 'newt':
        for a in (0, 90):
            dx, dy = math.cos(math.radians(a)) * R, math.sin(math.radians(a)) * R
            s.append(f'<line x1="{sx-dx:.1f}" y1="{sy-dy:.1f}" x2="{sx+dx:.1f}" y2="{sy+dy:.1f}" stroke="#141110" stroke-width="{1.3*scale:.1f}"/>')
    s.append('</g>')
    if overlay:
        s.append(f'<circle cx="{cx}" cy="{cy}" r="{R+1.5:.1f}" fill="none" stroke="var(--info)" stroke-width="1.4" stroke-dasharray="5 4"/>'
                 f'<circle cx="{sx:.1f}" cy="{sy:.1f}" r="{sr+1:.1f}" fill="none" stroke="var(--accent)" stroke-width="1.6"/>'
                 f'<path d="M{cx-5} {cy}h10M{cx} {cy-5}v10" stroke="var(--info)" stroke-width="1.5"/>'
                 f'<path d="M{sx-4:.1f} {sy-4:.1f}l8 8M{sx+4:.1f} {sy-4:.1f}l-8 8" stroke="var(--accent)" stroke-width="1.5"/>')
    if arrow and mag(off) > 0.2:
        L = R * 0.62
        ux, uy = off[0] / mag(off), off[1] / mag(off)
        ex, ey = cx + ux * L, cy + uy * L
        hx, hy = -uy * 6, ux * 6
        s.append(f'<line x1="{cx}" y1="{cy}" x2="{ex:.1f}" y2="{ey:.1f}" stroke="var(--accent)" stroke-width="3"/>'
                 f'<path d="M{ex+ux*9:.1f} {ey+uy*9:.1f}L{ex+hx:.1f} {ey+hy:.1f}L{ex-hx:.1f} {ey-hy:.1f}Z" fill="var(--accent)"/>'
                 f'<text x="{ex+ux*14+(4 if ux>=0 else -4):.1f}" y="{ey+uy*14:.1f}" fill="#fff" font-size="{13*scale:.0f}" font-weight="700" text-anchor="{"start" if ux>=0 else "end"}" paint-order="stroke" stroke="#000" stroke-width="3">{mag(off):.1f} %</text>')
    for k in (tags or []):
        v = V[k]
        ux, uy = v[0] / mag(v), v[1] / mag(v)
        tx, ty = cx + ux * R * 0.74, cy + uy * R * 0.74
        on = k == hot
        fill, ink, st = ('var(--accent)', '#0E0C0B', 'var(--accent)') if on else ('#181513e6', '#fff', 'var(--control-line)')
        dash = ' stroke-dasharray="3 2"' if k == 'C' and tags == ['A', 'B', 'C'] and hot == 'pred' else ''
        s.append(f'<circle cx="{tx:.1f}" cy="{ty:.1f}" r="{12*scale:.0f}" fill="{fill}" stroke="{st}" stroke-width="1.5"{dash}/>'
                 f'<text x="{tx:.1f}" y="{ty+4.5*scale:.1f}" fill="{ink}" font-size="{13*scale:.0f}" font-weight="800" text-anchor="middle">{k}</text>')
    return ''.join(s)


def sky(w, h, inner, zone=None):
    z = ''
    if zone:
        zx, zy, zr = zone
        z = f'<circle cx="{zx}" cy="{zy}" r="{zr}" fill="none" stroke="var(--faint)" stroke-width="1.2" stroke-dasharray="4 4"/>'
    return f'<svg class="sky" viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid meet">{z}{inner}</svg>'


def tube(kind='newt', hot=None, turn=None, size=92, marked=True, arrow_to=None, guess=False):
    """The tube end as the person sees it: a Newtonian's primary cell from behind (3 knobs, 3 locks), or an SCT's front with its secondary's 3 screws."""
    c, Rt = 50, 46
    s = [f'<svg class="tube" viewBox="0 0 100 100" style="width:{size}px;height:{size}px">',
         f'<circle cx="{c}" cy="{c}" r="{Rt}" fill="var(--surface)" stroke="var(--muted)" stroke-width="1.5"/>']
    if kind == 'newt':
        s.append(f'<circle cx="{c}" cy="{c}" r="34" fill="none" stroke="var(--faint)" stroke-width="1"/>')
        knobs = {'A': -90, 'B': 30, 'C': 150}
        for a in (-30, 90, 210):
            x, y = c + 28 * math.cos(math.radians(a)), c + 28 * math.sin(math.radians(a))
            s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="3.5" fill="none" stroke="var(--faint)" stroke-width="1"/>')
        kr, kd = 28, 11
    else:
        s.append(f'<circle cx="{c}" cy="{c}" r="17" fill="var(--raised)" stroke="var(--muted)" stroke-width="1.2"/>')
        knobs = {'A': -90, 'B': 30, 'C': 150}
        kr, kd = 11, 4.5
    for k, a in knobs.items():
        x, y = c + kr * math.cos(math.radians(a)), c + kr * math.sin(math.radians(a))
        on = k == hot
        s.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{kd}" fill="{"var(--accent)" if on else "var(--raised)"}" stroke="{"var(--accent)" if on else "var(--control-line)"}" stroke-width="1.5"/>')
        if marked:
            if kind == 'newt':
                lx, ly, ink = x, y + 4.5, ('#0E0C0B' if on else '#fff')
            else:
                lx, ly, ink = c + (kr + kd + 10) * math.cos(math.radians(a)), c + (kr + kd + 10) * math.sin(math.radians(a)) + 4, ('var(--accent)' if on else '#fff')
            s.append(f'<text x="{lx:.1f}" y="{ly:.1f}" fill="{ink}" font-size="13" font-weight="800" text-anchor="middle">{k}</text>')
        if on and turn:
            r2 = kd + 4
            sweep = 1 if turn > 0 else 0
            a0, a1 = (-150, 60) if turn > 0 else (60, -150)
            p0 = (x + r2 * math.cos(math.radians(a0)), y + r2 * math.sin(math.radians(a0)))
            p1 = (x + r2 * math.cos(math.radians(a1)), y + r2 * math.sin(math.radians(a1)))
            s.append(f'<path d="M{p0[0]:.1f} {p0[1]:.1f}A{r2} {r2} 0 1 {sweep} {p1[0]:.1f} {p1[1]:.1f}" fill="none" stroke="var(--accent)" stroke-width="2"/>'
                     f'<circle cx="{p1[0]:.1f}" cy="{p1[1]:.1f}" r="2.6" fill="var(--accent)"/>')
    if arrow_to is not None:
        a = math.radians(arrow_to)
        ex, ey = c + 30 * math.cos(a), c + 30 * math.sin(a)
        col = 'var(--warn)' if guess else 'var(--accent)'
        dash = 'stroke-dasharray="5 3"' if guess else ''
        s.append(f'<line x1="{c}" y1="{c}" x2="{ex:.1f}" y2="{ey:.1f}" stroke="{col}" stroke-width="3" {dash}/>'
                 f'<circle cx="{ex:.1f}" cy="{ey:.1f}" r="4" fill="{col}"/>')
    s.append('</svg>')
    return ''.join(s)


def spark(vals, w=118, h=42, goal=1.0):
    lo, hi = 0, max(vals) * 1.05
    X = lambda i: 3 + i * (w - 6) / (len(vals) - 1)
    Y = lambda v: h - 4 - (v - lo) / (hi - lo) * (h - 8)
    pts = ' '.join(f'{X(i):.1f},{Y(v):.1f}' for i, v in enumerate(vals))
    dots = ''.join(f'<circle cx="{X(i):.1f}" cy="{Y(v):.1f}" r="2.4" fill="{"var(--warn)" if i and v > vals[i-1] else "var(--accent)"}"/>' for i, v in enumerate(vals))
    return (f'<svg viewBox="0 0 {w} {h}"><rect x="2" y="{Y(goal):.1f}" width="{w-4}" height="{h-4-Y(goal):.1f}" fill="#62e38f22"/>'
            f'<line x1="2" x2="{w-2}" y1="{Y(goal):.1f}" y2="{Y(goal):.1f}" stroke="var(--ok)" stroke-dasharray="3 3"/><polyline points="{pts}" fill="none" stroke="var(--accent)" stroke-width="1.8"/>{dots}</svg>')


# ------------------------------------------------------------------------------------------------ screen parts (the focus mockups' frame)
VITALS = '<div class="vitals"><div class="off">Guide <b>off</b></div><div class="off">Buffer <b>idle</b></div><div class="off">Drops <b>–</b></div><div class="ok">Free <b>1.2 TB</b></div><div class="off">Flip <b>–</b></div></div>'


def picture(svg, chips=''):
    return f'<div class="pic"><div class="img">{svg}<div class="chips">{chips}</div></div>{VITALS}</div>'


# Start is greyed while collimation runs (owner, 2026-12-28): dashed, the reason on its second line (the strip stays 58 px)
STRIP_OFF = ('<div class="strip"><div class="seg2"><span class="on">Video</span><span>Still</span></div>'
             '<span class="btn grow dis two" aria-disabled="true">● Start<small>End collimation first</small></span><span class="btn">Snap</span></div>')


def phone(cap, note, panel, svg, chips='', status='Ready to record', scls='', over=''):
    return (f'<div class="col"><p class="cap">{cap}<small>{note}</small></p><div class="dev phone">{g.header(False)}<div class="body">'
            f'<div class="stagewrap">{g.rail(False, True)}{picture(svg, chips)}</div>{STRIP_OFF}<div class="panel">{panel}</div>{g.tabs("Focus")}{g.sbar(status, scls)}</div>{over}</div></div>')


def desk(cap, panel, svg, chips='', status='Ready to record', scls=''):
    return (f'<div class="col"><p class="cap wide">{cap}</p><div class="dev desk">{g.header(True)}<div class="body">'
            f'<div class="left"><div class="stagewrap">{g.rail(True, True)}{picture(svg, chips)}</div>{STRIP_OFF}</div>'
            f'<div class="side">{g.tabs("Focus")}<div class="panel">{panel}</div></div></div>{g.sbar(status, scls)}</div></div>')


def page(name, body):
    with open(os.path.join(HERE, name), 'w') as f:
        f.write(f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{name}</title>'
                '<link rel="stylesheet" href="../mockups-focus-2026-12-27/src/mock.css"><link rel="stylesheet" href="../mockups-focus-2026-12-27/src/focus.css">'
                f'<link rel="stylesheet" href="collim.css"></head><body><div class="board">{body}</div></body></html>\n')


def chip(text, cls='run'):
    mark = '<span class="spin"></span>' if cls == 'run' else '<span class="tri">▲</span>' if cls == 'warn' else ''
    return f'<span class="chip {cls}">{mark}<span class="t">{text}</span><span class="x">✕</span></span>'


def head(sub, badge):
    return f'<div class="chead"><b>Collimation</b><span class="sub">{sub}</span>{badge}</div>'


SETUP_NAME = 'Newtonian 150/750 · primary'
PW, PH = 324, 186                       # the phone picture's drawing box
DW, DH = 768, 560                       # the desktop picture's drawing box
amt1, dir1, tl1 = turn_words(R1[2])
amt2, dir2, tl2 = turn_words(R2[2])

# ================================================================================================ c01: start, defocus hint
start_panel = (head(SETUP_NAME, '<span class="badge run">measuring</span>') +
               '<div class="cbox quiet"><div class="k">Defocus</div>'
               '<div class="turn"><div class="tx"><div class="big">Defocus more</div><div class="sub">The ring is <b>46 px</b> across. Aim for <b>100 to 160 px</b>: big enough to measure the shadow, small enough to stay sensitive.</div></div></div>'
               '<div class="dband"><div class="ok" style="left:40%;right:22%"></div><div class="me" style="left:17%"></div></div><div style="height:12px"></div></div>'
               '<p class="fb ok">Star near the centre (<b>12 px</b> off). Fast video, 400×400 around it, 1.5 s averaged.</p>'
               '<div class="btnrow2"><span class="btn pri grow two">Teach the screws<small>3 turns, about 3 min</small></span><span class="btn grow two">Measure only<small>an arrow only</small></span></div>'
               '<p class="last">First loosen the three small <b>locking</b> screws a little (between the knobs).</p>')
a = phone('A · Start: the ring, the defocus hint, the two ways in',
          'Opened from Focus › Collimation (a row under the focus buttons). The telescope comes from the optical setup. The picture is the live frame (boiling); the dashed circle is the ring size to aim for. '
          '“Teach the screws” is the primary: naming the screw is the point.',
          start_panel,
          sky(PW, PH, ring(196, 102, 23, (5, -6), boil=True, uid='a', overlay=False, arrow=False) +
              '<circle cx="196" cy="102" r="60" fill="none" stroke="var(--ok)" stroke-width="1.3" stroke-dasharray="6 5"/>'
              '<text x="120" y="40" fill="var(--ok)" font-size="12" font-weight="700" text-anchor="end">aim: this size</text>'),
          chips=chip('Collimation · defocus more'), status='Collimation: defocus more (ring 46 px)', scls='busy')

ok_panel = (head(SETUP_NAME, '<span class="badge run">measuring</span>') +
            '<div class="cbox quiet"><div class="k">Defocus</div>'
            '<div class="turn"><div class="tx"><div class="big">Good size</div><div class="sub">The ring is <b>128 px</b> across; the shadow is <b>38 px</b>. Leave the focuser here until the end.</div></div></div>'
            '<div class="dband"><div class="ok" style="left:40%;right:22%"></div><div class="me" style="left:58%"></div></div><div style="height:12px"></div></div>'
            '<div class="offs"><div><div class="n">9.8 % <small>± 0.3</small></div><div class="v">shadow off the centre<br>of the radius, averaged 1.5 s</div></div></div>'
            '<div class="btnrow2"><span class="btn pri grow two">Teach the screws<small>3 turns, about 3 min</small></span><span class="btn grow two">Measure only<small>an arrow only</small></span></div>')
b = phone('B · Ring at a good size: the averaged picture and the first number',
          'The picture switches to the averaged ring (seeing gone) with the two fitted circles: the disc (dashed, cyan) and the shadow (ember). '
          'The offset is shown from here on, but only as a number and an arrow until the screws are taught.',
          ok_panel,
          sky(PW, PH, ring(196, 102, 60, (6.8, -7.0), uid='b')),
          chips=chip('Collimation · 9.8 %'), status='Collimation: 9.8 % off centre', scls='busy')
page('c01-phone-start.html', a + b)

# ================================================================================================ c02: teach the screws
t1 = (head('Teach the screws', '<span class="badge run">step 1 of 4</span>') + '<div class="steps"><i class="r"></i><i></i><i></i><i></i></div>' +
      '<div class="cbox"><div class="k">Mark the screws</div><div class="turn">' + tube('newt', size=104) +
      '<div class="tx"><div class="big">Label the three knobs A, B, C</div><div class="sub">A piece of tape by each of the <b>big</b> knobs at the back of the tube, in any order. The small screws between them are the locks.</div></div></div></div>'
      '<div class="btnrow2"><span class="btn pri grow">Done, they are marked</span><span class="btn">Cancel</span></div>'
      '<p class="last">The app never sees the screws: your tape is how it names them. Keep the tape on; the next session can use what it learns.</p>')
c1 = phone('C · Teach, step 1: the person marks the screws',
           'A drawing of the tube end for the setup’s type (here the Newtonian’s primary cell from behind). No order is needed: the app learns each letter from its own turn.',
           t1, sky(PW, PH, ring(196, 102, 60, (6.8, -7.0), uid='c1')), chips=chip('Collimation · teaching 1/4'),
           status='Collimation: teaching the screws', scls='busy')

t2 = (head('Teach the screws', '<span class="badge run">step 2 of 4</span>') + '<div class="steps"><i class="d"></i><i class="r"></i><i></i><i></i></div>' +
      '<div class="cbox"><div class="k">Turn one screw</div><div class="turn">' + tube('newt', hot='A', turn=1, size=104) +
      '<div class="tx"><div class="big">Turn A a quarter turn clockwise</div><div class="sub">Clockwise as you look at its head (it tightens). Then let go and wait.</div></div></div></div>'
      '<p class="fb">Before: <b>9.8 %</b>, taken. <b>Watching…</b> the shadow has moved <b>2.1 %</b>; waiting for it to settle (1.5 s steady).</p>'
      '<div class="btnrow2"><span class="btn grow">Turned it: measure now</span><span class="btn">Back</span></div>')
c2 = phone('D · Teach, step 2: one turn of A, and the app watches the shadow move',
           'The app sees the turn by itself (the shadow moves, then stays): no button needed with gloves; “Turned it” is the fallback. '
           'The trail on the picture is the shadow’s centre during the turn.',
           t2, sky(PW, PH, ring(196, 102, 60, (8.6, -6.4), uid='c2', arrow=False) +
                   '<polyline points="200.1,97.8 201.1,98.1 202.5,98.3 203.5,98.6 204.4,98.6" fill="none" stroke="var(--accent)" stroke-width="2" stroke-dasharray="2 2"/>'),
           chips=chip('Collimation · teaching 2/4'), status='Collimation: watching screw A', scls='busy')

t3 = (head('Teach the screws', '<span class="badge run">step 3 of 4</span>') + '<div class="steps"><i class="d"></i><i class="d"></i><i class="r"></i><i></i></div>' +
      '<div class="lrn"><span class="scr ok">A</span><span>clockwise: <b>right, a little down</b></span><span class="r">2.8 %</span></div>'
      '<div class="cbox"><div class="k">Turn one screw</div><div class="turn">' + tube('newt', hot='B', turn=1, size=96) +
      '<div class="tx"><div class="big">Now B, a quarter turn clockwise</div><div class="sub">The same amount as A. Then let go and wait.</div></div></div></div>'
      '<p class="fb ok">A learned: <b>2.8 %</b> per quarter turn, noise <b>± 0.3 %</b>: clear.</p>')
c3 = phone('E · Teach, step 3: A is learned (said in words), now B',
           'Each learned screw gets a line in plain words and its size per quarter turn. A turn that moved the shadow less than 3× the noise asks for a half turn instead.',
           t3, sky(PW, PH, ring(196, 102, 60, (9.3, -5.0), uid='c3', tags=['A'])),
           chips=chip('Collimation · teaching 3/4'), status='Collimation: watching screw B', scls='busy')

t4 = (head('Teach the screws', '<span class="badge ok">learned</span>') + '<div class="steps"><i class="d"></i><i class="d"></i><i class="d"></i><i class="d"></i></div>' +
      '<div class="lrn"><span class="scr ok">A</span><span>clockwise: <b>right, a little down</b></span><span class="r">2.8 %</span></div>'
      '<div class="lrn"><span class="scr ok">B</span><span>clockwise: <b>left and down</b></span><span class="r">3.1 %</span></div>'
      '<div class="lrn"><span class="scr pred">C</span><span>predicted from A and B: <b>up</b></span><span class="r">3.4 %</span></div>'
      '<p class="fb">C is checked the first time it is used. On an SCT the app asks for C too.</p>'
      '<div class="btnrow2"><span class="btn pri grow">Start collimating</span><span class="btn">Teach C too</span></div>'
      '<p class="last">Kept for <b>Newtonian 150/750</b> and this camera angle. Rotate the camera and it asks again.</p>')
c4 = phone('F · Teach, done: the three screws on the picture',
           'Each letter sits on the ring where a clockwise turn of that screw pushes the shadow; C is dashed (predicted). Two turns are enough for three screws at 120°; a third makes it surer.',
           t4, sky(PW, PH, ring(196, 102, 60, (6.8, -7.0), uid='c4', arrow=False, tags=['A', 'B', 'C'], hot='pred')),
           chips=chip('Collimation · learned'), status='Collimation: screws learned', scls='busy')
page('c02-phone-teach.html', c1 + c2 + c3 + c4)

# ================================================================================================ c03: live, which screw
def live(o, rec, prev_fb, hist, sub_extra=''):
    res, k, t, _ = rec
    amt, d, tl = turn_words(t)
    return (head(SETUP_NAME, '<span class="badge ok">learned · good</span>') +
            '<div class="cbox"><div class="k">Next turn</div><div class="turn">' + tube('newt', hot=k, turn=t, size=96) +
            f'<div class="tx"><div class="big">Turn {k} {amt} turn {d}</div><div class="sub">({tl}) · then about <b>{mag(o):.1f} → {res:.1f} %</b>{sub_extra}</div></div></div></div>' +
            prev_fb +
            f'<div class="offs"><div><div class="n">{mag(o):.1f} % <small>± {NOISE}</small></div><div class="v">off centre, of the radius<br>goal: under 1 % (green band)</div></div>{spark(hist)}</div>'
            '<div class="btnrow2"><span class="btn grow">Check the other side</span><span class="btn grow">Save this ring</span><span class="btn grow">End collimation</span></div>'
            '<p class="last">One side of focus, ring 128 px. The goal on this side is not zero: the secondary is offset on purpose.</p>')


l1 = phone(f'G · Live: the screw, the direction and what to expect',
           'The one instruction is the biggest thing on the tab: the letter, the amount, the direction, tighten or loosen, and the offset it should leave. '
           'The picture marks the same letter in ember. The history shows each turn (a turn that made it worse is a yellow dot).',
           live(O1, R1, '<p class="fb warn">The last turn (C) made it worse: <b>6.9 → 7.6 %</b>. B is the better screw for this direction.</p>', HIST),
           sky(PW, PH, ring(196, 102, 60, O1, uid='l1', tags=['A', 'B', 'C'], hot=R1[1])),
           chips=chip(f'Collimation · {mag(O1):.1f} % · turn {R1[1]}'), status=f'Collimation: turn {R1[1]} {amt1} {dir1}', scls='busy')

l2 = phone('H · After the turn: what it did, against what was expected, then the next one',
           'Every turn is checked: seen against predicted. When they agree the learning gets surer; when they do not, the screw’s vector is updated (and after two misses in a row it asks to teach again).',
           live(O2, R2, f'<p class="fb ok">{R1[1]} moved it <b>{mag(O1):.1f} → {mag(O2):.1f} %</b> (expected {R1[0]:.1f}). As learned.</p>', HIST + [mag(O2)],
                sub_extra=''),
           sky(PW, PH, ring(196, 102, 60, O2, uid='l2', tags=['A', 'B', 'C'], hot=R2[1])),
           chips=chip(f'Collimation · {mag(O2):.1f} % · turn {R2[1]}'), status=f'Collimation: turn {R2[1]} {amt2} {dir2}', scls='busy')

dr_panel = (head('SCT 8" · secondary', '<span class="badge warn">paused</span>') +
            '<div class="cbox warn"><div class="k">Star off the axis</div><div class="turn"><div class="tx"><div class="big">Move the star back to the centre</div>'
            '<div class="sub">It is <b>140 px</b> from the centre (limit 60). Off the axis the shadow is pushed aside even when the telescope is collimated, so the number would lie.</div></div></div>'
            '<div class="btnrow2"><span class="btn pri grow">Open the slew pad</span></div>'
            '<p class="last">No mount? Nudge the tube by hand. The measure goes on by itself when the star is back.</p></div>'
            '<div class="offs dis"><div><div class="n">– % <small>was 2.6</small></div><div class="v">paused while off the axis<br>turning the secondary moves the star</div></div>' + spark([7.2, 5.0, 3.9, 2.6]) + '</div>')
l3 = phone('I · Star drifted off the axis (an SCT: turning the secondary moves the star)',
           'The measure stops, the number is greyed with its reason, and the one action is the slew pad (greyed with “Connect the mount first” when there is none, and the text says to nudge by hand). The dashed circle is the on-axis zone.',
           dr_panel,
           sky(PW, PH, ring(252, 70, 50, (14, -4), kind='sct', uid='l3', overlay=False, arrow=False) +
               '<line x1="162" y1="93" x2="214" y2="78" stroke="var(--warn)" stroke-width="2" stroke-dasharray="4 3"/>',
               zone=(162, 93, 30)),
           chips=chip('Star off the axis: re-centre it', 'warn'), status='Collimation paused: re-centre the star', scls='warn')
page('c03-phone-live.html', l1 + l2 + l3)

# ================================================================================================ c04: done, and measure only
def mini(off, uid):
    return f'<svg viewBox="0 0 120 110">{ring(60, 55, 40, off, uid=uid, arrow=False, scale=.7)}</svg>'


done_panel = (head(SETUP_NAME, '<span class="badge ok">collimated</span>') +
              '<div class="cbox ok"><div class="k">Done</div><div class="turn"><div class="tx"><div class="big">0.4 % off centre</div><div class="sub">The two sides average within the noise (± 0.3 %) · 7 turns, 6 min</div></div></div>'
              f'<div class="ba"><div>{mini((6.8, -7.0), "d1")}<b>9.8 %</b>before · 21:08 · saved</div><div>{mini((0.2, 0.35), "d2")}<b>0.4 %</b>after · 21:14 · saved</div></div></div>'
              '<p class="fb warn">Now tighten the <b>locking</b> screws gently: that can move the mirror. Then measure again.</p>'
              '<div class="btnrow2"><span class="btn pri grow">Measure again</span><span class="btn grow">End collimation</span></div>'
              '')
d1 = phone('J · Done: before and after, saved, and the lock check',
           'A Newtonian is done on the average of the inside and the outside of focus (decision 12); an SCT on one side under the goal for 3 rolling windows in a row. Both averaged rings are saved as FITS and PNG with the offset in the header and the file name in local time (ADR 0031). '
           'On a Newtonian the locks come last and can undo the work, so it says so.',
           done_panel, sky(PW, PH, ring(196, 102, 60, (0.2, 0.35), uid='j', arrow=False, tags=['A', 'B', 'C'])),
           chips=chip('Collimation · 0.4 % · collimated', 'ok'), status='Collimation: 0.4 %, collimated')

mo_panel = (head(SETUP_NAME, '<span class="badge warn">guess</span>') +
            '<div class="cbox quiet"><div class="k">Measure only · no screws taught</div><div class="turn">' + tube('newt', size=96, arrow_to=135, guess=True) +
            '<div class="tx"><div class="big">Move the shadow toward C</div><div class="sub"><b>9.8 %</b> off. Drawn from the angle you gave below: a diagonal or a turned camera makes it wrong, so it is <b>a guess</b>.</div></div></div></div>'
            '<div class="field"><span class="lb">Top of the picture is toward knob</span><div class="seg"><span class="on">A</span><span>B</span><span>C</span><span>?</span></div></div>'
            '<div class="field"><span class="lb">A mirror in the train (diagonal)</span><div class="seg"><span>Yes</span><span class="on">No</span></div></div>'
            '<div class="btnrow2"><span class="btn pri grow">Teach the screws instead</span></div>')
d2 = phone('K · Measure only: an arrow in the picture, and a guessed one on the tube',
           'For someone who will not teach. The picture shows the arrow in image directions, which is always right. The tube drawing maps it with the angle the person gives (which knob is at the top of the picture, and whether a diagonal mirrors it), drawn dashed in yellow with the badge GUESS.',
           mo_panel, sky(PW, PH, ring(196, 102, 60, (6.8, -7.0), uid='k')),
           chips=chip('Collimation · 9.8 %'), status='Collimation: 9.8 % off centre', scls='busy')
page('c04-phone-done.html', d1 + d2)

# ================================================================================================ c05: the row, greyed, and the messages
def sbx(m, c=''): return f'<div class="sb"><div class="sbar" style="height:auto;min-height:40px;padding:6px 14px"><span class="m {c}" style="white-space:normal">{m}</span><span class="v">v1.0.0</span></div></div>'


row = lambda k, v, cls='': f'<div class="row {cls}"><div class="t"><div class="k">{k}</div><div class="v">{v}</div></div><span class="ch">›</span></div>'
st = ('<div class="col"><p class="cap">L · The Focus tab row in each case, and what the status bar says<small>The row sits under Find focus / Refocus, above Setup: a task, not a setting. Greyed rows are dashed with the reason written under them (ADR 0021), never hidden.</small></p>'
      '<div class="variants" style="background:var(--bg);padding:10px 14px;border-radius:12px">'
      '<div class="cap2" style="font:700 12px/1.3 system-ui;color:var(--faint);letter-spacing:.04em;text-transform:uppercase">Planet, Moon, Deep sky, Other</div>' +
      row('Collimation', 'Newtonian 150/750 · learned Dec 26 · last 0.4 %') +
      row('Collimation', 'SCT 8" · secondary · screws not taught yet') +
      row('Collimation', 'Refractor 80/480 · measure only (no screws on most refractors)') +
      '<div class="cap2" style="font:700 12px/1.3 system-ui;color:var(--faint);letter-spacing:.04em;text-transform:uppercase;margin-top:8px">Sun profiles</div>'
      '<div class="row off" style="border:1.5px dashed var(--line);border-radius:8px;padding:4px 10px"><div class="t"><div class="k">Collimation</div><div class="v">needs a star at night</div></div></div>'
      '<p class="why">Collimation measures a defocused star. Pick the Planet, Moon, Deep sky or Other profile (More › Profile) to use it.</p>'
      '<div class="cap2" style="font:700 12px/1.3 system-ui;color:var(--faint);letter-spacing:.04em;text-transform:uppercase;margin-top:8px">During a recording</div>'
      '<div class="row off" style="border:1.5px dashed var(--line);border-radius:8px;padding:4px 10px"><div class="t"><div class="k">Collimation</div><div class="v">not while recording</div></div></div>'
      '<p class="why">It uses the camera for its own fast video. Stop the recording first.</p>'
      '<div class="cap2" style="font:700 12px/1.3 system-ui;color:var(--faint);letter-spacing:.04em;text-transform:uppercase;margin-top:8px">Status bar and chips</div>' +
      sbx('Collimation: defocus less (ring 240 px, the shadow edge is too soft)', 'warn') +
      sbx('Collimation: no star found in the window. Centre a bright star', 'warn') +
      sbx('Collimation: the ring is clipped. Lower the gain or the exposure', 'warn') +
      sbx('Collimation: B did not do what it learned (2 misses). Teach again', 'warn') +
      sbx('Collimation: the turns all went the other way. Other side of focus? Learning flipped', 'warn') +
      sbx('Collimation: the camera was rotated 30°. Learning turned with it; check with one turn', 'busy') +
      sbx('Collimation: the ring is not the size the readings started at. Defocus back to it', 'warn') +
      sbx('Collimation: defocus to the other side of focus, then measure it', 'busy') +
      '</div></div>')
page('c05-states.html', st)

# ================================================================================================ c06: desktop
dk_panel = (head(SETUP_NAME, '<span class="badge ok">learned · good</span>') +
            '<div class="cbox"><div class="k">Next turn</div><div class="turn">' + tube('newt', hot=R1[1], turn=R1[2], size=128) +
            f'<div class="tx"><div class="big">Turn {R1[1]} {amt1} turn {dir1}</div><div class="sub">({tl1}) · then about <b>{mag(O1):.1f} → {R1[0]:.1f} %</b>. Let go and wait for it to settle; the app checks the turn by itself.</div></div></div></div>'
            '<p class="fb warn">The last turn (C) made it worse: <b>6.9 → 7.6 %</b>.</p>'
            f'<div class="offs"><div><div class="n">{mag(O1):.1f} % <small>± {NOISE}</small></div><div class="v">off centre, of the radius · goal under 1 %<br>ring 128 px · shadow 38 px · 1.5 s, 92 frames</div></div>{spark(HIST, w=150, h=50)}</div>'
            '<div class="lrn"><span class="scr ok">A</span><span>clockwise: right, a little down</span><span class="r">2.8 %</span></div>'
            '<div class="lrn"><span class="scr ok">B</span><span>clockwise: left and down · 3 turns, all as learned</span><span class="r">3.1 %</span></div>'
            '<div class="lrn"><span class="scr ok">C</span><span>clockwise: up · checked on first use</span><span class="r">3.2 %</span></div>'
            '<div class="btnrow2"><span class="btn">Save ring</span><span class="btn">Teach again</span><span class="btn grow">End collimation</span></div>'
            '<p class="last">Star <b>14 px</b> from the centre (limit 60) · defocus good · Newtonian 150/750 with this camera angle.</p>')
dk = desk('M · Desktop: the same blocks; the picture is large enough to see the averaged ring, both fits, the arrow and the three letters at once',
          dk_panel, sky(DW, DH, ring(384, 280, 190, O1, uid='m', tags=['A', 'B', 'C'], hot=R1[1], scale=1.6), zone=None),
          chips=chip(f'Collimation · {mag(O1):.1f} % · turn {R1[1]}'), status=f'Collimation: turn {R1[1]} {amt1} {dir1}', scls='busy')
page('c06-desktop.html', dk.replace('Solar camera · 1936×1096 · 12-bit', 'Planetary camera · 1936×1096 · 12-bit'))

# ================================================================================================ c07: the Newtonian's two sides, the RC, the type question (owner, 2026-12-28)
q_panel = ('<div class="cbox quiet"><div class="k">Collimation · telescope type</div><div class="turn"><div class="tx"><div class="big">Is this a Ritchey-Chrétien?</div>'
           '<div class="sub">The type was guessed from the optical setup’s name (“RC 8”). Pick the right one before anything is taught.</div></div></div>'
           '<div class="field"><div class="seg"><span>Newtonian</span><span>SCT</span><span class="on">Ritchey-Chrétien</span></div></div>'
           '<div class="field"><div class="seg"><span>Maksutov</span><span>Refractor</span><span>Telescope</span></div></div></div>'
           '<div class="btnrow2"><span class="btn pri grow">Yes, it is a Ritchey-Chrétien</span></div>'
           '<p class="last">A Ritchey-Chrétien is <b>measure only</b>: many have both mirrors adjustable, so naming only the secondary’s screws could mislead.</p>')
n1 = phone('N · The type question (a guessed type is asked about once), and the RC as measure only',
           'Asked once per optical setup, before anything is taught; a setup with an explicit drawing type is not asked. An RC gets the arrow only, like a Maksutov.',
           q_panel, sky(PW, PH, ring(196, 102, 60, (6.8, -7.0), uid='n1', kind='sct')), chips=chip('Collimation · 9.8 %'), status='Collimation: confirm the type of telescope', scls='busy')

side_panel = (head(SETUP_NAME, '<span class="badge run">other side</span>') +
              '<div class="cbox"><div class="k">Other side of focus</div><div class="turn">' + tube('newt', size=96, marked=False) +
              '<div class="tx"><div class="big">Defocus to the other side of focus</div><div class="sub">Bring the ring to the <b>same size (128 px)</b>, then measure. The two sides are averaged: a Newtonian reads zero only on the average, because its secondary is offset on purpose.</div></div></div></div>'
              '<div class="cbox quiet"><div class="k">Defocus</div><div class="turn"><div class="tx"><div class="big">Good size</div><div class="sub">The ring is <b>126 px</b> across; the readings started at <b>128 px</b>.</div></div></div>'
              '<div class="dband"><div class="ok" style="left:40%;right:22%"></div><div class="me" style="left:58%"></div></div><div style="height:12px"></div></div>'
              '<div class="offs"><div><div class="n">−2.9 % <small>± 0.3</small></div><div class="v">this side, averaged 1.5 s</div></div></div>'
              '<div class="btnrow2"><span class="btn pri grow">Measure this side</span><span class="btn">Cancel</span></div>'
              '<p class="last">First side read 3.1 and −0.2 % (right and down).</p>')
o1 = phone('O · A Newtonian: the check on the other side of focus',
           'The first side is where it was taught and corrected. The other side is used only here, at the same ring size; the ring size is checked before the reading (a wrong size greys the button and says so).',
           side_panel, sky(PW, PH, ring(196, 102, 60, (-2.9, 0.2), uid='o1', arrow=False)), chips=chip('Collimation · other side'),
           status='Collimation: defocus to the other side of focus, then measure it', scls='busy')

back_panel = (head(SETUP_NAME, '<span class="badge run">step</span>').replace('step', 'learned · good') +
              '<div class="cbox warn"><div class="k">Back to the first side</div><div class="turn">' + tube('newt', size=96, marked=False) +
              '<div class="tx"><div class="big">Defocus back to the first side</div><div class="sub">The two sides average <b>2.4 %</b>, not near zero. The first side’s goal has moved: defocus back to it at <b>128 px</b> and carry on turning.</div></div></div></div>'
              '<div class="cbox quiet"><div class="k">Defocus</div><div class="turn"><div class="tx"><div class="big">Bring the ring back to the same size</div><div class="sub">The ring is <b>164 px</b> across; the readings started at <b>128 px</b>. The shadow moves with the ring size, so a reading at another size would not match.</div></div></div>'
              '<div class="dband"><div class="ok" style="left:40%;right:22%"></div><div class="me" style="left:66%"></div></div><div style="height:12px"></div></div>'
              '<div class="btnrow2"><span class="btn pri grow">I am back on the first side</span><span class="btn grow">End collimation</span></div>')
p1 = phone('P · The average is not near zero: the first side’s goal moves; and a ring of the wrong size',
           'The first side should now read its first reading less the average (the secondary’s own offset stays). Nothing is measured at another ring size.',
           back_panel, sky(PW, PH, ring(196, 102, 82, (3.1, -0.2), uid='p1', arrow=False)), chips=chip('Collimation · other side'),
           status='Collimation: the ring is not the size the readings started at. Defocus back to it', scls='warn')
page('c07-phone-sides.html', n1 + o1 + p1)
print('ok')
