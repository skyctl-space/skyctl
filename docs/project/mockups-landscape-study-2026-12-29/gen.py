#!/usr/bin/env python3
"""Landscape phone study 2026-12-29: writes the mockup pages (b* = the built app, measured; m* = proposed). Render: node render.mjs 1400 *.html"""
import json, os

HERE = os.path.dirname(os.path.abspath(__file__))
HEAD = ('<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{t}</title>'
        '<link rel="stylesheet" href="../mockups-focus-2026-12-27/src/mock.css">'
        '<link rel="stylesheet" href="../mockups-focus-2026-12-27/src/focus.css">'
        '<link rel="stylesheet" href="src/land.css"></head><body>')
MEAS = json.load(open(os.path.join(HERE, 'built', 'measurements.json')))


def m(size, tab, rec=True):
    return next(r for r in MEAS if r['size'] == size and r['tab'] == tab and r['rec'] == rec)


def sun_svg(uid, w=400, h=300):
    """A white-light Sun in a 4:3 frame, letterboxed (meet) in whatever box holds it."""
    cx, cy, r = w * .47, h * .5, h * .36
    return (f'<svg class="sky" viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid meet"><defs><radialGradient id="g{uid}">'
            '<stop offset="0" stop-color="#f4f1ea"/><stop offset=".8" stop-color="#ddd7cc"/><stop offset=".97" stop-color="#b9b2a6"/><stop offset="1" stop-color="#3a3632"/>'
            f'</radialGradient></defs><rect width="{w}" height="{h}" fill="#000"/><circle cx="{cx}" cy="{cy}" r="{r}" fill="url(#g{uid})"/>'
            f'<circle cx="{cx + r * .3}" cy="{cy - r * .2}" r="3" fill="#2a2420"/><circle cx="{cx + r * .36}" cy="{cy - r * .14}" r="2" fill="#2a2420"/>'
            f'<circle cx="{cx - r * .4}" cy="{cy + r * .3}" r="2.4" fill="#2a2420"/>'
            f'<circle cx="{cx}" cy="{cy}" r="{r + 2}" fill="none" stroke="var(--info)" stroke-width="1.4" stroke-dasharray="5 4"/>'
            f'<line x1="{w / 2}" y1="0" x2="{w / 2}" y2="{h}" stroke="#ff3b3088"/><line x1="0" y1="{h / 2}" x2="{w}" y2="{h / 2}" stroke="#ff3b3088"/></svg>')


RAIL = '<div class="rail">' + ''.join(f'<span class="{c}"><b>{g}</b>{n}</span>' for g, n, c in [
    ('✥', 'Slew', ''), ('⌖', 'Go to', ''), ('⊡', 'Focus', ''), ('⊕', 'Zoom', ''), ('⊖', 'Zoom −', 'dash'), ('⋯', 'Tools', '')]) + '</div>'
VITALS = ('<div class="vitals"><div class="ok">Guide <b>9.1 px</b></div><div class="ok">Buffer <b>12 %</b></div>'
          '<div class="ok">Drops <b>0</b></div><div class="ok">Free <b>245 GB</b></div><div class="off">Flip <b>1 h 50</b></div></div>')
STATS = '<div class="stats mini"><span>32 fps</span><span class="sep"></span><span>1944×1472</span></div>'


def tabs(on):
    marks = {'Camera': 'ok', 'Aim': 'ok', 'Track': 'ok', 'Record': 'dot'}
    return '<div class="tabs">' + ''.join(
        f'<div class="{"on " if t == on else ""}{marks.get(t, "")}"><i></i>{t}</div>' for t in ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) + '</div>'


RECBAR = ('<div class="strip new"><div class="recbar"><span class="stop"></span><div class="tx"><b>Burst 327 of 900</b>'
          '<div>frame 88 · ends 1:16 PM</div></div><span class="btn">Pause</span><div class="bar"><i></i></div></div></div>')
FOOT = ('<div class="lfoot new"><span class="ic">?</span><span class="ic">▤</span><span class="ic">◐</span><span class="ic">⚙</span><span class="ic">⇔</span>'
        '<span class="m">Recording · all well</span></div>')
HIST = ('<svg class="hist" viewBox="0 0 280 46" preserveAspectRatio="none"><path d="M2 44 L4 4 L7 40 L60 41 C110 36 170 30 230 31 L246 40 L278 44 Z" fill="#5fd8ee55" stroke="#5fd8ee" stroke-width="1.5"/></svg>')


def land(tab, panel, extra=''):
    return (f'<div class="dev land"><div class="inset l"></div><div class="inset r"></div><div class="inset b"></div><div class="island"></div><div class="homeind"></div>'
            f'<div class="lgrid">{RAIL}<div class="pic">{sun_svg(tab)}<div class="chips"><span class="chip">Focus <b>1.07</b></span></div>{STATS}{VITALS}</div>'
            f'<div class="lside">{tabs(tab)}<div class="panel">{panel}</div>{RECBAR}</div>{FOOT}</div>{extra}</div>')


def page(name, title, body):
    with open(os.path.join(HERE, name), 'w') as f:
        f.write(HEAD.format(t=name) + body + '</body></html>')


def cap(t, s):
    return f'<p class="cap">{t}<small>{s}</small></p>'


CAMERA = (f'{HIST}<p class="okline">No clipping</p><p class="small">32 fps · sensor 35.1 °C</p><p class="small ok">Flat applied · Dark applied</p>'
          '<div class="exp"><b>Exposure ⓘ</b><span class="val">7.45 ms</span></div><div class="slider"><i></i></div>'
          '<div class="fine"><span class="btn">½×</span><span class="btn">−5%</span><span class="btn v">7450 µs</span><span class="btn">+5%</span><span class="btn">2×</span></div>')
AIM = ('<div class="sw"><div class="tx"><b>Solar tracking</b><small>Solar rate · on</small></div><span class="swt on"></span></div>'
       '<div class="run" style="margin:4px 0"><div class="tt"><span class="badge run" style="margin:0">Slewing</span> Go to the Sun</div><div class="prog"><i></i></div>'
       '<p class="small">12° to go · about 20 s</p></div><div class="stopbig">STOP</div>')
RECORD = ('<div class="sec-head"><h2>This recording</h2><span class="muted" style="font-size:14px">burst 327</span></div>'
          '<div class="cells" style="grid-template-columns:1fr 1fr"><div class="cell ok"><span>Writing</span><b>idle</b><small>drive keeps up</small></div>'
          '<div class="cell"><span>Camera makes</span><b>92 MB/s</b><small>32 fps</small></div><div class="cell"><span>Each burst</span><b>246 MB</b><small>4.2 s</small></div>'
          '<div class="cell"><span>Free</span><b>245 GB</b><small>about 990 bursts</small></div></div>'
          '<h3 class="grp">When the recording finishes by itself</h3><div class="sw"><div class="tx"><b>Send the mount home</b></div><span class="swt"></span></div>')

page('m01-landscape-camera.html', 'Camera', '<div class="board"><div class="col">' + cap(
    'M1 · Proposed: phone in landscape, Camera tab, during a recording (iPhone 14/15, 844 x 390, safe areas hatched)',
    'The picture takes the whole height between the top and the foot row: 390 x 317 px box, 390 x 292 px frame (4:3), 2.5 times today\'s landscape picture and 1.4 times the portrait Camera tab. '
    'It never changes size or place on any tab: only the right column changes. Dashed cyan = new placement of an existing part: the vitals lie over the foot of the picture (ADR 0078 already says "on the picture"), '
    'the recording bar and the Start strip sit at the foot of the right column (under the right thumb), the header\'s five buttons move to a foot row under the picture beside the status line (no wordmark in landscape). '
    'Unchanged: rail (icons only, as on a portrait phone), the six tabs as icons along the top of the right column, the tab panel scrolling inside itself, chips top left, stats pill top right.') +
     land('Camera', CAMERA) + '</div></div>')

page('m02-landscape-aim.html', 'Aim', '<div class="board"><div class="col">' + cap(
    'M2 · Proposed: Aim tab while a Go to runs; the dashed circle is the right thumb\'s reach with the phone held by its right end',
    'The mount\'s STOP is the last thing in the panel, 64 px tall and full column width (the Sky sheet\'s Stop-bar pattern), so it lands in the lower right, where the thumb rests; the recording\'s Stop is under it in the recording bar. '
    'With the phone in one hand the left half (rail, header buttons) needs the other hand: landscape is a two-hand or holder posture. The picture is the same box as on Camera (M1).') +
     land('Aim', AIM, '<div class="thumb"></div>') + '</div></div>')

page('m03-landscape-record.html', 'Record', '<div class="board"><div class="col">' + cap(
    'M3 · Proposed: Record tab during a recording',
    'The Record tab says only what the vitals do not (ADR 0078), in two columns instead of three (the column is 296 px). Today in portrait this is the tab where the picture shrinks most (200 x 150 px, 37 % of the Camera tab); '
    'here it is the same 390 x 292 px frame as every other tab.') + land('Record', RECORD) + '</div></div>')

# M4: portrait option (c), one picture size on every tab
PH_TABS = '<div class="tabs">' + ''.join(f'<div class="{"on" if t == "Record" else ""}"><i></i>{t}</div>' for t in ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) + '</div>'


PV = VITALS.replace('class="vitals"', 'class="vitals" style="margin:0 6px"')
PRB = RECBAR.replace('<div class="strip new">', '').rsplit('</div>', 1)[0]


def portrait(stage_h, panel, label, picw):
    return (f'<div class="col"><p class="cap">{label}</p><div class="dev phone"><div class="hdr"><span class="wm">Sky<i>Ctl</i></span><div class="r"><span>?</span><span>▤</span><span>◐</span><span>⚙</span><span>⇔</span></div></div>'
            f'<div class="body"><div class="stagewrap" style="height:{stage_h}px">{RAIL}<div class="pic" style="flex:none;width:{picw}px;margin:0 auto"><div class="img">{sun_svg("p" + str(stage_h))}</div>{STATS}</div></div>'
            f'{PV}<div class="strip">{PRB}</div>'
            f'<div class="panel">{panel}</div>{PH_TABS}<div class="sbar"><span class="m">Recording · all well</span><span class="v">v1.0.0</span></div></div></div></div>')


page('m04-portrait-fixed.html', 'Portrait fixed', '<div class="board">' +
     portrait(160, RECORD, 'Today (built): Record tab, picture 200 x 150 px<small>Drawn from the built screen: the stage is shorter on Record, Focus and Track than on Camera and Aim, so the Sun jumps in size and place when the tab changes.</small>', 200) +
     portrait(258, RECORD, 'M4 · Option (c): one picture size on every tab (330 x 248 px, the Camera tab\'s)<small>The panel loses about 100 px on Record and scrolls a little more; nothing on the picture moves when the tab changes. No area is gained.</small>', 330) +
     '</div>')

# B1, B2: the built app, measured
def fig(src, w, h, box, caption, scale):
    b = box
    return (f'<figure><div class="fr" style="width:{w * scale + 4}px"><img src="{src}" width="{w * scale}" height="{h * scale}">'
            f'<div class="box" style="left:{b["x"] * scale}px;top:{b["y"] * scale}px;width:{b["w"] * scale}px;height:{b["h"] * scale}px"></div></div><figcaption>{caption}</figcaption></figure>')


def area_caption(r, base):
    l = r['live']
    return f'<b>{r["tab"]}</b>: {l["w"]} x {l["h"]} px, {r["share"]} % of the screen, {round(r["area"] / base * 100)} % of Camera'


base = m('390x844', 'Camera')['area']
page('b01-built-portrait-tabs.html', 'Built portrait', '<div class="board wrap"><div class="col" style="width:100%">' + cap(
    'B1 · Built today (main, simulators): phone portrait 390 x 844, during a recording, the five working tabs. Cyan = the picture box',
    'The picture is a share of the height set per tab (ADR 0022, point 2): 330 x 248 on Camera and Aim, 268 x 201 on Track, 245 x 184 on Focus, 200 x 150 on Record. Its left edge moves from 59 to 124 px. This is the size and place change the owner sees between tabs.') +
     '<div class="shots">' + ''.join(fig(f'built/390x844-{t.lower()}.png', 390, 844, m('390x844', t)['live'], area_caption(m('390x844', t), base), .56) for t in ['Camera', 'Aim', 'Track', 'Focus', 'Record']) + '</div></div></div>')

lb = m('844x390', 'Camera')
page('b02-built-landscape.html', 'Built landscape', '<div class="board wrap"><div class="col" style="width:100%">' + cap(
    'B2 · Built today: phone landscape 844 x 390 (CSS `max-height: 520px and orientation: landscape`), during a recording',
    f'The picture keeps its size and place on every tab (good), but it is only {lb["live"]["w"]} x {lb["live"]["h"]} px, {lb["share"]} % of the screen and {round(lb["area"] / base * 100)} % of the portrait Camera tab: '
    'the header row, the vitals strip, the recording bar and the status bar are stacked under and over it in the left column, and the rail leaves a gap beside it. '
    'On a real iPhone the app also pads 47 px each side (safe area), which these Chromium shots do not show. Hide controls (right) gives 400 x 300.') +
     '<div class="shots">' + fig('built/844x390-camera.png', 844, 390, lb['live'], '<b>Camera</b> (Focus, Aim, Track and Record: the same box)', .62) +
     fig('built/844x390-record.png', 844, 390, m('844x390', 'Record')['live'], '<b>Record</b>', .62) +
     fig('built/hide-844x390.png', 844, 390, {'x': 177, 'y': 0, 'w': 400, 'h': 300}, '<b>Hide controls</b>: 400 x 300 px, no tabs', .62) + '</div></div></div>')

# M5: every picture to the same scale
items = [('Portrait 390 x 844, built', [(t, m('390x844', t)['live']) for t in ['Camera', 'Track', 'Focus', 'Record']], False),
         ('Landscape 844 x 390, built', [('every tab', lb['live']), ('Hide controls', {'w': 400, 'h': 300})], False),
         ('Proposed', [('landscape, iPhone with safe areas (M1)', {'w': 390, 'h': 292}), ('landscape, no side insets (Android)', {'w': 431, 'h': 323}), ('portrait, option (c), every tab', {'w': 330, 'h': 248})], True)]
html = '<div class="board wrap"><div class="col" style="width:100%">' + cap('M5 · Every picture to the same scale (CSS px, 1 : 1)', 'The frame area the Sun is drawn in, per layout and tab. Percentages are of the portrait Camera tab (330 x 248).') + '<div class="scale">'
for g, rs, new in items:
    html += f'<div class="grp">{g}</div>'
    for n, r in rs:
        d = min(r['w'], r['h']) * .72
        html += (f'<div class="it"><div class="r{" new" if new else ""}" style="width:{r["w"]}px;height:{r["h"]}px"><div class="disc" style="width:{d}px;height:{d}px;left:{(r["w"] - d) / 2}px;top:{(r["h"] - d) / 2}px"></div></div>'
                 f'<div class="lb"><b>{n}</b><br>{r["w"]} x {r["h"]} px · {round(r["w"] * r["h"] / base * 100)} %</div></div>')
page('m05-to-scale.html', 'To scale', html + '</div></div></div>')
