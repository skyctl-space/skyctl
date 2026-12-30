#!/usr/bin/env python3
"""Mockups of "Warm up and disconnect" for cooled cameras (2026-12-30, ADR 0099 draft, issue #1300 item 3). Writes one HTML board per
screen next to this file; render.mjs turns them into PNG in the folder above. Not product code.

Two families, each in the approved language of its screen:
- the solar and planetary screen (phone first, 390 x 844) and the Settings dialog (1440 x 900): mock.css + updates.css (night tokens
  copied from web/src/styles.css, as in mockups-updates-2026-12-29) + warmup.css; the Cooler section follows CoolerPanel.tsx;
- the deep-sky Equipment page (1180 x 820): the approved visual language of docs/project/deep-sky/visual (lib.py, approved-ds.css),
  imported from there; the Inspector follows web/src/deepsky/devices/CameraInspector.tsx.

The story is the same on every board: a cooled camera (a QHY miniCam8M, the camera of issue #1300) held at -10 C with 42 % power at
05:07 in the morning; a warm-up over 10 minutes; the sensor read 9.0 C when the cooler was switched on, so the end estimate is 9 C.
Every time, temperature and power here is invented."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
VISUAL = os.path.normpath(os.path.join(HERE, '..', '..', 'deep-sky', 'visual'))
MARK = '<img class="mk" src="logo-mark.svg" alt="">'
VER = 'v1.0.0-beta6'

# ------------------------------------------------------------------ shared numbers

def ramp_series(state):
    """(temps, powers) over the last 15 minutes, one point each 30 s: held at -10 C / 42 % for 10 minutes, then 5 minutes of warm-up."""
    t, p = [], []
    for k in range(31):
        if k < 20 or state == 'on':
            t.append(-10.0 + (0.1 if k % 7 == 0 else 0)); p.append(42 + (k % 5) * .6)
        else:
            j = k - 20
            t.append(-10 + j * 0.84); p.append(max(0, 42 - j * 2.4))
    if state == 'cancelled':
        t[-1] = -1.1; p[-1] = 19
    return t, p


def poly(vals, w, h, lo, hi, attrs):
    n = len(vals)
    pts = ' '.join(f'{4 + i * (w - 8) / (n - 1):.1f},{h - 4 - (v - lo) / (hi - lo) * (h - 8):.1f}' for i, v in enumerate(vals))
    return f'<polyline points="{pts}" fill="none" {attrs}/>'


def graph(state, w=360, h=64):
    t, p = ramp_series(state)
    return (f'<div class="graph" style="height:{h}px"><svg viewBox="0 0 {w} {h}" preserveAspectRatio="none">'
            + poly(p, w, h, -5, 100, 'stroke="var(--muted)" stroke-width="1.5" stroke-dasharray="3 3"')
            + poly(t, w, h, -12, 12, 'stroke="var(--info)" stroke-width="2"') + '</svg></div>'
            + '<div class="legend2"><span><i></i>sensor °C</span><span><i class="d"></i>cooler power</span><span style="margin-left:auto">last 15 min</span></div>')


# ================================================================== the solar screen (phone) and Settings (desktop)

RAIL_SVG = {
    'slew': '<path d="M10 3v14M3 10h14M10 3l-2 2M10 3l2 2M10 17l-2-2M10 17l2-2M3 10l2-2M3 10l2 2M17 10l-2-2M17 10l-2 2"/>',
    'goto': '<circle cx="10" cy="10" r="6"/><circle cx="10" cy="10" r="2"/><path d="M10 1v3M10 16v3M1 10h3M16 10h3"/>',
    'zoom': '<circle cx="9" cy="9" r="5.5"/><path d="M13 13l4 4M9 6.5v5M6.5 9h5"/>',
    'tools': '<path d="M4 6h12M4 10h12M4 14h12"/>',
}


def svg20(d):
    return f'<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{d}</svg>'


def phone(panel, msg='Ready to record', mcls='', tab='Camera', strip=None, over='', chip='', nocam=False):
    hdr = ('<div class="hdr">' + MARK + '<span class="wm">Sky<i>Ctl</i></span>'
           '<div class="r"><span>?</span><span>▭</span><span>◐</span><span>⚙</span><span>⇤</span></div></div>')
    rail = '<div class="rail">' + ''.join(f'<span>{svg20(d)}</span>' for d in RAIL_SVG.values()) + '</div>'
    moon = '' if nocam else '<div class="moonish" style="left:70px;top:40px;width:150px;height:150px"></div>'
    pic = f'<div class="pic"><div class="img">{moon}{chip}</div></div>'
    vit = ('<div class="vitals"><div class="off">Guide<b>off</b></div><div class="off">Buffer<b>idle</b></div><div class="off">Drops<b>–</b></div>'
           '<div class="ok">Free<b>1.4 TB</b></div><div class="off">Flip<b>–</b></div></div>')
    if strip is None:
        strip = ('<div class="strip"><div class="seg2"><span class="on">Video</span><span>Still</span></div>'
                 '<span class="btn pri grow">Start · 100 frames</span><span class="btn">Snap</span></div>')
    tabs = '<div class="tabs">' + ''.join(f'<div class="{"on" if n == tab else ""}"><i></i>{n}</div>' for n in ('Camera', 'Focus', 'Aim', 'Track', 'Record', 'More')) + '</div>'
    sbar = f'<div class="sbar"><span class="m {mcls}">{msg}</span><span class="v">{VER}</span></div>'
    body = f'<div class="body"><div class="stagewrap">{rail}{pic}</div>{vit}{strip}<div class="panel">{panel}</div>{tabs}{sbar}</div>'
    return f'<div class="dev phone">{hdr}{body}{over}</div>'


def btn(text, kind=''):
    return f'<span class="btn {kind}">{text}</span>'


def badge(text, tone=''):
    return f'<span class="badge {tone}">{text}</span>'


def sw(on=True, grey=False):
    return f'<span class="swt{" on" if on else ""}{" grey" if grey else ""}"><i></i></span>'


def cooler_head(summary, open_=True):
    return f'<div class="disc"><div class="dh"><span class="tri">{"▼" if open_ else "▶"}</span><b>Cooler</b><span class="sum">{summary}</span></div>'


def cooler_switch(on=True, hint='Holding the sensor at the target.'):
    return f'<div class="swl"><div class="tx"><b>Cooler</b><small>{hint}</small></div>{sw(on)}</div>'


def target(t, dis=False, why=''):
    pos = (t + 50) / 100 * 100
    w = f'<p class="gate-why">{why}</p>' if why else ''
    return (f'<div class="rng{" dis" if dis else ""}"><div class="top">Target temperature<span>{t} °C</span></div>'
            f'<div class="tr"><i style="left:calc({pos:.0f}% - 12px)"></i></div></div>{w}')


def specs(temp, power):
    return f'<div class="specs"><span>Sensor <b>{temp}</b></span><span>Cooler power <b>{power}</b></span></div>'


WARM_BTN = '<div class="btnrow new">' + btn('Warm up…', 'sm') + '<span class="hint-text" style="flex:2;margin:0">Raises the target slowly, then switches the cooler off.</span></div>'
HINT_OFF = '<p class="hint-text">Switching the cooler off is immediate. To warm the sensor slowly before you unplug the camera, use <b>Warm up</b>.</p>'

# ---- the panels

P_ON = (cooler_head('<span class="snow">❄</span> on, −10 °C · −10.0 °C · 42 %') + cooler_switch() + WARM_BTN
        + target(-10) + specs('−10.0 °C', '42 %') + graph('on') + '</div>')

WBOX_MID = ('<div class="wbox new"><div class="k">' + badge('Warming up', 'run') + '<span>about 5 min left · then: stay connected</span></div>'
            '<div class="big"><b>−1.6 °C</b><span>18 % power · target −1 °C</span></div>'
            '<div class="bar"><i style="width:44%"></i></div><div class="scale"><span>−10 °C at 05:07</span><span>+1 °C every 32 s</span><span>about 9 °C</span></div>'
            '<p>Off when its power stays at 0 %.</p>'
            '<div class="btnrow" style="margin-top:6px">' + btn('Cancel warm-up', 'sm') + '</div></div>')

P_WARM = (cooler_head('<span class="snow">❄</span> warming up · −1.6 °C · 18 %') + WBOX_MID + graph('warm', h=48)
          + cooler_switch(True, 'Off switches the cooler off at once and ends the warm-up.')
          + target(-1, why='Moving the target ends the warm-up and keeps the new target.') + '</div>')

P_CANCELLED = (cooler_head('<span class="snow">❄</span> on, −1 °C · −1.1 °C · 19 %')
               + '<div class="wbox info"><div class="k">' + badge('Cancelled', 'info') + '<span>at 05:12, by you</span></div>'
               '<p style="color:var(--fg)">The cooler holds −1 °C. Switch it off, set another target, or warm up again.</p></div>'
               + cooler_switch() + '<div class="btnrow">' + btn('Warm up…', 'sm') + '<span style="flex:2"></span></div>'
               + target(-1) + specs('−1.1 °C', '19 %') + '</div>')

NOCAM = ('<div class="camnone"><b>No camera connected</b>The camera was warmed up to 8.4 °C, its cooler switched off and it was disconnected at 05:17.</div>'
         '<div class="btnrow">' + btn('Find cameras', 'sm') + '</div>')
NOCAM_COLD = ('<div class="camnone" style="border-color:var(--warn)"><b>No camera connected</b>Disconnected at 05:07 with its cooler on (−10 °C). It may keep cooling while it has power.</div>'
              '<div class="btnrow">' + btn('Find cameras', 'sm') + '</div>')

CONFIRM = ('<div class="confirm new" role="alertdialog"><h4>Disconnect the camera?</h4>'
           '<p>The cooler is on: the sensor is at <b>−10.0 °C</b>, <b>42 %</b> power. A camera left powered may keep cooling after SkyCtl lets it go, with nothing regulating it.</p>'
           '<p>QHY cameras do. QHY advises lowering the cooler slowly before cutting its power.</p>'
           '<div class="stack">' + btn('Warm up, then disconnect', 'pri') + btn('Disconnect now') + btn('Keep the camera connected') + '</div></div>')

P_DISC = (cooler_head('<span class="snow">❄</span> on, −10 °C · −10.0 °C · 42 %', False) + '</div>' + CONFIRM)

P_REC = (cooler_head('<span class="snow">❄</span> on, −10 °C · −10.0 °C · 42 %') + cooler_switch()
         + '<div class="btnrow">' + btn('Warm up…', 'sm dis') + '<span style="flex:2"></span></div>'
         + '<p class="gate-why new">Not while recording: the sensor\'s temperature would change during it. Stop the recording first.</p>'
         + target(-10) + specs('−10.0 °C', '42 %') + graph('on') + '</div>')

SHEET = ('<div class="scrim"></div><div class="sheet new" style="z-index:9"><div class="grab"></div><h3>Warm up the camera</h3>'
         '<p class="hint-text" style="font-size:14px">The target rises 1 °C at a time from −10 °C, the cooler\'s power falls, and the cooler is switched off when it has nothing left to do.</p>'
         '<div class="lbl">Over</div><div class="seg"><span>5 min</span><span class="on">10 min</span><span>20 min</span></div>'
         '<div class="lbl">Then</div><div class="seg"><span class="on">Stay connected</span><span>Disconnect the camera</span></div>'
         '<p class="hint-text">About 10 min. A recording cannot start until it is done. You can cancel at any time.</p>'
         '<div class="stack">' + btn('Warm up', 'pri') + btn('Cancel') + '</div></div>')

STRIP_GREY = ('<div class="strip"><div class="seg2"><span class="on">Video</span><span>Still</span></div>'
              '<span class="btn dis grow new"><span>Start · 100 frames<br><span style="font-weight:500;font-size:12.5px">Cancel warm-up first</span></span></span>'
              '<span class="btn">Snap</span></div>')
STRIP_REC = ('<div class="strip"><div class="recbar"><span class="stop"></span><div class="tx"><b><span class="recdot"></span>00:42</b>'
             '<div>Burst 3 of 20 · 300 frames each</div></div><span class="btn">Pause</span></div></div>')

P_RECORD = ('<ul class="rows"><li class="row"><div class="t"><div class="k">What to record</div><div class="v">Video · 100 frames · keep video</div></div><span class="ch">›</span></li>'
            '<li class="row"><div class="t"><div class="k">When to stop</div><div class="v">After 20 bursts</div></div><span class="ch">›</span></li>'
            '<li class="row"><div class="t"><div class="k">Where</div><div class="v">USB drive · 1.4 TB free</div></div><span class="ch">›</span></li></ul>')

MSG_WARM = 'Warming the camera up: −1.6 °C, 18 % power, about 5 min left. <span class="tap">Cancel in Cooler ›</span>'


def board(name, title, cols, wide=False):
    body = ''.join(f'<div class="col"><p class="cap">{cap}</p>{dev}</div>' for cap, dev in cols)
    html = (f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><link rel="stylesheet" href="mock.css">'
            f'<link rel="stylesheet" href="updates.css"><link rel="stylesheet" href="warmup.css"></head>'
            f'<body><div class="board{" wide" if wide else ""}">{body}</div></body></html>')
    with open(os.path.join(HERE, name + '.html'), 'w') as f:
        f.write(html)


board('w01-action-phone', 'w01 action phone', [
    ('w01a · Camera tab › Cooler, cooler on. A plain <b>Warm up…</b> beside the switch (dashed cyan: new). The switch is unchanged: Off is immediate (ADR 0040).',
     phone(P_ON)),
    ('w01b · Warm up… opens a sheet: over how long (the pace; the real end is the power reaching 0 %) and what then. One ember button.',
     phone(P_ON, over=SHEET)),
])

board('w02-progress-phone', 'w02 progress phone', [
    ('w02a · Warming up: the temperature and the power in big type, the target, a progress bar from where it started to the estimate, '
     'the graph with the sensor rising and the power falling. <b>Cancel warm-up</b>. The status bar says it on every tab.',
     phone(P_WARM, MSG_WARM, 'info', strip=STRIP_GREY)),
    ('w02b · Another tab during the warm-up: Start is greyed in the 58 px strip, with the way out on its second line (no line that moves the panel).',
     phone(P_RECORD, MSG_WARM, 'info', tab='Record', strip=STRIP_GREY)),
])

board('w03-cancel-done-phone', 'w03 cancel and done phone', [
    ('w03a · Cancelled: nothing is switched off; the cooler holds the target it had reached. The message says what to do next.',
     phone(P_CANCELLED, 'Warm-up cancelled: the cooler holds −1 °C. Switch it off or set a target in Cooler.', 'info')),
    ('w03b · Done, with "Then: disconnect": the cooler went off when its power stayed at 0 %, the camera was closed, and the status bar says it may be unplugged.',
     phone(NOCAM, nocam=True, strip='', msg='The camera is warmed up (8.4 °C), its cooler is off and it is disconnected: you can unplug it.', mcls='ok')),
])

board('w04-disconnect-warning-phone', 'w04 disconnect warning phone', [
    ('w04a · Disconnect with the cooler on: the existing inline confirmation gains the cooler paragraph and three buttons. '
     'The QHY sentence shows for a QHY camera only. "Disconnect now" leaves the cooler as it is.',
     phone(P_DISC)),
    ('w04b · After "Disconnect now": a warning stays in the status bar until a camera opens or it is dismissed.',
     phone(NOCAM_COLD, nocam=True, strip='', msg='The camera was disconnected with its cooler on (−10 °C). It may keep cooling: reconnect it to warm it up.', mcls='warn')),
])

board('w05-recording-phone', 'w05 recording phone', [
    ('w05 · A recording runs: Warm up is greyed (dashed) with its reason under it. The Off switch stays usable, as today.',
     phone(P_REC, 'Recording', strip=STRIP_REC)),
])

# ---- the status bar messages


def bar(msg, mcls=''):
    return f'<div class="sbar"><span class="m {mcls}">{msg}</span><span class="v">{VER}</span></div>'


BARS = ('<div class="bars">'
        '<p class="lab"><code>cooler.warming</code> · info, while it runs, on every tab; the tap opens Cooler (Camera tab) or the Inspector (deep sky)</p>'
        + bar(MSG_WARM, 'info')
        + '<p class="lab">The same, started by Shut down (Settings › Power and computer)</p>'
        + bar('Shutting down after the warm-up: −1.6 °C, 18 % power, about 5 min. <span class="tap">Cancel in Power and computer ›</span>', 'info')
        + '<p class="lab"><code>notice.cooler_warmup_done</code> · ok, "Then: stay connected"</p>'
        + bar('The camera is warmed up (8.4 °C) and its cooler is off.', 'ok')
        + '<p class="lab"><code>notice.cooler_warmup_done_disconnected</code> · ok, "Then: disconnect the camera"</p>'
        + bar('The camera is warmed up (8.4 °C), its cooler is off and it is disconnected: you can unplug it.', 'ok')
        + '<p class="lab"><code>notice.cooler_warmup_cancelled</code> · info</p>'
        + bar('Warm-up cancelled: the cooler holds −1 °C. Switch it off or set a target in Cooler.', 'info')
        + '<p class="lab"><code>notice.cooler_warmup_time_cap</code> · warn: the power did not reach 0 % within twice the chosen time</p>'
        + bar('The cooler was switched off after 20 min although it still worked (3.0 °C, 9 % power): the sensor may be colder than the air.', 'warn')
        + '<p class="lab"><code>notice.cooler_warmup_stopped</code> · warn: the camera stopped answering (or an error)</p>'
        + bar('The warm-up stopped at −1.6 °C: the camera stopped answering. Its cooler may still be on.', 'warn')
        + '<p class="lab"><code>camera.disconnected_cooler_on</code> · warn, until a camera opens or Dismiss</p>'
        + bar('The camera was disconnected with its cooler on (−10 °C). It may keep cooling: reconnect it to warm it up.', 'warn')
        + '</div>')

board('w07-status-bar', 'w07 status bar', [
    ('w07 · The status-bar messages of a warm-up (desktop width; a phone shows the same line, cut with an ellipsis, the whole text behind the chevron).', BARS),
], wide=True)

# ---- Settings › Power and computer: Shut down

SETTINGS = [('BOX AND ACCESS', None), ('Box', 'skyctl · Deep sky'), ('Security', 'Password set'), ('Wi-Fi', 'Hotspot on'), ('Language', 'English'),
            ('PLACE AND COMPUTER', None), ('Site and clock', 'Set · clock from this computer'), ('Storage', 'USB drive · 1.4 TB free'),
            ('Power outputs', '4 ports · 2 on'), ('Power and computer', '12.3 V in · 41 °C'), ('Updates', 'up to date'), ('Advanced', 'RAM buffer 1024 MB'),
            ('HELP AND RECORDS', None), ('Help and records', 'Guides, logs, about')]


def slist():
    out = []
    for t, s in SETTINGS:
        if s is None:
            out.append(f'<div class="sgrp">{t}</div>')
        else:
            out.append(f'<div class="srow{" on" if t == "Power and computer" else ""}"><span class="smain"><b>{t}</b><small>{s}</small></span><span class="chev">›</span></div>')
    return ''.join(out)


def settings(page, msg='Ready', mcls='', over=''):
    app = ('<div class="hdr">' + MARK + '<span class="wm">Sky<i>Ctl</i></span><span class="on">Online</span>'
           '<div class="r"><span>?</span><span>◐</span><span>⚙</span></div></div><div class="body" style="background:#0b0908"></div>'
           f'<div class="sbar"><span class="m {mcls}">{msg}</span><span class="v">{VER}</span></div>')
    dlg = (f'<div class="sdlg"><div class="sdh"><b>Settings</b><span class="x">✕</span></div><div class="sdb"><div class="slist">{slist()}</div>'
           f'<div class="spage"><h2>Power and computer</h2>{page}</div></div></div>')
    return f'<div class="dev desk">{app}<div class="scrim"></div>{dlg}{over}</div>'


def stbox(tone, head, paras, buttons=''):
    ps = ''.join(f'<p>{p}</p>' for p in paras)
    br = f'<div class="br">{buttons}</div>' if buttons else ''
    return f'<div class="stbox {tone}"><div class="k">{head}</div>{ps}{br}</div>'


PC = (stbox('', 'This box', ['SkyCtl OS on a Raspberry Pi CM4 · 12.3 V in · 41 °C · up 9 h 40 min'])
      + '<div class="lbl">Restart or shut down</div><div class="br" style="display:flex;gap:8px">' + btn('Restart…') + btn('Shut down…') + '</div>'
      + '<p class="why">The 12 V ports go off while the box restarts and come back only as set in Power, At power-on.</p>')

SD_CONFIRM = ('<div class="scrim in"></div><div class="cdlg"><h3>Shut the box down?</h3>'
              '<p class="hint-text" style="font-size:14px">Nothing is recording and no run is going. Power the box on by hand to use it again.</p>'
              '<div class="swrow"><div class="t"><b>Switch the 12 V ports off first</b><small>2 ports are on now; a dew heater left on would drain a battery. '
              'A camera powered from a port loses its cooler power when its port goes off.</small></div>' + sw(True) + '</div>'
              '<div class="swrow new"><div class="t"><b>Warm the camera up first</b><small>Its cooler is on (−10 °C, 42 % power). About 10 min: the box shuts down '
              'when the cooler has nothing left to do. You can cancel until then.</small></div>' + sw(True) + '</div>'
              '<div class="br">' + btn('Cancel') + btn('Warm up and shut down', 'pri') + '</div></div>')

PC_WARM = (stbox('run', 'Shutting down after the warm-up',
                 ['Asked at 05:12 from this computer.',
                  '<ul class="chk"><li class="run">Warming the camera up: −1.6 °C, 18 % power, about 5 min left<div class="bar" style="width:320px"><i style="width:44%"></i></div></li>'
                  '<li class="todo">Switch the cooler off</li><li class="todo">Switch the 12 V ports off (2 are on)</li><li class="todo">Power off</li></ul>'],
                 btn('Cancel the shut down') + '<span class="why" style="margin:0">Cancel leaves everything on: the cooler holds the target it reached.</span>')
           + '<div class="lbl">Meanwhile</div><ul class="chk"><li class="warn">Recording, runs and Go to are locked until the box is off. The picture still works.</li>'
           '<li>If the camera stops answering, the box still shuts down (you asked for it), and says why first.</li></ul>')

board('w06-shutdown-confirm-desktop', 'w06 shut down confirm', [
    ('w06a · Settings › Power and computer › Shut down… with a cooler on: a new switch, on by default, "Warm the camera up first". '
     'The 12 V ports go off after the warm-up and the cooler off, not before.',
     settings(PC, over=SD_CONFIRM)),
], wide=True)

board('w06-shutdown-warming-desktop', 'w06 shut down warming', [
    ('w06b · The shut down waits for the warm-up: the steps in order, the running one as a ring, Cancel. Every page says it in the status bar.',
     settings(PC_WARM, 'Shutting down after the warm-up: −1.6 °C, 18 % power, about 5 min. <span class="tap">Cancel in Power and computer ›</span>', 'info')),
], wide=True)

# ================================================================== deep sky: Equipment › Camera Inspector (1180 x 820)

sys.path.insert(0, VISUAL)
import lib  # noqa: E402
from lib import badge as dbadge, ic, ring, runbar, statbar, topbar, device, rig_newton, wheelring, dial, series  # noqa: E402
import look  # noqa: E402

lib.EXT_CSS += look.LOOK_CSS + r"""
.capds{font:700 14px/1.35 system-ui;color:#f3ece7;max-width:1180px;margin:0 0 10px}
.capds small{display:block;font-weight:500;color:#cdc5c0;margin-top:3px}
body{padding:18px 24px 24px}
.stat .inf{color:var(--info)}
.newd{outline:2px dashed #5fd8ee;outline-offset:2px;border-radius:9px}
.wprog{border:1px solid var(--accent);border-radius:9px;padding:8px 10px;display:flex;flex-direction:column;gap:6px;background:var(--bg)}
.wprog .hd{display:flex;align-items:center;gap:8px;font-size:12.5px;color:var(--muted)}
.wprog .pb{height:6px;border-radius:3px;background:var(--line-soft);position:relative;overflow:hidden}
.wprog .pb i{position:absolute;left:0;top:0;bottom:0;background:var(--accent);border-radius:3px}
.wprog .sc{display:flex;justify-content:space-between;font-size:11.5px;color:var(--faint)}
.wprog.info{border-color:var(--info)}
.dconf{border:1px solid var(--bad);border-radius:9px;padding:10px 12px;display:flex;flex-direction:column;gap:7px;background:var(--bg)}
.dconf h4{margin:0;font-size:14px}
.dconf p{margin:0;font-size:12.5px;color:var(--muted);line-height:1.35}.dconf p b{color:var(--fg)}
.dconf .btnrow{flex-direction:column;align-items:stretch}
.dsheet{border:1px solid var(--line);border-radius:9px;padding:10px 12px;display:flex;flex-direction:column;gap:8px;background:var(--bg)}
.dsheet h4{margin:0;font-size:14px}
.dsheet p{margin:0;font-size:12.5px;color:var(--muted);line-height:1.35}
.dsheet .lb{font-size:12px;color:var(--faint)}
.dis{border-style:dashed!important;background:transparent!important;color:var(--disabled-fg,#9a918b)!important}
"""

W, H = 710, 470
TOP_X = [6, 181, 356, 534]
TOP_Y = 8
BOT_Y = 396
CH = 66


def co(title, icon, b, s, m, sel=False):
    return (f'<div class="co {"sel" if sel else ""}" style="left:{{x}}px;top:{{y}}px">'
            f'<div class="t">{ic(icon, "s")}{title}{b}</div><div class="s">{s}</div><div class="m">{m}</div></div>')


def rig_panel(d, items, sel):
    ox, oy, s = d.fit(W, BOT_Y - TOP_Y - CH - 20, 4)
    oy += TOP_Y + CH + 10
    body = d.svg(ox, oy, s, sel)
    lead = boxes = ''
    for part, row, col, html in items:
        x = TOP_X[col]
        y = TOP_Y if row == 0 else BOT_Y
        boxes += html.replace('{x}', str(x)).replace('{y}', str(y))
        if part in d.anch:
            ax, ay = d.anch[part]
            ax = ox + ax * s
            ay = oy + ay * s
            bx = x + 84
            by = y + CH if row == 0 else y
            c = 'sel' if part == sel else ''
            lead += f'<path class="cl {c}" d="M{bx} {by} L{ax:.1f} {ay:.1f}"/><circle class="ca {c}" cx="{ax:.1f}" cy="{ay:.1f}" r="3.2"/>'
    return f'<div class="rigwrap" style="width:{W}px;height:{H}px;flex:none"><svg viewBox="0 0 {W} {H}">{body}{lead}</svg>{boxes}</div>'


def dplot(state, w=340, h=58):
    t, p = ramp_series(state)
    pl = series(t, w, h, -12, 12, 'stroke="var(--info)" stroke-width="1.6"')
    pw = series(p, w, h, -5, 160, 'stroke="var(--faint)" stroke-width="1" stroke-dasharray="3 3"')
    return (f'<div class="plot" style="height:{h}px"><svg viewBox="0 0 {w} {h}">{pl}{pw}<text x="{w-4}" y="12" text-anchor="end" fill="var(--faint)" font-size="10">last 15 min</text></svg></div>'
            '<div class="legend"><span><i style="border-color:var(--info)"></i>sensor °C</span><span><i class="d" style="border-color:var(--faint)"></i>cooler power</span></div>')


def target_ctl(t, dis=False):
    d = ' class="dis"' if dis else ''
    return (f'<div class="field">Target<div class="btnrow"><button{d}>−</button><span class="inp{" dis" if dis else ""}" style="width:72px;justify-content:center">{t} °C</span>'
            f'<button{d}>+</button></div></div>')


def insp(state):
    head_badge = {'warming': dbadge('Warming up', 'run'), 'cancelled': dbadge('Ready', 'ok')}.get(state, dbadge('Ready', 'ok'))
    if state in ('on', 'sheet', 'disconnect'):
        meter = ring('−10.0 °C', .42, '42 % power', 104)
        ctl = ('<div class="sw on"><span class="tr"></span>Cooler</div>' + target_ctl(-10)
               + ('<div class="btnrow newd"><button>Warm up…</button></div>' if state == 'on' else ''))
        plot = dplot('on')
    elif state == 'warming':
        meter = ring('−1.6 °C', .18, '18 % power', 104, 'var(--accent)')
        ctl = ('<div class="sw on"><span class="tr"></span>Cooler</div>' + target_ctl(-1)
               + '<div class="why">Changing the target ends the warm-up.</div>')
        plot = dplot('warm')
    else:  # cancelled
        meter = ring('−1.1 °C', .19, '19 % power', 104)
        ctl = '<div class="sw on"><span class="tr"></span>Cooler</div>' + target_ctl(-1) + '<div class="btnrow"><button>Warm up…</button></div>'
        plot = dplot('cancelled')
    extra = ''
    if state == 'sheet':
        extra = ('<div class="dsheet newd"><h4>Warm up the camera</h4><p>The target rises 1 °C at a time from −10 °C, the cooler\'s power falls, '
                 'and the cooler is switched off when it has nothing left to do.</p>'
                 '<div class="lb">Over</div><div class="seg"><button>5 min</button><button class="on">10 min</button><button>20 min</button></div>'
                 '<div class="lb">Then</div><div class="seg"><button class="on">Stay connected</button><button>Disconnect the camera</button></div>'
                 '<p>About 10 min. The night cannot start until it is done. You can cancel at any time.</p>'
                 '<div class="btnrow"><button class="pri">Warm up</button><button>Cancel</button></div></div>')
    elif state == 'warming':
        extra = ('<div class="wprog newd"><div class="hd"><b style="color:var(--fg)">About 5 min left</b><span>· then: disconnect the camera</span></div>'
                 '<div class="pb"><i style="width:44%"></i></div><div class="sc"><span>−10 °C at 05:07</span><span>about 9 °C</span></div><div class="why">The target rises 1 °C every 32 s (now −1 °C).</div>'
                 '<div class="why">The cooler is switched off when its power stays at 0 %, then the camera is disconnected.</div>'
                 '<div class="btnrow"><button>Cancel warm-up</button></div></div>')
    elif state == 'cancelled':
        extra = ('<div class="wprog info"><div class="hd">' + dbadge('Cancelled', 'info') + '<span>at 05:12, by you</span></div>'
                 '<div class="why" style="color:var(--fg)">The cooler holds −1 °C. Switch it off, set another target, or warm up again.</div></div>')
    elif state == 'disconnect':
        extra = ('<div class="dconf newd" role="alertdialog"><h4>Disconnect the camera?</h4>'
                 '<p>The cooler is on: the sensor is at <b>−10.0 °C</b>, <b>42 %</b> power. A camera left powered may keep cooling after SkyCtl lets it go, with nothing regulating it.</p>'
                 '<p>QHY cameras do. QHY advises lowering the cooler slowly before cutting its power.</p>'
                 '<div class="btnrow"><button class="pri">Warm up, then disconnect</button><button>Disconnect now</button><button>Keep the camera connected</button></div></div>')
    lower = ''
    if state in ('on', 'cancelled'):
        lower = ('<div class="sep"></div><div style="display:flex;align-items:center;gap:8px"><b style="font-size:13px">Gain 56 · Offset 30 · 16-bit</b>'
                 f'<span style="margin-left:auto">{dbadge("Matches darks", "ok")}</span></div>'
                 '<div class="why">Darks 120 s and 300 s, −10 °C, gain 56, offset 30, made yesterday 17:40.</div>'
                 '<details class="adv"><summary>Advanced<span>gain, offset, USB 60 %, 16-bit</span></summary></details>')
    disc = '' if state in ('disconnect', 'sheet') else '<div class="btnrow" style="margin-top:auto"><button>Disconnect</button></div>'
    plot_html = '' if state in ('disconnect', 'sheet') else plot
    return f"""<section class="card grow" style="overflow:hidden"><header><h3>Camera</h3>{head_badge}<span class="menu">⋯</span></header>
<div class="bd">
<div style="display:flex;align-items:center;gap:8px">{ic('camera')}<div><b>QHY miniCam8M</b><div class="why">USB 3 · 3856 × 2180 · 2.9 µm · 8-slot wheel</div></div></div>
<div class="sep"></div>
<div class="meter-row">{meter}<div style="display:flex;flex-direction:column;gap:8px;flex:1">{ctl}</div></div>
{extra}{plot_html}{lower}{disc}
</div></section>"""


def equipment(state, run, stat):
    d = rig_newton()
    cam_m = {'warming': f'{ic("thermo", "s")}−1.6 °C · 18 % power', 'cancelled': f'{ic("thermo", "s")}−1.1 °C · 19 % power'}.get(state, f'{ic("thermo", "s")}−10.0 °C · 42 % power')
    cam_b = dbadge('Warming', 'run') if state == 'warming' else dbadge('Ready', 'ok')
    items = [
        ('optics', 0, 0, co('Optics', 'optics', dbadge('In use', ''), 'Newton 150/750 + 3× Barlow', '2250 mm · f/15 · 0.27″/px')),
        ('guide', 0, 1, co('Guider', 'guide', dbadge('Off', 'off'), 'None tonight', 'planets: no guiding')),
        ('rotator', 0, 2, co('Rotator', 'rotator', dbadge('Off', 'off'), 'None', dial(0, 20) + 'not connected')),
        ('wheel', 0, 3, co('Filters', 'wheel', dbadge('Ready', 'ok'), 'On the camera · 8 slots', wheelring(['L', 'R', 'G', 'B', 'S', 'Ha', 'O', 'L'], 'L', 20) + 'L now')),
        ('mount', 1, 0, co('Mount', 'mount', dbadge('Parked', 'ok'), 'Mount · USB', 'Parked at 04:52')),
        ('box', 1, 1, co('The box', 'box', dbadge('Ready', 'ok'), 'USB drive', '<span class="space" style="width:56px;flex:none"><i style="width:22%;background:var(--ok)"></i></span>1.4 TB free')),
        ('focuser', 1, 2, co('Focuser', 'focuser', dbadge('Ready', 'ok'), 'Focuser · 18 200', '6.8 °C · autofocus 03:10')),
        ('camera', 1, 3, co('Camera', 'camera', cam_b, 'QHY miniCam8M', cam_m, sel=True)),
    ]
    panel = rig_panel(d, items, 'camera')
    head = ('<header><h3>Newton 150</h3><span class="why">5 devices · drawing: Newtonian</span>'
            '<div class="seg" style="margin-left:8px"><button class="on">Picture</button><button>List</button></div><span class="menu">⋯</span></header>')
    ws = (f'<div class="ws"><div class="col"><section class="card" style="flex:1">{head}{panel}</section></div>'
          f'<div class="col">{insp(state)}</div></div>')
    top = topbar(now='05:12', now_h=5.2, rig='Newton 150', sub='miniCam8M · parked', clock_note='Dark until 06:31 · Moon 97 %')
    return device(top, 'equipment', ws, run, stat, pip=None)


RUN_DONE = runbar('Done', 'ok', 'The night ended at 04:40: 214 frames of 2 targets', 'Parked at 04:52 · the plan ends here',
                  '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')
RUN_DONE_WARM = runbar('Done', 'ok', 'The night ended at 04:40: 214 frames of 2 targets', 'Parked · the camera is warming up',
                       '<button class="pri dis">Start the night</button><button class="stopm">Stop motion</button>')


def dboard(name, cap, state, run=RUN_DONE, stat=None):
    stat = stat or statbar('Ready')
    html = lib.page(name, f'<p class="capds">{cap}</p>' + equipment(state, run, stat))
    with open(os.path.join(HERE, name + '.html'), 'w') as f:
        f.write(html)


dboard('w01-action-desktop',
       'w01 · Deep sky, Equipment › Camera Inspector, cooler on: <b>Warm up…</b> under the target (dashed cyan: new). '
       '<small>The morning after a run. The same route and the same rules as the solar screen (the Inspector is the camera\'s one editor).</small>', 'on')
dboard('w01-sheet-desktop',
       'w01b · Warm up… opens in the Inspector, in place of the graph: over how long, what then, one ember button.', 'sheet')
dboard('w02-progress-desktop',
       'w02 · Warming up, "then: disconnect the camera": the ring is ember while it warms (the temperature and the power fall together), the progress, '
       '<b>Cancel warm-up</b>; the callout says "warming"; the run bar\'s Start the night is greyed. '
       '<small>The run bar says the state of the box; the status bar says the warm-up on every page.</small>', 'warming', RUN_DONE_WARM,
       statbar('Warming the camera up: −1.6 °C, 18 % power, about 5 min left. Then it is disconnected.', 'inf'))
dboard('w03-cancel-desktop',
       'w03 · Cancelled: the cooler holds −1 °C, Warm up… is offered again, nothing was switched off.', 'cancelled', RUN_DONE,
       statbar('Warm-up cancelled: the cooler holds −1 °C. Switch it off or set a target in the Camera Inspector.', 'inf'))
dboard('w04-disconnect-warning-desktop',
       'w04 · Disconnect with the cooler on, in the Inspector: the same three choices as on the phone. The QHY sentence shows for a QHY camera only.', 'disconnect')

print('ok')
