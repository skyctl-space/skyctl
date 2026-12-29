#!/usr/bin/env python3
"""Writes the mockups of Settings > Power and Settings > Computer on a ZWO ASIAIR Plus (CM4, SkyCtl OS on Nightbase) and on a
Raspberry Pi 5, 2026-12-29. Mockups only, not product code. Uses mock.css and power.css (copied from mockups-imager-2026-12-26) and settings.css.
Every number here is made up for the picture; nothing is read from a real unit."""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
MARK = '<img class="mk" src="logo-mark.svg" alt="">'


def page(name, title, cols, legend=''):
    body = ''.join(f'<div class="col"><p class="cap">{cap}</p>{dev}</div>' for cap, dev in cols)
    leg = f'<p class="legend">{legend}</p>' if legend else ''
    html = (f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><link rel="stylesheet" href="mock.css">'
            f'<link rel="stylesheet" href="power.css"><link rel="stylesheet" href="settings.css"></head><body>{leg}<div class="board">{body}</div></body></html>')
    with open(os.path.join(HERE, name), 'w') as f:
        f.write(html)


# ---------- pieces ----------
def svg(d, extra=''):
    return (f'<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" '
            f'stroke-linejoin="round"{extra}>{d}</svg>')


ICONS = {
    'power': svg('<path d="M10 3v6"/><path d="M5.6 6a6 6 0 1 0 8.8 0"/>'),
    'chip': svg('<rect x="5" y="5" width="10" height="10" rx="1.5"/><path d="M8 2.5v2.5M12 2.5v2.5M8 15v2.5M12 15v2.5M2.5 8h2.5M2.5 12h2.5M15 8h2.5M15 12h2.5"/>'),
    'box': svg('<rect x="3" y="4" width="14" height="5" rx="1.5"/><rect x="3" y="11" width="14" height="5" rx="1.5"/>'),
    'lock': svg('<rect x="4.5" y="9" width="11" height="8" rx="2"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9"/>'),
    'wifi': svg('<path d="M3 8a10 10 0 0 1 14 0M5.5 11a6.5 6.5 0 0 1 9 0M8 14a3 3 0 0 1 4 0"/>'),
    'pin': svg('<path d="M10 17s5.5-4.7 5.5-9A5.5 5.5 0 0 0 4.5 8c0 4.3 5.5 9 5.5 9z"/><circle cx="10" cy="8" r="2"/>'),
    'sky': svg('<path d="M10 3l1.8 4.2L16 8l-3.2 2.9.9 4.6L10 13.3 6.3 15.5l.9-4.6L4 8l4.2-.8z"/>'),
    'drive': svg('<rect x="3" y="8" width="14" height="7" rx="2"/><path d="M3 11.5h14"/>'),
    'sliders': svg('<path d="M4 6h12M4 10h12M4 14h12"/>'),
    'globe': svg('<circle cx="10" cy="10" r="7"/><path d="M3 10h14M10 3c2.4 2 2.4 12 0 14M10 3c-2.4 2-2.4 12 0 14"/>'),
    'help': svg('<circle cx="10" cy="10" r="7"/><path d="M8 8a2 2 0 1 1 3 1.7c-.7.4-1 .8-1 1.5M10 14h.01"/>'),
    'bell': svg('<path d="M5 14V9a5 5 0 0 1 10 0v5l1.5 1.5h-13zM8.5 17h3"/>'),
}

TONE = {
    'ok': '<svg class="tone" viewBox="0 0 14 14"><circle cx="7" cy="7" r="6.2" fill="none" stroke="#62e38f" stroke-width="1.6"/><path d="M4.2 7.2l1.9 1.9 3.8-4" fill="none" stroke="#62e38f" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    'warn': '<svg class="tone" viewBox="0 0 14 14"><path d="M7 1.3l6 11H1z" fill="none" stroke="#ffd04d" stroke-width="1.6" stroke-linejoin="round"/><path d="M7 5.3v3.2M7 10.3v.1" stroke="#ffd04d" stroke-width="1.7" stroke-linecap="round"/></svg>',
    'bad': '<svg class="tone" viewBox="0 0 14 14"><path d="M7 1l6 6-6 6-6-6z" fill="none" stroke="#ff7466" stroke-width="1.6" stroke-linejoin="round"/><path d="M7 4.4v3.3M7 9.6v.1" stroke="#ff7466" stroke-width="1.7" stroke-linecap="round"/></svg>',
    'info': '<svg class="tone" viewBox="0 0 14 14"><circle cx="7" cy="7" r="6.2" fill="none" stroke="#5fd8ee" stroke-width="1.6"/><path d="M7 6.3v3.6M7 4.2v.1" stroke="#5fd8ee" stroke-width="1.7" stroke-linecap="round"/></svg>',
}

BOX_ART = ('<svg viewBox="0 0 64 46" width="56" height="40" fill="none" stroke="#cdc5c0" stroke-width="1.6"><rect x="6" y="8" width="52" height="30" rx="4"/>'
           '<circle cx="15" cy="30" r="2.6"/><circle cx="24" cy="30" r="2.6"/><circle cx="33" cy="30" r="2.6"/><circle cx="42" cy="30" r="2.6"/>'
           '<path d="M50 8V2" stroke-linecap="round"/><rect x="12" y="14" width="10" height="5" rx="1"/></svg>')
PI_ART = ('<svg viewBox="0 0 64 46" width="56" height="40" fill="none" stroke="#cdc5c0" stroke-width="1.6"><rect x="6" y="6" width="52" height="34" rx="3"/>'
          '<rect x="12" y="10" width="30" height="4" rx="1"/><rect x="24" y="20" width="12" height="12" rx="1.5"/><rect x="46" y="18" width="12" height="8"/>'
          '<rect x="46" y="29" width="12" height="8"/></svg>')


def seg(items, on, grey=False, sm=True):
    return ('<div class="seg' + (' sm' if sm else '') + (' grey' if grey else '') + '">'
            + ''.join(f'<span class="{"on" if i == on else ""}">{x}</span>' for i, x in enumerate(items)) + '</div>')


def kr(k, v, end='', link=False, cls=''):
    return f'<div class="kr{" link" if link else ""}{(" " + cls) if cls else ""}"><span class="k">{k}</span><span class="v">{v}</span><span class="end">{end}</span></div>'


def badge(word, tone=''):
    return f'<span class="badge {tone}">{word}</span>'


# ---------- the Settings list ----------
def sections(box, state='idle'):
    """box: asiair | pi; state: idle | rec | problem"""
    if box == 'asiair':
        power = ('Power', '2 of 4 ports on · supply fine', 'power')
        comp = ('Computer', 'USB 3 not working' if state == 'problem' else 'ASIAIR Plus · 52 °C', 'chip')
        store = ('Storage', 'Internal disk · 21.4 GB free', 'drive')
    else:
        power = ('Power', 'Supply 5.12 V', 'power')
        comp = ('Computer', 'Raspberry Pi 5 · 48 °C', 'chip')
        store = ('Storage', 'USB drive · 812 GB free', 'drive')
    return [
        ('BOX AND ACCESS', None, None),
        ('Box', 'skyctl · Deep sky' if box == 'asiair' else 'skyctl · Solar', 'box'),
        ('Security', 'Password set', 'lock'),
        ('Wi-Fi', 'Hotspot on', 'wifi'),
        ('Alerts', 'Off', 'bell'),
        ('Language', 'English', 'globe'),
        ('PLACE AND COMPUTER', None, None),
        ('Site and clock', 'Set · clock from this phone', 'pin'),
        ('Sky', 'Stars and maps', 'sky'),
        store,
        power,
        comp,
        ('Advanced', 'RAM buffer automatic', 'sliders'),
        ('HELP AND RECORDS', None, None),
        ('Help and records', 'Guides, logs, about', 'help'),
    ]


def settings_list(box, sel, state='idle', mark_new=True):
    out = []
    for t, s, icon in sections(box, state):
        if s is None:
            out.append(f'<div class="sgrp">{t}</div>')
            continue
        new = mark_new and t in ('Power', 'Computer')
        cls = 'srow' + (' on' if t == sel else '') + (' na' if new else '')
        warn = state == 'problem' and t == 'Computer'
        small = f'<small style="color:var(--warn)">{TONE["warn"]}{s}</small>' if warn else f'<small>{s}</small>'
        lk = '<span class="slock">' + ICONS['lock'] + '</span>' if (state == 'rec' and t in ('Computer', 'Wi-Fi', 'Storage', 'Box')) else ''
        out.append(f'<div class="{cls}"><span class="sico">{ICONS[icon]}</span><span class="smain"><b>{t}</b>{small}</span>{lk}<span class="chev">›</span></div>')
    return ''.join(out)


# ---------- Power ----------
PORTS = [
    ('Mount', 'Mount', True, 'on'),
    ('Dew heater, main', 'Dew heater', False, '40'),
    ('Camera', 'Camera', False, 'on'),
    ('Port 4', 'Not used', False, 'off'),
]


def port_rows(sel):
    out = ['<div class="prows">']
    for i, (n, use, boot, now) in enumerate(PORTS, 1):
        nb = badge('ON', 'ok') if now == 'on' else badge('40 %', 'ok') if now == '40' else badge('OFF')
        out.append(f'<div class="prow{" on" if i == sel else ""}"><span class="pn">{i}</span><span class="pm"><b>{n}</b>'
                   f'<small>{use} · at power-on: {"On" if boot else "Off"}</small></span>{nb}</div>')
    out.append('</div>')
    return ''.join(out)


def port_editor(phone=False):
    uses = ['Mount', 'Camera', 'Dew heater', 'Other', 'None']
    return ('<div class="ped"><div class="pedh">Port 1</div>'
            '<span class="lbl">Name</span><div class="in">Mount</div>'
            f'<span class="lbl">Used for</span>{seg(uses, 0)}'
            '<p class="why">A mount port cannot be switched off during a recording, a slew, a flip or guiding; at other times switching it off asks first.</p>'
            f'<span class="lbl">At power-on</span>{seg(["Off", "On"], 1)}'
            '<p class="why">What the port does when the box gets 12 V, before SkyCtl has started.</p></div>')


def supply_asiair(phone=False):
    return (f'<div class="sg">Supply</div><div class="kv{"" if phone else " kv2"}">'
            + kr('12 V input', 'Not measured<small>This box has no sensor for it: watch your battery\'s own meter.</small>')
            + kr('Computer\'s 5 V', f'{TONE["ok"]}Fine now<small>Made from the 12 V input · no under-voltage since the box started.</small>')
            + '</div>'
            '<span class="lbl">If the supply stays too weak during a recording</span>'
            + seg(['Only warn', 'Stop after 10 s', 'Stop after 60 s'], 0)
            + '<p class="why">Stopping saves what was recorded, but does not make a weak supply safer, so the default is to warn.</p>')


def outputs_asiair(phone=False):
    head = ('<div class="sg">12 V outputs <small>· switch them during a session from Power on the rail</small></div>' if not phone
            else '<div class="sg">12 V outputs</div><p class="hint" style="margin-top:0">During a session you switch them from <b>Power</b> on the rail.</p>')
    intro = ('<div class="plan"><b>Every port is off at power-on</b> unless you set it On here.'
             '<div class="hint">Nothing switches a port by itself: not SkyCtl starting or stopping, not an update, not a restart.</div>'
             f'<div class="hint na" style="padding:2px 4px;margin-top:6px">{TONE["info"]}Which socket on the case is Port 1 to 4 is not known for this box yet: check each with a meter or a dew strap before you plug in the mount.</div></div>')
    socket = ''
    if phone:
        return head + intro + socket + port_rows(1) + port_editor(True)
    return head + intro + socket + f'<div class="pcols"><div>{port_rows(1)}</div>{port_editor()}</div>'


def supply_pi():
    return (f'<div class="sg">Supply</div><div class="kv">'
            + kr('Input', f'{TONE["ok"]}<b>5.12 V</b> · fine now<small>Lowest seen 5.05 V. No under-voltage since SkyCtl started.</small>')
            + kr('USB current limit', 'Default<small>A Raspberry Pi 5 keeps the USB ports to 600 mA in total unless it knows the supply can deliver 5 A.</small>')
            + '</div>'
            '<span class="lbl">If the supply stays too weak during a recording</span>'
            + seg(['Only warn', 'Stop after 10 s', 'Stop after 60 s'], 0)
            + '<p class="why">Stopping saves what was recorded, but does not make a weak supply safer, so the default is to warn.</p>')


def power_page(box, phone=False):
    if box == 'asiair':
        return '<h2>Power</h2>' + supply_asiair(phone) + outputs_asiair(phone)
    return ('<h2>Power</h2>' + supply_pi()
            + '<p class="why na" style="margin-top:14px;padding:3px 4px">No 12 V outputs group: this computer declares none, so it is absent (ADR 0095), as the Power outputs section is today.</p>')


# ---------- Computer ----------
def identity(box):
    if box == 'asiair':
        return (f'<div class="idc"><span class="pic">{BOX_ART}</span><span class="t"><b>ZWO ASIAIR Plus</b>'
                '<small>Raspberry Pi Compute Module 4 · 4 GB memory · 32 GB built-in storage</small></span></div>'
                f'<p class="why">{TONE["info"]}This box is described by Nightbase from other people\'s notes; the description has not been checked on a real unit yet.</p>')
    return (f'<div class="idc"><span class="pic">{PI_ART}</span><span class="t"><b>Raspberry Pi 5</b>'
            '<small>8 GB memory · system on a 64 GB SD card</small></span></div>')


def system_rows(box):
    if box == 'asiair':
        return ('<div class="sg">System</div><div class="kv">'
                + kr('SkyCtl', '0.31.0')
                + kr('System', 'SkyCtl OS 2027.01.0<small>On Nightbase 2027.01.0 · Debian 13 · kernel 6.12 · up 3 h 12 min</small>')
                + '</div>')
    return ('<div class="sg">System</div><div class="kv">'
            + kr('SkyCtl', '0.31.0')
            + kr('System', 'Raspberry Pi OS<small>Debian 12 · kernel 6.6 · up 1 day 4 h</small>')
            + '</div>')


def health(box, hot=False):
    t = '52 °C' if box == 'asiair' else '48 °C'
    if hot:
        v = f'{TONE["warn"]}<span class="warnt">82 °C, slowed down to cool</span><small>The processor runs slower until it cools. Give the box shade or air.</small>'
    else:
        v = f'{TONE["ok"]}{t} · running at full speed'
    if not hot:
        v += '<small>' + ('No fan in this box.' if box == 'asiair' else 'Active cooler running.') + '</small>'
    return '<div class="sg">Temperature</div><div class="kv">' + kr('Processor', v) + '</div>'


def hardware_asiair(state='idle', antenna_pending=False, rec=False):
    if state == 'problem':
        usb = kr('USB 3 ports', f'{TONE["bad"]}<b>Not working</b><small>The USB 3 controller needs a firmware file that is missing, so nothing on the USB 3 ports shows up: cameras, mounts, drives. It comes from your own backup of the box.</small>',
                 badge('NOT WORKING', 'bad'))
        wifi = kr('Wi-Fi radio', f'{TONE["bad"]}<b>No firmware</b><small>The box cannot see networks or make its hotspot. Its firmware also comes from your backup.</small>',
                  badge('NOT WORKING', 'bad'))
    else:
        usb = kr('USB 3 ports', 'Working<small>Renesas controller, firmware loaded from your backup.</small>', badge('OK', 'ok'))
        wifi = kr('Wi-Fi radio', 'Working<small>Hotspot on · see Wi-Fi for networks.</small>', badge('OK', 'ok'), link=True)
    bt = kr('Bluetooth', 'On<small>For a ZWO mount or a phone near the box.</small>')
    ant_on = 0 if antenna_pending else 1
    ant = ('<span class="lbl">Wi-Fi antenna</span>' + seg(['Inside the case', 'External socket'], ant_on)
           + '<p class="why">ZWO\'s own system uses the external socket. With nothing screwed on it, choose Inside the case. Takes effect after a restart.</p>')
    if antenna_pending:
        btn = '<span class="btn sm grey">Restart now</span>' if rec else '<span class="btn sm">Restart now</span>'
        ant += (f'<div class="pend">{TONE["warn"]}<span class="t"><b>Inside the case</b> is chosen; the box uses the external socket until it restarts.</span>{btn}</div>')
        if rec:
            ant += '<p class="why">Restart now is greyed: a restart ends the recording. The choice is kept for the next start.</p>'
    prob = ''
    if state == 'problem':
        prob = ('<div class="prob"><b>Two firmware files are missing</b>The box needs files from your own backup of its original system '
                'for USB 3 and Wi-Fi. SkyCtl Imager puts them on the box when you install; without them it works over Ethernet only.'
                '<div class="hint"><span class="lnk">How to add them</span> (Guides › ASIAIR Plus) · the box looks for them again at every start.</div></div>')
    return prob + '<div class="sg">Connections</div><div class="kv">' + usb + wifi + bt + '</div>' + ant


def hardware_pi():
    return ('<div class="sg">Connections</div><div class="kv">'
            + kr('USB 3 ports', 'Working<small>Built into the Raspberry Pi: nothing to load.</small>', badge('OK', 'ok'))
            + kr('Wi-Fi radio', 'Working<small>Connected to a network · see Wi-Fi.</small>', badge('OK', 'ok'), link=True)
            + kr('Bluetooth', 'On')
            + '</div>'
            '<span class="lbl">Wi-Fi antenna</span>' + seg(['Inside the case', 'External socket'], 0, grey=True)
            + '<p class="why">A Raspberry Pi 5 has only its built-in antenna.</p>')


def storage_row(box):
    if box == 'asiair':
        v = 'Internal disk <span class="faint">/srv/data</span><small>The box\'s data partition on its built-in eMMC · 21.4 GB free of 24.1 GB</small>'
    else:
        v = 'USB drive<small>exFAT · 812 GB free of 931 GB</small>'
    return '<div class="sg">Recordings</div><div class="kv">' + kr('Saved on', v, '', link=True) + '</div>'


def restart_block(box, rec=False):
    grey = ' grey' if rec else ''
    if box == 'asiair':
        hint = ('The 12 V ports go off while the box restarts or shuts down, and come back only as set in '
                '<b>Power › At power-on</b> (now: Port 1, Mount).')
    else:
        hint = 'SkyCtl and the Raspberry Pi start again; this page reconnects by itself.'
    why = '<p class="why">Greyed while recording: either one ends the recording. Stop it first.</p>' if rec else ''
    return (f'<div class="sg">Restart and shut down</div><div class="br"><span class="btn sm{grey}">Restart</span><span class="btn sm{grey}">Shut down</span></div>'
            f'{why}<p class="why">{hint}</p>')


def computer_page(box, state='idle', antenna_pending=False, rec=False, hot=False, desk=False):
    left = hardware_asiair(state, antenna_pending, rec) if box == 'asiair' else hardware_pi()
    right = health(box, hot) + storage_row(box) + system_rows(box) + restart_block(box, rec)
    if desk:
        return '<h2>Computer</h2>' + identity(box) + f'<div class="c2"><div>{left}</div><div>{right}</div></div>'
    return '<h2>Computer</h2>' + identity(box) + left + right


# ---------- frames ----------
def app_behind(rec=False):
    sbar = ('<span class="m"><span class="recdot"></span>Recording · M31 · frame 41 of 120</span>' if rec else '<span class="m">Ready</span>')
    return ('<div class="hdr">' + MARK + '<span class="wm">Sky<i>Ctl</i></span><span class="on">Online</span><div class="r"><span>?</span><span>Files</span><span>◐</span><span>⚙</span><span>Hide controls</span></div></div>'
            f'<div class="body" style="background:#0b0908"></div><div class="sbar">{sbar}<span class="v">v0.31.0</span></div>')


def rec_bar():
    return '<div class="srec"><span class="recdot"></span><span class="tx"><b>Recording</b> · M31 · frame 41 of 120</span><span class="stp">Stop</span></div>'


def desktop(box, sel, content, rec=False, state='idle', overlay=''):
    dlg = (f'<div class="sdlg"><div class="sdh"><b>Settings</b><span class="x">✕</span></div>{rec_bar() if rec else ""}<div class="sdb">'
           f'<div class="slist">{settings_list(box, sel, "rec" if rec else state)}</div><div class="spage">{content}</div></div></div>')
    return f'<div class="dev desk wide">{app_behind(rec)}<div class="scrim"></div>{dlg}{overlay}</div>'


def phone_list(box, state='idle'):
    return f'<div class="dev phone"><div class="psh"><b>Settings</b><span class="x">✕</span></div><div class="pss">{settings_list(box, None, state)}</div></div>'


def phone_page(title, content, rec=False, overlay='', tall=True):
    content = content.replace(f'<h2>{title}</h2>', '', 1)
    return (f'<div class="dev phone{" tall" if tall else ""}"><div class="psh"><span class="x">‹</span><b>{title}</b><span class="x">✕</span></div>'
            f'{rec_bar() if rec else ""}<div class="pss" style="padding:10px 14px 16px">{content}</div>{overlay}</div>')


# ---------- confirmations ----------
RESTART_DLG = ('<div class="scrim2"></div><div class="cdlg" role="alertdialog"><h3>Restart the box?</h3>'
               '<p>SkyCtl and the box start again. This page reconnects by itself, in about a minute.</p>'
               '<ul><li><b style="color:var(--fg)">The 12 V ports go off</b> while it restarts. When it is back, only Port 1 (Mount) comes on, as set in Power › At power-on. '
               'The camera and the dew heater stay off until you switch them on.</li>'
               '<li>The Wi-Fi antenna changes to <b style="color:var(--fg)">Inside the case</b>. If the box does not come back on this Wi-Fi, reach it over Ethernet or its hotspot.</li></ul>'
               '<div class="br"><span class="btn sm">Cancel</span><span class="btn sm pri">Restart</span></div></div>')

SHUTDOWN_SHEET = ('<div class="scrim2"></div><div class="sheet2" role="alertdialog"><h3>Shut the box down?</h3>'
                  '<p>SkyCtl stops and the box turns itself off. To start it again, unplug its 12 V supply and plug it back in.</p>'
                  '<div class="swrow"><span class="t"><b>Switch the 12 V ports off first</b><small>Mount, Camera and Dew heater are on now. Whether a port stays on after the box stops is not known on this box yet.</small></span>'
                  '<span class="swt on"><i></i></span></div>'
                  '<p class="why" style="margin-bottom:10px">Unplug the supply once the box has stopped, about 20 seconds after you press Shut down.</p>'
                  '<div class="br"><span class="btn grow">Cancel</span><span class="btn grow pri">Shut down</span></div></div>')

LEGEND = '<i></i>dashed cyan outline = new or changed by this proposal. Everything else is built today. Numbers are made up; nothing is from a real unit.'


def main():
    # desktop: Power, ASIAIR vs Pi
    page('d1-power-desktop.html', 'Power, desktop', [
        ('d1a · ASIAIR Plus: Settings › Power (proposed: the supply and the 12 V outputs in one section). The 12 V input has no sensor on this box: said in words, '
         'not greyed. The outputs block is today\'s Power outputs page, unchanged, plus one line about the unknown sockets.',
         desktop('asiair', 'Power', power_page('asiair'))),
        ('d1b · Raspberry Pi 5: the same section. The Pi\'s supply reading and USB current limit as today; no 12 V outputs group (absent, ADR 0095).',
         desktop('pi', 'Power', power_page('pi'))),
    ], LEGEND)
    page('d2-computer-desktop.html', 'Computer, desktop', [
        ('d2a · ASIAIR Plus: Settings › Computer (new section). What the box is, its USB 3 and Wi-Fi firmware, the antenna, the temperature, where recordings go, '
         'the system versions, Restart and Shut down.',
         desktop('asiair', 'Computer', computer_page('asiair', desk=True))),
        ('d2b · Raspberry Pi 5: the same section. The antenna choice is greyed with its reason (a Pi 5 has one antenna); USB 3 needs nothing; the rest is the same.',
         desktop('pi', 'Computer', computer_page('pi', desk=True))),
    ], LEGEND)
    page('d3-states-desktop.html', 'States, desktop', [
        ('d3a · ASIAIR Plus during a recording: the antenna may still be chosen (it only takes effect at the next start); Restart, Shut down and Restart now are greyed with the reason.',
         desktop('asiair', 'Computer', computer_page('asiair', antenna_pending=True, rec=True, desk=True), rec=True)),
        ('d3b · Restart asks first and says what happens to the 12 V ports and the antenna.',
         desktop('asiair', 'Computer', computer_page('asiair', antenna_pending=True, desk=True), overlay=RESTART_DLG)),
    ], LEGEND)
    # phone
    page('p1-asiair-phone.html', 'ASIAIR, phone', [
        ('p1a · ASIAIR: the Settings list. Power and Computer replace Power outputs and Power and computer.', phone_list('asiair')),
        ('p1b · ASIAIR: Power (the sheet scrolls; shown whole).', phone_page('Power', power_page('asiair', phone=True))),
        ('p1c · ASIAIR: Computer (shown whole).', phone_page('Computer', computer_page('asiair'))),
    ], LEGEND)
    page('p2-pi-phone.html', 'Raspberry Pi, phone', [
        ('p2a · Raspberry Pi 5: the Settings list. Computer is always there (today Power and computer is absent on a Pi 4).', phone_list('pi')),
        ('p2b · Raspberry Pi 5: Power.', phone_page('Power', power_page('pi', phone=True))),
        ('p2c · Raspberry Pi 5: Computer.', phone_page('Computer', computer_page('pi'))),
    ], LEGEND)
    page('p3-asiair-states-phone.html', 'ASIAIR states, phone', [
        ('p3a · Firmware missing (a box installed without the files from its backup): the list row warns, the section says what is dead and where the files come from.',
         phone_list('asiair', 'problem')),
        ('p3b · The same, Computer: problem first, nothing hidden.', phone_page('Computer', computer_page('asiair', state='problem'), tall=False)),
        ('p3c · Shut down asks, and offers to switch the 12 V ports off first.', phone_page('Computer', computer_page('asiair'), overlay=SHUTDOWN_SHEET, tall=False)),
    ], LEGEND)


if __name__ == '__main__':
    main()
