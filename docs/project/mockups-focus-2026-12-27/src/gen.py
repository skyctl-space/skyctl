#!/usr/bin/env python3
"""Writes the Focus tab mockups of 2026-12-27 (HTML); render.mjs turns them into PNG. Not product code.

The curves are made from the real session of 2026-12-27 (Lunt with a 3x Barlow, ZWO EAF): peak score 1.14, about 0.8 at 67 steps either side,
about 0.66 at 200 steps; a flip refocus that moved 5 steps. Positions are illustrative."""
import math, os, re

HERE = os.path.dirname(os.path.abspath(__file__))
MARK = re.search(r'<svg class="mk".*?</svg>', open(os.path.join(HERE, '..', '..', 'mockups-2026-12-26', 'src', '05-stats-phone.html')).read(), re.S).group(0)

PEAK = 4282
def score(x, peak=PEAK):
    d = (x - peak) / 67.0
    return 0.62 + 0.52 * math.exp(-d * d)

def curve_svg(passes, w=360, h=104, best=None, start=None, xlabels=None):
    """passes: list of (points [(x, y)], css colour, dashed?). Draws axes ticks with positions."""
    xs = [p[0] for pts, _, _ in passes for p in pts]
    ys = [p[1] for pts, _, _ in passes for p in pts]
    x0, x1 = min(xs), max(xs)
    y0, y1 = min(ys) - 0.05, max(ys) + 0.06
    P, B = 10, 18
    X = lambda x: P + (x - x0) / (x1 - x0) * (w - 2 * P)
    Y = lambda y: h - B - (y - y0) / (y1 - y0) * (h - B - 6)
    out = [f'<svg class="curve" viewBox="0 0 {w} {h}" role="img">']
    out.append(f'<line x1="{P}" x2="{w-P}" y1="{h-B}" y2="{h-B}" stroke="var(--line)" />')
    for lx in (xlabels or [x0, (x0 + x1) // 2, x1]):
        anc = 'start' if lx == x0 else 'end' if lx == x1 else 'middle'
        out.append(f'<text x="{X(lx):.1f}" y="{h-4}" fill="var(--faint)" font-size="11" text-anchor="{anc}">{lx}</text>')
    if start is not None:
        out.append(f'<line x1="{X(start):.1f}" x2="{X(start):.1f}" y1="6" y2="{h-B}" stroke="var(--faint)" stroke-dasharray="3 3" />')
        if best is None or abs(X(start) - X(best)) > 40:
            out.append(f'<text x="{X(start)+3:.1f}" y="15" fill="var(--faint)" font-size="11">start</text>')
    for pts, col, dashed in passes:
        d = ' '.join(f'{X(x):.1f},{Y(y):.1f}' for x, y in pts)
        dash = 'stroke-dasharray="4 3"' if dashed else ''
        out.append(f'<polyline points="{d}" fill="none" stroke="{col}" stroke-width="1.8" {dash}/>')
        for x, y in pts:
            out.append(f'<circle cx="{X(x):.1f}" cy="{Y(y):.1f}" r="3" fill="{col}" />')
    if best is not None:
        out.append(f'<line x1="{X(best):.1f}" x2="{X(best):.1f}" y1="6" y2="{h-B}" stroke="var(--ok)" stroke-width="2" />')
        out.append(f'<text x="{X(best)-4:.1f}" y="15" fill="var(--ok)" font-size="11" text-anchor="end">{best}</text>')
    out.append('</svg>')
    return ''.join(out)

def spark(vals, w=120, h=40):
    lo, hi = min(vals), max(vals)
    pts = ' '.join(f'{2 + i * (w - 4) / (len(vals) - 1):.1f},{h - 4 - (v - lo) / (hi - lo + 1e-9) * (h - 8):.1f}' for i, v in enumerate(vals))
    by = h - 4 - (max(vals) - lo) / (hi - lo + 1e-9) * (h - 8)
    return f'<svg viewBox="0 0 {w} {h}"><line x1="2" x2="{w-2}" y1="{by:.1f}" y2="{by:.1f}" stroke="var(--ok)" stroke-dasharray="3 3"/><polyline points="{pts}" fill="none" stroke="var(--accent)" stroke-width="1.8"/></svg>'

coarse = [(x, score(x)) for x in range(3600, 4401, 100)]
fine = [(x, score(x) + n) for x, n in zip(range(4180, 4381, 25), [0.01, -0.02, 0.02, 0.0, 0.01, -0.01, 0.02, -0.01, 0.0])]
refocus = [(x, score(x, 4282) + n) for x, n in zip(range(4217, 4338, 20), [0.0, 0.02, -0.01, 0.01, 0.0, -0.02, 0.01])]

# --------------------------------------------------------------------------------------------------------------------- screen parts
def header(desk):
    if desk:
        return f'<div class="hdr">{MARK}<span class="wm">Sky<i>Ctl</i></span><span class="on">Online</span><span class="muted" style="font-size:14px">Solar camera · 1936×1096 · 12-bit</span><div class="r"><span>?</span><span>Files</span><span>◐</span><span>⚙</span><span>Hide controls</span></div></div>'
    return f'<div class="hdr">{MARK}<span class="wm">Sky<i>Ctl</i></span><div class="r"><span>?</span><span>▤</span><span>◐</span><span>⚙</span><span>⇔</span></div></div>'

def rail(desk, focus_on=False):
    items = [('✥', 'Slew', ''), ('⌖', 'Go to', ''), ('⊡', 'Focus', 'on' if focus_on else ''), ('⊕', 'Zoom +', ''), ('⊖', 'Zoom −', 'dash')]
    items += [('⟋', 'Stretch', ''), ('◉', 'Prominence', ''), ('⋯', 'Tools', '')] if desk else [('⋯', 'Tools', '')]
    return '<div class="rail">' + ''.join(f'<span class="{c}"><b style="font-size:18px">{i}</b>{t}</span>' for i, t, c in items) + '</div>'

def picture(desk, chips='', hud='', sun=None):
    s = sun or ((300, 300, 280, 110) if desk else (150, 150, 70, 15))
    w, h, l, t = s
    cx, cy = l + w // 2, t + h // 2
    return (f'<div class="pic"><div class="img"><div class="sun" style="width:{w}px;height:{h}px;left:{l}px;top:{t}px"></div>'
            f'<div class="xh" style="left:0;right:0;top:{cy}px;height:1px"></div><div class="xh" style="top:0;bottom:0;left:{cx}px;width:1px"></div>'
            f'<div class="chips">{chips}</div>{hud}</div>'
            '<div class="vitals"><div class="off">Guide <b>off</b></div><div class="off">Buffer <b>idle</b></div><div class="off">Drops <b>–</b></div><div class="ok">Free <b>1.2 TB</b></div><div class="off">Flip <b>–</b></div></div></div>')

def strip(rec=None):
    if rec:
        return f'<div class="strip"><div class="recbar" style="border-color:var(--accent)"><span class="stop"></span><div class="tx"><b>{rec[0]}</b><div>{rec[1]}</div></div><span class="btn">End</span><span class="bar inf"></span></div></div>'
    return '<div class="strip"><div class="seg2"><span class="on">Video</span><span>Still</span></div><span class="btn pri grow">● Start</span><span class="btn">Snap</span></div>'

def tabs(active):
    return '<div class="tabs">' + ''.join(f'<div class="{"on" if t == active else ""}"><i></i>{t}</div>' for t in ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) + '</div>'

def sbar(msg, cls=''):
    return f'<div class="sbar"><span class="m {cls}">{msg}</span><span class="v">v1.0.0</span></div>'

def phone(cap, note, panel, chips='', hud='', status='Ready to record', scls='', active='Focus', rec=None, over=''):
    return (f'<div class="col"><p class="cap">{cap}<small>{note}</small></p><div class="dev phone">{header(False)}<div class="body">'
            f'<div class="stagewrap">{rail(False)}{picture(False, chips, hud)}</div>{strip(rec)}<div class="panel">{panel}</div>{tabs(active)}{sbar(status, scls)}</div>{over}</div></div>')

def desk(cap, panel, chips='', hud='', status='Ready to record', scls=''):
    return (f'<div class="col"><p class="cap" style="max-width:1280px">{cap}</p><div class="dev desk">{header(True)}<div class="body">'
            f'<div class="left"><div class="stagewrap">{rail(True, False)}{picture(True, chips, hud)}</div>{strip()}</div>'
            f'<div class="side">{tabs("Focus")}<div class="panel">{panel}</div></div></div>{sbar(status, scls)}</div></div>')

# --------------------------------------------------------------------------------------------------------------------- Focus tab blocks
def fhead(pos, badge):
    return f'<div class="fhead"><span class="pos"><b>{pos}</b> of 8000 · 18.5 °C</span>{badge}</div>'

PAD = ('<div class="pad"><span class="btn grow">− 50</span><span class="stepsel">step <b>50</b> ▾</span><span class="btn grow">+ 50</span>'
       '<span class="btn dangerline">Stop</span></div>')

def scoreline(n, err, verdict, vals, extra=''):
    return f'<div class="score"><div><div class="n">{n} <small>± {err}</small></div><div class="v">{verdict}{extra}</div></div>{spark(vals)}</div>'

def afbtns(primary='find', dis=False):
    f = '<span class="btn {c}">Find focus<small>wide, then fine</small></span>'.format(c='pri' if primary == 'find' else '')
    r = '<span class="btn {c}">Refocus<small>fine, around here</small></span>'.format(c='pri' if primary == 'refocus' else '')
    return f'<div class="afbtns">{f}{r}</div>'

SETUP = ('<div class="setup"><h3>Setup</h3>'
         '<div class="row"><div class="t"><div class="k">Autofocus</div><div class="v">Find ±400 then ±100 · Refocus ±60</div></div><span class="ch">›</span></div>'
         '<div class="row"><div class="t"><div class="k">Saved position</div><div class="v">Lunt 60 ×3: 4282 (Dec 26)</div></div><span class="ch">›</span></div>'
         '<div class="row"><div class="t"><div class="k">Focuser</div><div class="v">ZWO EAF · max 8000 · backlash 0</div></div><span class="ch">›</span></div>'
         '</div>')

# ===================================================================================================================== pages
def page(name, title, body):
    with open(os.path.join(HERE, name), 'w') as f:
        f.write(f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><link rel="stylesheet" href="mock.css"><link rel="stylesheet" href="focus.css"></head><body><div class="board">{body}</div></body></html>\n')

hist = [0.42, 0.45, 0.44, 0.52, 0.61, 0.75, 0.9, 1.02, 1.1, 1.12, 1.14, 1.13]

# --- f01: phone, the main flow
a = phone('A · Phone, idle: one row of truth, two actions',
          'Where the focuser is and whether it is in focus (badge), the pad, the score in one line, then Find focus and Refocus. '
          'Everything set once is a closed row under Setup. The first screenful holds all you do during a session; nothing to scroll for.',
          fhead(4000, '<span class="badge">not focused today</span>') + PAD +
          scoreline('0.41', '0.03', 'Live sharpness · best <b>0.45</b>', hist[:4]) + afbtns('find') +
          '<p class="last">Find focus looks ±400 steps, then a fine pass ±100 around the peak, by itself. About 3 min.</p>' + SETUP,
          hud='<div class="hudw" style="left:6px;top:6px">Focus<b>0.41</b></div>')

b = phone('B · Find focus running: the fine pass started by itself',
          'One action, two passes (like ASIAIR): no second button. Progress is at the top of the tab, a chip on the picture says it on every tab, '
          'the status bar stops saying "Ready to record". Stop puts the focuser back where it started.',
          fhead(4230, '<span class="badge run">focusing</span>') +
          '<div class="run"><div class="tt">Finding focus · fine pass, point 3 of 9</div>'
          '<div class="stages"><div class="done">Wide ±400 · done<div class="bar"><i style="width:100%"></i></div></div><div>Fine ±100 · 3 of 9<div class="bar"><i style="width:33%"></i></div></div></div>'
          '<div class="legend"><span><i style="background:var(--faint)"></i>wide pass</span><span><i style="background:var(--accent)"></i>fine pass</span></div>' +
          curve_svg([(coarse, 'var(--faint)', True), (fine[:3], 'var(--accent)', False)], start=4000, xlabels=[3600, 4000, 4400]) +
          '<div class="afbtns" style="margin-top:6px"><span class="btn danger">Stop autofocus</span></div>'
          '<p class="last">Stop puts the focuser back at <b>4000</b>, where it started.</p></div>',
          chips='<span class="chip run"><span class="spin"></span><span class="t">Autofocus · fine 3/9</span></span>',
          status='Focusing: fine pass, point 3 of 9', scls='busy')

c = phone('C · Result: said where the decision is made',
          'The badge turns IN FOCUS; one sentence says how far it moved and what the score did; both passes in one curve with positions on the axis. '
          'Save for the optical setup is offered here (not three screens below); Undo goes back. Refocus becomes the primary: it is what you do next.',
          fhead(4282, '<span class="badge ok">in focus 14:02</span>') + PAD +
          '<div class="res ok"><div class="tt">Focus found at 4282</div><p>Moved <b>+282</b> from 4000. Score <b>1.14</b> (was 0.41).</p>' +
          curve_svg([(coarse, 'var(--faint)', True), (fine, 'var(--accent)', False)], best=4282, start=4000, xlabels=[3600, 4000, 4400]) +
          '<div class="btnrow"><span class="btn grow">Save for Lunt 60 ×3</span><span class="btn quiet">Undo: back to 4000</span></div></div>' +
          afbtns('refocus'),
          hud='<div class="hudw" style="left:6px;top:6px">Focus<b>1.14</b></div>')
page('f01-phone-flow.html', 'f01 phone flow', a + b + c)

# --- f02: phone, refocus, setup sheet, periodic refocus
d = phone('D · Refocus: a very fine pass that keeps only a better place',
          'Measure here first, sweep ±60 in 7 points (20-step spacing, 4 bursts each), go to the peak, measure again, keep it only when it is no worse, else go back. '
          'The same run as Focus after the flip.',
          fhead(4282, '<span class="badge ok">in focus 15:04</span>') + PAD +
          '<div class="res ok"><div class="tt">Refocus moved 4277 → 4282 (+5)</div><p>Score <b>1.14</b> at the new place, <b>1.09</b> before. Checked twice; kept.</p>' +
          curve_svg([(refocus, 'var(--accent)', False)], best=4282, start=4277, xlabels=[4217, 4277, 4337]) + '</div>' +
          afbtns('refocus'))

e = phone('E · Setup › Autofocus (closed row, opened as a sheet)',
          'Ranges only; points and bursts stay server defaults (advanced, API). The refocus range is suggested from the last Find focus: the width where the score fell to 75 %.',
          fhead(4282, '<span class="badge ok">in focus 15:04</span>') + PAD + afbtns('refocus'),
          over='<div class="scrim"></div><div class="sheet"><div class="sh"><b>Autofocus</b><span class="btn">Done</span></div>'
               '<span class="lbl">Find focus: look this far either side, then a fine pass by itself</span>'
               '<div class="seg"><span>±200</span><span class="on">±400</span><span>±800</span><span>±1600</span></div>'
               '<span class="lbl">Refocus: look this far either side</span>'
               '<div class="seg"><span>±30</span><span class="on">±60</span><span>±100</span><span>±200</span></div>'
               '<p class="hintbox">From your last Find focus (14:02): the score fell to 75 % at about ±67 steps, so ±60 keeps all 7 points on the slope of the peak.</p>'
               '<span class="lbl">Focus after the flip</span>'
               '<div class="sw"><div class="tx"><b>Refocus after a meridian flip</b><small>Also in Aim › Meridian flip. The recording goes on when it ends.</small></div><span class="tag" style="border-color:var(--accent);color:var(--accent)">on</span></div>'
               '</div>')

f = phone('F · Proposal: refocus every N minutes during a recording',
          'A row of the Record tab’s plan (the plan is where a recording’s decisions live); it runs between bursts, or pauses a continuous recording like the flip does. '
          'While it runs the recording bar says so and the status bar names it.',
          '<h2>This recording</h2><ul class="rows">'
          '<li class="row"><div class="t"><div class="k">Bursts</div><div class="v">60 s every 5 min · until 17:30</div></div><span class="ch">›</span></li>'
          '<li class="row"><div class="t"><div class="k">Keep</div><div class="v">Video (SER)</div></div><span class="ch">›</span></li>'
          '<li class="row new"><div class="t"><div class="k">Refocus</div><div class="v">every 60 min, between bursts · next 16:04</div></div><span class="ch">›</span></li>'
          '<li class="row"><div class="t"><div class="k">Meridian flip</div><div class="v">automatic · then refocus</div></div><span class="ch">›</span></li></ul>'
          '<p class="last">Last refocus 15:04: +5 steps, kept. The log keeps each one (event <b>autofocus_end</b>), so a stack can be traced to it.</p>',
          active='Record', rec=('Refocusing · point 4 of 7', 'Next burst after it ends · 12 of 30 bursts'), status='Refocusing between bursts', scls='busy',
          chips='<span class="chip run"><span class="spin"></span><span class="t">Refocus · 4/7</span></span>')
page('f02-phone-refocus.html', 'f02 phone refocus', d + e + f)

# --- f03: the warnings that say what to do
v = ('<div class="col"><p class="cap">G · Results that say what to do<small>Each failure says where the focuser is now and the one thing to do; the action is a button when the app can do it.</small></p><div class="variants">'
     '<div class="res warn"><div class="tt"><span class="badge warn">kept</span>Refocus kept 4282</div><p>The score changed during the sweep (cloud or seeing): nothing was moved. Try again in a clear spell.</p></div>'
     '<div class="res warn"><div class="tt"><span class="badge warn">stopped</span>Autofocus could not score</div><p>The Sun is no longer in the focus window (it moved since the score was switched on). The focuser is back at <b>4000</b>.</p><div class="btnrow"><span class="btn grow">Re-centre the window and try again</span></div></div>'
     '<div class="res warn"><div class="tt"><span class="badge warn">edge</span>The sharpest point was at the end</div><p>Focus is probably beyond 4400. The focuser went to 4400.</p><div class="btnrow"><span class="btn grow">Find focus from here</span></div></div>'
     '<div class="res"><div class="tt"><span class="badge">stopped</span>Autofocus stopped</div><p>You pressed Stop. The focuser is back at <b>4000</b>, where it started.</p></div>'
     '<div class="res warn"><div class="tt"><span class="badge warn">flat</span>No clear peak</div><p>The scores hardly changed (0.40 to 0.43). Is the Sun in view and the exposure right? The focuser is back at <b>4000</b>.</p></div>'
     '</div></div>')
page('f03-messages.html', 'f03 messages', v)

# --- desktop
dpanel_run = (fhead(4230, '<span class="badge run">focusing</span>') + PAD +
              scoreline('0.98', '0.03', 'Live sharpness · the verdict pauses during autofocus', hist) +
              '<div class="run"><div class="tt">Finding focus · fine pass, point 3 of 9</div>'
              '<div class="stages"><div class="done">Wide ±400 · done<div class="bar"><i style="width:100%"></i></div></div><div>Fine ±100 · 3 of 9<div class="bar"><i style="width:33%"></i></div></div></div>' +
              curve_svg([(coarse, 'var(--faint)', True), (fine[:3], 'var(--accent)', False)], w=380, h=150, start=4000, xlabels=[3600, 3800, 4000, 4200, 4400]) +
              '<div class="afbtns" style="margin-top:6px"><span class="btn danger">Stop autofocus</span></div>'
              '<p class="last">Stop puts the focuser back at <b>4000</b>, where it started.</p></div>' + SETUP)
dpanel_done = (fhead(4282, '<span class="badge ok">in focus 14:02</span>') + PAD +
               scoreline('1.14', '0.03', '<b>Sharper</b> · best 1.14, you are at the best', hist) +
               '<div class="res ok"><div class="tt">Focus found at 4282</div><p>Moved <b>+282</b> from 4000. Score <b>1.14</b> (was 0.41). Wide pass ±400, then fine ±100.</p>' +
               curve_svg([(coarse, 'var(--faint)', True), (fine, 'var(--accent)', False)], w=380, h=150, best=4282, start=4000, xlabels=[3600, 3800, 4000, 4200, 4400]) +
               '<div class="btnrow"><span class="btn grow">Save for Lunt 60 ×3</span><span class="btn quiet">Undo: back to 4000</span></div></div>' +
               afbtns('refocus') + SETUP)
page('f04-desktop-running.html', 'f04 desktop running',
     desk('H · Desktop, Find focus in its fine pass: same blocks, more room for the curve; the chip and the status bar carry it on any tab.', dpanel_run,
          chips='<span class="chip run"><span class="spin"></span><span class="t">Autofocus · fine 3/9</span></span>',
          hud='<div class="hudw" style="left:8px;top:52px">Focus<b>0.98</b></div>', status='Focusing: fine pass, point 3 of 9', scls='busy'))
page('f05-desktop-result.html', 'f05 desktop result',
     desk('I · Desktop, after Find focus: result, Save and Undo in one place; Refocus is now the primary.', dpanel_done,
          hud='<div class="hudw" style="left:8px;top:8px">Focus<b>1.14</b></div>'))
print('ok')
