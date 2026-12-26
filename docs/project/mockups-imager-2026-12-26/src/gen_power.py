#!/usr/bin/env python3
"""Writes the Power outputs mockups (SkyCtl's own UI, 2026-12-26). Mockups only, not product code.
Uses mock.css (night tokens copied from web/src/styles.css) plus power.css."""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
MARK = '<img class="mk" src="logo-mark.svg" alt="">'


def page(name, title, cols, extra_style=''):
    body = ''.join(f'<div class="col"><p class="cap">{cap}</p>{dev}</div>' for cap, dev in cols)
    html = (f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><link rel="stylesheet" href="mock.css">'
            f'<link rel="stylesheet" href="power.css"><style>{extra_style}</style></head><body><div class="board">{body}</div></body></html>')
    with open(os.path.join(HERE, name), 'w') as f:
        f.write(html)

# ---------- pieces ----------

def sw(on, grey=False):
    return f'<span class="swt{" on" if on else ""}{" grey" if grey else ""}"><i></i></span>'


def seg(items, on, grey=False):
    return '<div class="seg sm' + (' grey' if grey else '') + '">' + ''.join(f'<span class="{"on" if i == on else ""}">{x}</span>' for i, x in enumerate(items)) + '</div>'


ICONS = {
    'power': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3v6"/><path d="M5.6 6a6 6 0 1 0 8.8 0"/></svg>',
    'plug': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M7 3v4M13 3v4M5 7h10v3a5 5 0 0 1-10 0zM10 15v2.5"/></svg>',
    'box': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="14" height="5" rx="1.5"/><rect x="3" y="11" width="14" height="5" rx="1.5"/></svg>',
    'lock': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="9" width="11" height="8" rx="2"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9"/></svg>',
    'wifi': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 8a10 10 0 0 1 14 0M5.5 11a6.5 6.5 0 0 1 9 0M8 14a3 3 0 0 1 4 0"/></svg>',
    'pin': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M10 17s5.5-4.7 5.5-9A5.5 5.5 0 0 0 4.5 8c0 4.3 5.5 9 5.5 9z"/><circle cx="10" cy="8" r="2"/></svg>',
    'drive': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="8" width="14" height="7" rx="2"/><path d="M3 11.5h14"/></svg>',
    'sliders': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h12M4 10h12M4 14h12"/></svg>',
    'globe': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="10" cy="10" r="7"/><path d="M3 10h14M10 3c2.4 2 2.4 12 0 14M10 3c-2.4 2-2.4 12 0 14"/></svg>',
    'help': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><circle cx="10" cy="10" r="7"/><path d="M8 8a2 2 0 1 1 3 1.7c-.7.4-1 .8-1 1.5M10 14h.01"/></svg>',
}

SECTIONS = [
    ('BOX AND ACCESS', None, None, None),
    ('Box', 'skyctl · Solar', 'box', None),
    ('Security', 'Password set', 'lock', None),
    ('Wi-Fi', 'Hotspot on', 'wifi', None),
    ('Language', 'English', 'globe', None),
    ('PLACE AND COMPUTER', None, None, None),
    ('Site and clock', 'Set · clock from this phone', 'pin', None),
    ('Storage', 'Internal storage · 198 GB free', 'drive', None),
    ('Power outputs', '4 ports · port 1 on at power-on', 'plug', 'sel'),
    ('Power and computer', '12.3 V in · 47 °C', 'power', None),
    ('Advanced', 'RAM buffer 1024 MB', 'sliders', None),
    ('HELP AND RECORDS', None, None, None),
    ('Help and records', 'Guides, logs, about', 'help', None),
]


def settings_list(new_mark=True, lock=False):
    out = []
    for t, s, icon, sel in SECTIONS:
        if s is None:
            out.append(f'<div class="sgrp">{t}</div>')
            continue
        cls = 'srow' + (' on' if sel else '') + (' new' if sel and new_mark else '')
        lk = '<span class="slock">' + ICONS['lock'] + '</span>' if (lock and t in ('Wi-Fi', 'Storage')) else ''
        out.append(f'<div class="{cls}"><span class="sico">{ICONS[icon]}</span><span class="smain"><b>{t}</b><small>{s}</small></span>{lk}<span class="chev">›</span></div>')
    return ''.join(out)

PORTS = [
    # name, use, boot_on, now, duty
    ('Mount', 'Mount', True, 'On', None),
    ('Camera', 'Camera', False, 'On', None),
    ('Dew heater, main', 'Dew heater', False, '40 %', 40),
    ('Port 4', 'Not used', False, 'Off', None),
]


def port_rows(sel):
    out = ['<div class="prows">']
    for i, (n, use, boot, now, duty) in enumerate(PORTS, 1):
        nowb = '<span class="badge ok">ON</span>' if now == 'On' else ('<span class="badge ok">40 %</span>' if duty else '<span class="badge">OFF</span>')
        out.append(f'<div class="prow{" on" if i == sel else ""}"><span class="pn">{i}</span><span class="pm"><b>{n}</b><small>{use} · at power-on: {"On" if boot else "Off"}</small></span>{nowb}</div>')
    out.append('</div>')
    return ''.join(out)


def editor(i, phone=False):
    n, use, boot, now, duty = PORTS[i - 1]
    uses = ['Mount', 'Camera', 'Dew heater', 'Other', 'Not used']
    heat = ''
    if use == 'Dew heater':
        heat = ('<span class="lbl">Heater power at power-on</span>'
                '<div class="rng grey"><span class="trk"><i style="width:40%"></i><b style="left:40%"></b></span><span class="rv">40 %</span></div>'
                '<p class="why">Used only when At power-on is On.</p>')
    rule = {
        'Mount': 'A mount port cannot be switched off during a recording, a slew, a flip or guiding; at other times switching it off asks first.',
        'Camera': 'A camera port cannot be switched off during a recording or while the camera is cooling.',
        'Dew heater': 'A dew heater can always be changed, also during a recording.',
        'Not used': 'Not shown on the Power card.',
    }[use]
    return (f'<div class="ped"><div class="pedh">Port {i}</div>'
            f'<span class="lbl">Name</span><div class="in">{n}</div>'
            f'<span class="lbl">Used for</span>{seg(uses if not phone else ["Mount", "Camera", "Dew heater", "Other", "None"], uses.index(use))}'
            f'<p class="why">{rule}</p>'
            f'<span class="lbl">At power-on</span>{seg(["Off", "On"], 1 if boot else 0)}'
            f'<p class="why">What the port does when the box gets 12 V, before SkyCtl has started.</p>{heat}</div>')


def settings_page(sel, phone=False):
    return ((f'<p class="hint" style="margin-top:0">The box\'s four 12 V ports. During a session you switch them from <b>Power</b> on the picture\'s rail.</p>') if phone else '') + (
            f'<div class="plan"><b>Every port is off at power-on</b> unless you set it On here.<div class="hint">The box applies this by itself when it gets power. If SkyCtl restarts, the ports keep their state.</div></div>'
            + (f'{port_rows(sel)}{editor(sel, phone)}' if phone else f'<div class="pcols"><div>{port_rows(sel)}</div>{editor(sel, True)}</div>'))


def app_behind_desktop():
    return ('<div class="hdr">' + MARK + '<span class="wm">Sky<i>Ctl</i></span><span class="on">Online</span><div class="r"><span>?</span><span>Files</span><span>◐</span><span>⚙</span><span>Hide controls</span></div></div>'
            '<div class="body" style="background:#0b0908"></div><div class="sbar"><span class="m">Ready to record</span><span class="v">v1.0.0</span></div>')


def desktop_settings(sel):
    dlg = (f'<div class="sdlg"><div class="sdh"><b>Settings</b><span class="x">✕</span></div><div class="sdb">'
           f'<div class="slist">{settings_list()}</div><div class="spage"><h2>Power outputs</h2>{settings_page(sel)}</div></div></div>')
    return f'<div class="dev desk">{app_behind_desktop()}<div class="scrim"></div>{dlg}</div>'


def phone_settings_list():
    return (f'<div class="dev phone"><div class="psh"><b>Settings</b><span class="x">✕</span></div><div class="pss">{settings_list()}</div></div>')


def phone_settings_page(sel):
    return (f'<div class="dev phone"><div class="psh"><span class="x">‹</span><b>Power outputs</b><span class="x">✕</span></div>'
            f'<div class="pss" style="padding:10px 14px">{settings_page(sel, phone=True)}</div></div>')

# ---------- live control ----------

def card_rows(state):
    """state: idle | confirm | rec"""
    rec = state == 'rec'
    rows = []
    # port 1 mount
    if state == 'confirm':
        rows.append('<div class="lrow"><span class="pn">1</span><span class="lt"><b>Mount</b></span>' + sw(True) + '</div>'
                    '<div class="cfm" role="alertdialog"><p>Switch off the mount\'s port?</p><div class="hint" style="margin:0 0 8px">The mount loses power at once. Tracking stops, and it may lose where it points. Nothing else is moving now.</div>'
                    '<div class="br"><span class="btn grow">Cancel</span><span class="btn danger grow">Switch off</span></div></div>')
    else:
        rows.append('<div class="lrow' + (' grey' if rec else '') + '"><span class="pn">1</span><span class="lt"><b>Mount</b></span>' + sw(True, rec) + '</div>'
                    + ('<p class="why">Stays on while recording: the mount would stop. Stop the recording first.</p>' if rec else ''))
    rows.append('<div class="lrow' + (' grey' if rec else '') + '"><span class="pn">2</span><span class="lt"><b>Camera</b></span>' + sw(True, rec) + '</div>'
                + ('<p class="why">Stays on while recording: the camera would drop out.</p>' if rec else ''))
    rows.append('<div class="lrow"><span class="pn">3</span><span class="lt"><b>Dew heater, main</b></span>' + sw(True) + '</div>'
                '<div class="rng"><span class="b">−</span><span class="trk"><i style="width:40%"></i><b style="left:40%"></b></span><span class="b">+</span><span class="rv">40 %</span></div>')
    rows.append('<div class="lrow"><span class="pn">4</span><span class="lt"><b>Dew heater, guide</b></span>' + sw(False) + '</div>')
    return ''.join(rows)


def power_card(state, style, w=300):
    return (f'<div class="card pcard" style="{style}"><div class="hdl"><span>✕</span><span class="vt">Power</span></div><div class="bd" style="width:{w}px">'
            f'<div class="pch"><b>12 V outputs</b><span class="faint" style="font-size:13px">12.3 V in</span></div>{card_rows(state)}'
            f'<p class="file" style="margin-top:10px">Names and power-on state: <u style="color:#9fd0ff">Settings › Power outputs</u></p></div></div>')


RAIL_D = ('<div class="rail"><span><b style="font-size:18px">✥</b>Slew</span><span><b style="font-size:18px">⌖</b>Go to</span><span class="dash"><b style="font-size:18px">⊡</b>Focus</span>'
          '<span><b style="font-size:18px">⊕</b>Zoom +</span><span><b style="font-size:18px">∫</b>Stretch</span><span><b style="font-size:18px">◉</b>Overlays</span>'
          '<span class="on new"><b style="font-size:18px">⏻</b>Power</span><span><b style="font-size:18px">⚙</b>Display</span></div>')
RAIL_P = ('<div class="rail"><span><b style="font-size:18px">✥</b></span><span><b style="font-size:18px">⌖</b></span><span class="dash"><b style="font-size:18px">⊡</b></span>'
          '<span><b style="font-size:18px">⊕</b></span><span><b style="font-size:18px">⊖</b></span><span class="on"><b style="font-size:18px">⋯</b></span></div>')


def desktop_live(state):
    rec = state == 'rec'
    strip = ('<div class="strip"><div class="recbar"><span class="stop"></span><div class="tx"><b><span class="recdot"></span>Recording 03:41 &nbsp;·&nbsp; 26,520 frames</b><div>55.1 GB · 57 min of space left · until you press Stop</div></div><span class="btn">Pause</span><span class="bar inf"></span></div></div>'
             if rec else '<div class="strip"><div class="seg2"><span class="on">Video</span><span>Still</span></div><span class="btn pri grow">● Start</span><span class="btn">Snap</span></div>')
    return (f'<div class="dev desk"><div class="hdr">{MARK}<span class="wm">Sky<i>Ctl</i></span><span class="on">Online</span><span class="muted" style="font-size:14px">Camera · 1920×1080 · 8-bit</span>'
            '<div class="r"><span>?</span><span>Files</span><span>◐</span><span>⚙</span><span>Hide controls</span></div></div>'
            '<div class="body"><div class="left"><div class="stagewrap">' + RAIL_D +
            '<div class="pic"><div class="img"><div class="sun" style="width:520px;height:520px;left:240px;top:50px"></div><div class="xh" style="left:0;right:0;top:310px;height:1px"></div><div class="xh" style="top:0;bottom:0;left:500px;width:1px"></div></div>'
            '<div class="vitals"><div class="ok">Guide <b>0.6″</b></div><div class="ok">Buffer <b>1 %</b></div><div class="ok">Drops <b>0</b></div><div class="ok">Free <b>198 GB</b></div><div class="off">Flip <b>–</b></div></div></div>'
            f'{power_card(state, "left:84px;top:66px")}</div>{strip}</div>'
            '<div class="side"><div class="tabs"><div><i></i>Camera</div><div><i></i>Focus</div><div><i></i>Aim</div><div><i></i>Track</div><div class="on"><i></i>Record</div><div><i></i>More</div></div>'
            '<div class="panel"><h2>' + ('This recording' if rec else 'Record') + '</h2><p class="hint">(tab content unchanged)</p></div></div></div>'
            f'<div class="sbar"><span class="m">{"Recording" if rec else "Ready to record"}</span><span class="v">v1.0.0</span></div></div>')


def phone_live(state):
    rec = state == 'rec'
    strip = ('<div class="strip"><div class="recbar"><span class="stop"></span><div class="tx"><b><span class="recdot"></span>Recording 03:41</b><div>26,520 frames · 55.1 GB</div></div><span class="btn">Pause</span><span class="bar inf"></span></div></div>'
             if rec else '<div class="strip"><div class="seg2"><span class="on">Video</span><span>Still</span></div><span class="btn pri grow">● Start</span><span class="btn">Snap</span></div>')
    return (f'<div class="dev phone"><div class="hdr">{MARK}<span class="wm">Sky<i>Ctl</i></span><div class="r"><span>?</span><span>▤</span><span>◐</span><span>⚙</span><span>⇔</span></div></div>'
            '<div class="body"><div class="stagewrap">' + RAIL_P +
            '<div class="pic"><div class="img"><div class="sun" style="width:200px;height:200px;left:70px;top:25px"></div></div>'
            '<div class="vitals"><div class="ok">Guide <b>0.6″</b></div><div class="ok">Buffer <b>1 %</b></div><div class="ok">Drops <b>0</b></div><div class="ok">Free <b>198 GB</b></div><div class="off">Flip <b>–</b></div></div></div></div>'
            f'{strip}<div class="panel"><ul class="rows"><li class="row"><div class="t"><div class="k">What to record</div><div class="v">Video · Sun</div></div><span class="ch">›</span></li><li class="row"><div class="t"><div class="k">How much and how often</div><div class="v">1000 frames · once</div></div><span class="ch">›</span></li><li class="row"><div class="t"><div class="k">Saving to</div><div class="v">Internal storage · 198 GB free</div></div><span class="ch">›</span></li></ul></div>'
            '<div class="tabs"><div><i></i>Camera</div><div><i></i>Focus</div><div><i></i>Aim</div><div><i></i>Track</div><div class="on"><i></i>Record</div><div><i></i>More</div></div>'
            f'<div class="sbar"><span class="m">{"Recording" if rec else "Ready to record"}</span><span class="v">v1.0.0</span></div></div>'
            f'{power_card(state, "left:6px;top:62px;max-height:640px", 300)}</div>')


# ---------- pages ----------
page('p01-settings-power-desktop.html', 'p01 settings power desktop', [
    ("p01 · Settings › Power outputs, desktop (a registered section in the group Place and computer, beside Storage and Power and computer). "
     "Rows select, one editor beside them for the selected port (below them on a phone). The default at power-on is Off for every port (proposed); here the person set the mount's port On.",
     desktop_settings(1)),
    ("p01b · The same page with a dew heater selected: its power at power-on is greyed, with the reason, until At power-on is On.",
     desktop_settings(3)),
])

page('p02-settings-power-phone.html', 'p02 settings power phone', [
    ("p02a · Phone, Settings list (level 1). The new row says the ports and what starts on.", phone_settings_list()),
    ("p02b · Phone, Power outputs (level 2), Port 1 selected. The page scrolls inside the sheet.", phone_settings_page(1)),
    ("p02c · Phone, Port 3 (dew heater) selected.", phone_settings_page(3)),
])

page('p03-live-desktop.html', 'p03 live desktop', [
    ("p03a · Live control on the solar screen, desktop, while recording and guiding: Power on the rail opens a floating card (left handle, ADR 0046). "
     "Mount and Camera are greyed (dashed) with the reason under each; the dew heaters still change. The rail item is absent on a computer without a box file, like the rotator's.",
     desktop_live('rec')),
    ("p03b · Idle: every switch works; the heater has − and + as well as the slider.", desktop_live('idle')),
])

page('p04-live-phone.html', 'p04 live phone', [
    ("p04a · Phone, idle: Power sits under Tools (a rare item) and opens the same card.", phone_live('idle')),
    ("p04b · Switching off the mount's port asks first, in place (the inline confirmation used for Send home).", phone_live('confirm')),
    ("p04c · Phone, recording: the interlocks with their reasons; the heaters stay live.", phone_live('rec')),
])
print('ok')
