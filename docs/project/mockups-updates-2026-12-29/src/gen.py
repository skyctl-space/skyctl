#!/usr/bin/env python3
"""Mockups of Settings > Updates: update, go back, pin and notes (2026-12-29, ADR 0098 draft). Writes one HTML board per screen next to this
file; render.mjs turns them into PNG in the folder above. Uses mock.css (night tokens copied from web/src/styles.css) plus updates.css.
Not product code.

Every version number after 1.0.0-beta4, every date in January 2027, every note and every release-note line here is invented. The story is
consistent across the boards: the box ran 1.0.0 (marked good), then 1.0.1; 1.0.2 is published on 13 Jan. "Today" is 14 Jan 2027.
1.0.0 is the first version with this page, so nothing older is offered from it (README, question 6)."""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
MARK = '<img class="mk" src="logo-mark.svg" alt="">'

ICONS = {
    'box': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="14" height="5" rx="1.5"/><rect x="3" y="11" width="14" height="5" rx="1.5"/></svg>',
    'lock': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="4.5" y="9" width="11" height="8" rx="2"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9"/></svg>',
    'wifi': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 8a10 10 0 0 1 14 0M5.5 11a6.5 6.5 0 0 1 9 0M8 14a3 3 0 0 1 4 0"/></svg>',
    'globe': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="10" cy="10" r="7"/><path d="M3 10h14M10 3c2.4 2 2.4 12 0 14M10 3c-2.4 2-2.4 12 0 14"/></svg>',
    'pin': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M10 17s5.5-4.7 5.5-9A5.5 5.5 0 0 0 4.5 8c0 4.3 5.5 9 5.5 9z"/><circle cx="10" cy="8" r="2"/></svg>',
    'drive': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="8" width="14" height="7" rx="2"/><path d="M3 11.5h14"/></svg>',
    'plug': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M7 3v4M13 3v4M5 7h10v3a5 5 0 0 1-10 0zM10 15v2.5"/></svg>',
    'power': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3v6"/><path d="M5.6 6a6 6 0 1 0 8.8 0"/></svg>',
    'update': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M15.5 8A6 6 0 0 0 4.6 6.5M4.5 12a6 6 0 0 0 10.9 1.5"/><path d="M4.5 3.5v3h3M15.5 16.5v-3h-3"/></svg>',
    'sliders': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h12M4 10h12M4 14h12"/></svg>',
    'help': '<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><circle cx="10" cy="10" r="7"/><path d="M8 8a2 2 0 1 1 3 1.7c-.7.4-1 .8-1 1.5M10 14h.01"/></svg>',
}


def sections(upd_summary, upd_tone=''):
    return [
        ('BOX AND ACCESS', None, None),
        ('Box', 'skyctl · Solar', 'box'),
        ('Security', 'Password set', 'lock'),
        ('Wi-Fi', 'Hotspot on', 'wifi'),
        ('Language', 'English', 'globe'),
        ('PLACE AND COMPUTER', None, None),
        ('Site and clock', 'Set · clock from this phone', 'pin'),
        ('Storage', 'Internal storage · 198 GB free', 'drive'),
        ('Power outputs', '4 ports · port 1 on at power-on', 'plug'),
        ('Power and computer', '12.3 V in · 47 °C', 'power'),
        ('Updates', (upd_summary, upd_tone), 'update'),
        ('Advanced', 'RAM buffer 1024 MB', 'sliders'),
        ('HELP AND RECORDS', None, None),
        ('Help and records', 'Guides, logs, about', 'help'),
    ]


def settings_list(upd_summary, upd_tone='', sel='Updates', new=True, lock=False):
    out = []
    for t, s, icon in sections(upd_summary, upd_tone):
        if s is None:
            out.append(f'<div class="sgrp">{t}</div>')
            continue
        tone = ''
        if isinstance(s, tuple):
            s, tone = s
        cls = 'srow' + (' on' if t == sel else '') + (' new' if t == 'Updates' and new else '')
        lk = f'<span class="slock">{ICONS["lock"]}</span>' if (lock and t in ('Wi-Fi', 'Storage', 'Updates')) else ''
        out.append(f'<div class="{cls}"><span class="sico">{ICONS[icon]}</span><span class="smain"><b>{t}</b>'
                   f'<small class="{tone}">{s}</small></span>{lk}<span class="chev">›</span></div>')
    return ''.join(out)


def corner(ver='v1.0.1', extra='', tone=''):
    b = f'<span class="vb {tone}">{extra}</span>' if extra else ''
    return f'<span class="v">{ver}{b}</span>'


def app_behind(msg='Ready to record', mcls='', corner_html=None):
    return ('<div class="hdr">' + MARK + '<span class="wm">Sky<i>Ctl</i></span><span class="on">Online</span>'
            '<div class="r"><span>?</span><span>Files</span><span>◐</span><span>⚙</span><span>Hide controls</span></div></div>'
            '<div class="body" style="background:#0b0908"></div>'
            f'<div class="sbar"><span class="m {mcls}">{msg}</span>{corner_html or corner()}</div>')


def desktop(page_html, upd_summary, upd_tone='', msg='Ready to record', mcls='', corner_html=None, over='', lock=False, title='Updates'):
    dlg = (f'<div class="sdlg"><div class="sdh"><b>Settings</b><span class="x">✕</span></div><div class="sdb">'
           f'<div class="slist">{settings_list(upd_summary, upd_tone, lock=lock)}</div><div class="spage"><h2>{title}</h2>{page_html}</div></div></div>')
    return f'<div class="dev desk">{app_behind(msg, mcls, corner_html)}<div class="scrim"></div>{dlg}{over}</div>'


def phone_list(upd_summary, upd_tone='', lock=False):
    return (f'<div class="dev phone"><div class="psh"><b>Settings</b><span class="x">✕</span></div>'
            f'<div class="pss list">{settings_list(upd_summary, upd_tone, sel=None, lock=lock)}</div></div>')


def phone_page(page_html, over='', title='Updates'):
    return (f'<div class="dev phone"><div class="psh"><span class="x">‹</span><b>{title}</b><span class="x">✕</span></div>'
            f'<div class="pss">{page_html}</div>{over}</div>')


def board(name, title, cols):
    body = ''.join(f'<div class="col"><p class="cap">{cap}</p>{dev}</div>' for cap, dev in cols)
    html = (f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><link rel="stylesheet" href="mock.css">'
            f'<link rel="stylesheet" href="updates.css"></head><body><div class="board">{body}</div></body></html>')
    with open(os.path.join(HERE, name + '.html'), 'w') as f:
        f.write(html)


# ------------------------------------------------------------------ pieces of the page

def stbox(tone, icon, head, paras, buttons=''):
    ps = ''.join(f'<p>{p}</p>' for p in paras)
    br = f'<div class="br">{buttons}</div>' if buttons else ''
    return f'<div class="stbox {tone}"><div class="k"><span class="ico-{icon}"></span>{head}</div>{ps}{br}</div>'


def btn(text, kind=''):
    return f'<span class="btn {kind}">{text}</span>'


def swrow(title, sub, on=True, grey=False):
    return (f'<div class="swrow"><div class="t"><b>{title}</b><small>{sub}</small></div>'
            f'<span class="swt{" on" if on else ""}{" grey" if grey else ""}"><i></i></span></div>')


def badge(text, tone=''):
    return f'<span class="badge {tone}">{text}</span>'


def notes_102(short=False):
    items = ['<li><b>Guiding:</b> the Dec backlash is measured during the calibration, not afterwards.</li>',
             '<li><b>Fix:</b> a flip no longer waits for ever when the mount was parked by its hand controller.</li>',
             '<li><b>Fix:</b> the Files page lists a card that was put in while the page was open.</li>']
    warn = ('<li class="warn"><b>Before you update:</b> the guiding settings gain one value. If you later go back to 1.0.1, '
            'the guiding settings go back to how they were before this update.</li>')
    if short:
        items = items[:2]
    return f'<ul class="chk">{"".join(items)}{warn}</ul>'


# version rows: (version, date line, badges, note, flags)
def vrow(v, sub, badges_html='', note='', on=False, dim=False):
    nt = f'<span class="nt">{note}</span>' if note else ''
    return (f'<div class="vrow{" on" if on else ""}{" dim" if dim else ""}"><div class="vm"><b>{v}</b><small>{sub}</small>{nt}</div>'
            f'<div class="vb">{badges_html}</div></div>')


OLDER = ('<div class="more">Older versions (1.0.0-beta4 and before) have no Updates page, so going back to them is done from a terminal: '
         '<u style="color:#9fd0ff">Updating, in the manual</u>.</div>')


def version_rows(running='1.0.1', sel=None, failed_102=False, offline=False, pinned=None):
    rows = []
    if running != '1.0.2':
        b = badge('Failed', 'bad') if failed_102 else badge('New', 'info')
        sub = '13 Jan · did not start on this box, 14 Jan 21:12' if failed_102 else '13 Jan · not installed yet'
        if offline:
            sub = '13 Jan · not installed · needs internet'
        rows.append(vrow('1.0.2', sub, b, 'went back by itself: the camera thread stopped' if failed_102 else '', on=sel == '1.0.2', dim=offline))
    else:
        rows.append(vrow('1.0.2', '13 Jan · running since 14 Jan · 1 h', badge('Running', 'run'), '', on=sel == '1.0.2'))
    r101 = badge('Running', 'run') if running == '1.0.1' else badge('Kept', '')
    if pinned == '1.0.1':
        r101 = badge('Pinned', 'warn') + r101
    rows.append(vrow('1.0.1', '9 Jan · ran 4 nights, 19 h · no crash', r101 + badge('Good', 'ok'),
                     'Flip and guiding fine on the 12 Jan Sun', on=sel == '1.0.1'))
    rows.append(vrow('1.0.0', '2 Jan · ran 6 nights, 31 h · 1 crash', badge('Kept', '') + badge('Good', 'ok'),
                     'worked well on the 3 Jan session', on=sel == '1.0.0'))
    return '<div class="vrows">' + ''.join(rows) + OLDER + '</div>'


def editor_101(phone=False, running=True):
    gb = btn('Running now', 'dis') if running else btn('Go back to 1.0.1…')
    return ('<div class="ved"><div class="h">Version</div><div class="vt">1.0.1 ' + badge('Good', 'ok') + '</div>'
            '<div class="facts"><span>Published</span><b>9 Jan 2027</b><span>On this box</span><b>10 Jan to today · 4 nights · 19 h</b>'
            '<span>Recordings</span><b>212 · 3 sessions</b><span>Crashes</span><b>none</b><span>Installer</span><b>kept on this box (27 MB)</b></div>'
            '<div class="lbl">Your note</div><div class="ta">Flip and guiding fine on the 12 Jan Sun</div>'
            + swrow('Marked good', 'The version offered first when you go back.', True)
            + f'<div class="br" style="display:flex;gap:8px;margin-top:8px">{gb}<span class="btn link">What changed in 1.0.1</span></div></div>')


def editor_100(phone=False):
    return ('<div class="ved"><div class="h">Version</div><div class="vt">1.0.0 ' + badge('Good', 'ok') + badge('Kept', '') + '</div>'
            '<div class="facts"><span>Published</span><b>2 Jan 2027</b><span>On this box</span><b>2 Jan to 10 Jan · 6 nights · 31 h</b>'
            '<span>Recordings</span><b>540 · 6 sessions</b><span>Crashes</span><b>1 (5 Jan 23:40, it restarted by itself)</b>'
            '<span>Installer</span><b>kept on this box: works without internet</b><span>Settings</span><b>copy from 10 Jan, when you left it</b></div>'
            '<div class="lbl">Your note</div><div class="ta">worked well on the 3 Jan session</div>'
            + swrow('Marked good', 'The version offered first when you go back.', True)
            + '<div class="br" style="display:flex;gap:8px;margin-top:8px;flex-wrap:wrap">' + btn('Go back to 1.0.0…') + '<span class="btn link">What changed in 1.0.0</span></div></div>')


AUTO = swrow('Look for updates by itself', 'Once a day, when the box has internet. It never installs anything by itself.', True)
PINROW = swrow('Stay on this version (pin)', 'Updates wait until you turn this off, also <span class="mono">apt upgrade</span> in a terminal.', False)

# ------------------------------------------------------------------ u01 up to date

P01 = (stbox('ok', 'ok', '<span>SkyCtl <span class="ver">1.0.1</span> is the newest version</span>',
             ['Checked today at 21:40 with apt.skyctl.app. The camera libraries and the sky picture are up to date too.'],
             btn('Look again') + '<span class="faint" style="font-size:13px">Last update: 10 Jan, from 1.0.0</span>')
       + AUTO + PINROW
       + '<div class="lbl">Versions on this box</div>'
       + '<div class="vcols">' + version_rows('1.0.1', sel='1.0.1').replace(vrow('1.0.2', '13 Jan · not installed yet', badge('New', 'info'), ''), '') + editor_101() + '</div>')

board('u01-up-to-date-desktop', 'u01 up to date desktop', [
    ('u01 · Settings › Updates, desktop: up to date. A new section in Place and computer (dashed outline: new). The state box first, then the two switches, '
     'then the versions this box has run, with your note on each; rows select, one editor beside them. The status bar\'s version corner opens this page.',
     desktop(P01, '1.0.1 · up to date', corner_html=corner('v1.0.1'))),
])

# ------------------------------------------------------------------ u02 update available

P02 = (stbox('info', 'info', 'SkyCtl 1.0.2 is available',
             ['Published 13 Jan. You run <b>1.0.1</b>.', '<b>In short</b>' + notes_102()],
             btn('Install 1.0.2…', 'pri') + '<span class="btn link">All the release notes</span>')
       + '<div class="two" style="margin-top:-2px"><div>' + AUTO + '</div><div>' + PINROW + '</div></div>'
       + '<div class="lbl">What an update does</div><ul class="chk">'
       '<li class="ok">SkyCtl stops and starts again: about a minute without the page. Tracking and guiding come back by themselves.</li>'
       '<li class="ok">Your recordings, calibration frames and logs are not touched. Your settings are kept, and copied first.</li>'
       '<li class="ok">1.0.1 stays on this box, so you can go back to it, also without internet.</li>'
       '<li class="ok">If 1.0.2 does not start, the box goes back to 1.0.1 by itself.</li></ul>')

PH02 = (stbox('info', 'info', '1.0.2 is available', ['13 Jan · you run <b>1.0.1</b>.', '<b>In short</b>' + notes_102(short=True)],
              btn('Install 1.0.2…', 'pri grow'))
        + '<ul class="chk"><li class="ok">About a minute without the page; recordings and settings kept.</li><li class="ok">If it does not start, the box goes back to 1.0.1 by itself.</li></ul>'
        + AUTO + PINROW + '<div class="lbl">Versions on this box</div>' + version_rows('1.0.1'))

board('u02-available-desktop', 'u02 available desktop', [
    ('u02 · Update available. The release\'s "In short" lines and its "Before you update" line come from the release notes (a new rule for writing them, '
     'README). One ember button. The status bar corner says it too (info colour, no dot on the gear: ADR 0056 keeps that dot for security).',
     desktop(P02, '1.0.2 available', 'info', corner_html=corner('v1.0.1', '1.0.2 available', 'info'))),
])
board('u02-available-phone', 'u02 available phone', [
    ('u02a · Phone, Settings list: the Updates row says it.', phone_list('1.0.2 available', 'info')),
    ('u02b · Phone, Updates: the same, in one column (the page scrolls inside the sheet).', phone_page(PH02)),
])

# ------------------------------------------------------------------ u03 confirm

C03 = ('<div class="scrim in"></div><div class="cdlg"><h3>Install SkyCtl 1.0.2?</h3>'
       '<ul class="chk"><li class="ok">Settings are copied first (to go back to them later).</li>'
       '<li class="ok">1.0.1 is kept on this box.</li>'
       '<li class="warn">SkyCtl restarts: <b>about a minute without the page</b> on every phone and computer. Tracking and guiding stop and come back by themselves.</li>'
       '<li class="warn">Until it has restarted, nobody can start a recording, a run or a Go to.</li>'
       '<li>Download: 27 MB (the camera libraries and the sky picture have not changed).</li></ul>'
       '<div class="br">' + btn('Cancel') + btn('Install and restart', 'pri') + '</div></div>')

board('u03-confirm-desktop', 'u03 confirm desktop', [
    ('u03 · Install asks once, with what will happen. Admin only (the route is tagged security, audited). The same sheet on a phone slides up from the bottom.',
     desktop(P02, '1.0.2 available', 'info', corner_html=corner('v1.0.1', '1.0.2 available', 'info'), over=C03)),
])

# ------------------------------------------------------------------ u04 installing

P04 = (stbox('run', 'info', 'Installing SkyCtl 1.0.2',
             ['Started by you at 21:12 from this computer.',
              '<ul class="chk"><li class="ok">Settings copied (14 files, 210 kB)</li><li class="ok">1.0.1 kept on this box</li>'
              '<li class="run">Downloading 1.0.2: 18 of 27 MB<div class="bar" style="width:260px"><i style="width:66%"></i></div></li>'
              '<li class="todo">Install</li><li class="todo">Restart SkyCtl</li><li class="todo">Check that 1.0.2 answers and its camera thread runs</li></ul>'],
             btn('Cancel the download') + '<span class="why" style="margin:0">Cancel works until the install starts. After that it runs to the end, or goes back to 1.0.1.</span>')
       + '<div class="lbl">Meanwhile</div><ul class="chk"><li class="warn">Recording, runs and Go to are locked until 1.0.2 answers. The picture still works; the install itself waits for the mount to stand still.</li></ul>')

board('u04-installing-desktop', 'u04 installing desktop', [
    ('u04 · Installing: the steps in order, the one running drawn as a turning ring. The status bar says it on every page of the app, not only here.',
     desktop(P04, 'Installing 1.0.2…', 'info', msg='Installing SkyCtl 1.0.2: downloading', corner_html=corner('v1.0.1', 'Installing 1.0.2', 'run'))),
])

# ------------------------------------------------------------------ u05 restart (phone)

def phone_app(msg, mcls='', corner_html=None, over=''):
    return (f'<div class="dev phone"><div class="hdr">{MARK}<span class="wm">Sky<i>Ctl</i></span><div class="r"><span>?</span><span>▤</span><span>◐</span><span>⚙</span><span>⇔</span></div></div>'
            '<div class="body"><div class="stagewrap"><div class="pic"><div class="img"><div class="sun" style="width:200px;height:200px;left:80px;top:30px"></div></div>'
            '<div class="vitals"><div class="ok">Guide <b>0.6″</b></div><div class="ok">Buffer <b>0 %</b></div><div class="ok">Drops <b>0</b></div><div class="ok">Free <b>198 GB</b></div><div class="off">Flip <b>–</b></div></div></div></div>'
            '<div class="panel"></div>'
            '<div class="tabs"><div><i></i>Camera</div><div><i></i>Focus</div><div><i></i>Aim</div><div><i></i>Track</div><div class="on"><i></i>Record</div><div><i></i>More</div></div>'
            f'<div class="sbar"><span class="m {mcls}">{msg}</span>{corner_html or corner()}</div></div>{over}</div>')


R05 = ('<div class="scrim in"></div><div class="reconn"><h3>SkyCtl is restarting with 1.0.2</h3>'
       '<p class="hint">This page finds it again by itself, usually within a minute. Nothing to press.</p>'
       '<ul class="chk"><li class="ok">Installed</li><li class="run">Waiting for SkyCtl to answer · 0:24</li></ul>'
       '<p class="why">After 4 minutes without an answer the box goes back to 1.0.1 by itself, and this page says so.</p></div>')

board('u05-restart-phone', 'u05 restart phone', [
    ('u05a · Phone, during the restart: the page cannot reach SkyCtl, so the page itself (already loaded) shows this over everything; it is the only thing that can be shown while the server is away.',
     phone_app('Installing SkyCtl 1.0.2', '', corner('v1.0.1', 'Restarting', 'run'), R05)),
    ('u05b · Back: the page reloads itself once (the new version\'s page), and the status bar says it for a minute. Tracking was resumed by itself (existing behaviour).',
     phone_app('Updated to 1.0.2. Tracking resumed.', 'ok', corner('v1.0.2'))),
    ('u05c · The Updates page after it: 1.0.2 running, 1.0.1 kept.',
     phone_page(stbox('ok', 'ok', 'SkyCtl 1.0.2 is running', ['Installed today at 21:13, from 1.0.1. If something is wrong tonight, go back to 1.0.1 below.'],
                      btn('Write a note on 1.0.2'))
                + AUTO + '<div class="lbl">Versions on this box</div>' + version_rows('1.0.2'))),
])

# ------------------------------------------------------------------ u06 failed with automatic rollback

P06 = (stbox('bad', 'bad', '1.0.2 did not start, so the box went back to 1.0.1',
             ['At 21:13 SkyCtl 1.0.2 started, but its camera thread stopped twice within a minute. The box put <b>1.0.1</b> back '
              'and the settings as they were at 21:12. Your recordings were not touched.',
              'Nothing else will try 1.0.2 by itself. You can try it again, or wait for the next version.'],
             btn('Show what went wrong') + btn('Try 1.0.2 again…') + '<span class="btn link">Report it on GitHub</span>')
       + AUTO + PINROW + '<div class="lbl">Versions on this box</div>'
       + '<div class="vcols">' + version_rows('1.0.1', sel='1.0.2', failed_102=True)
       + ('<div class="ved"><div class="h">Version</div><div class="vt">1.0.2 ' + badge('Failed', 'bad') + '</div>'
          '<div class="facts"><span>Published</span><b>13 Jan 2027</b><span>On this box</span><b>14 Jan 21:13, 70 s</b>'
          '<span>What happened</span><b>the camera thread stopped (twice)</b><span>Went back to</span><b>1.0.1 and the settings of 21:12</b></div>'
          '<div class="lbl">Your note</div><div class="ta ph">Write what you saw, for the next time…</div></div>') + '</div>')

board('u06-failed-desktop', 'u06 failed desktop', [
    ('u06 · Failed, with the automatic way back. The box went back by itself (decided on the box by the update helper, not by a page). The red state box stays until it is read; the corner says 1.0.1 with "went back".',
     desktop(P06, 'Went back to 1.0.1', 'bad', msg='1.0.2 did not start: back on 1.0.1', mcls='bad', corner_html=corner('v1.0.1', 'went back', 'bad'))),
])
board('u06-failed-phone', 'u06 failed phone', [
    ('u06a · Phone, the page after the box went back: the status bar says it first.',
     phone_app('1.0.2 did not start: back on 1.0.1', 'bad', corner('v1.0.1', 'went back', 'bad'))),
    ('u06b · Phone, Updates.',
     phone_page(stbox('bad', 'bad', '1.0.2 did not start', ['Its camera thread stopped twice. The box went back to <b>1.0.1</b> and your settings of 21:12 by itself. Recordings untouched.'],
                      btn('What went wrong') + btn('Try again…'))
                + '<div class="lbl">Versions on this box</div>' + version_rows('1.0.1', failed_102=True))),
])

# ------------------------------------------------------------------ u07 pinned

P07 = (stbox('warn', 'warn', 'Pinned to 1.0.1',
             ['1.0.2 is available (13 Jan), but this box stays on <b>1.0.1</b> until you unpin it. A manual '
              '<span class="mono">sudo apt upgrade</span> leaves it too (the camera libraries and the sky picture are held with it).'],
             btn('Install 1.0.2…', 'dis') + btn('Unpin'))
       + '<p class="why" style="margin:-4px 0 8px">Install is greyed: pinned to 1.0.1. Unpin first.</p>'
       + AUTO + swrow('Stay on this version (pin)', 'Pinned on 12 Jan by you: "Messier marathon weekend, no changes".', True)
       + '<div class="lbl">Versions on this box</div><div class="vcols">' + version_rows('1.0.1', sel='1.0.1', pinned='1.0.1') + editor_101() + '</div>')

board('u07-pinned-desktop', 'u07 pinned desktop', [
    ('u07 · Pinned: the box still looks for updates and says what it found, but Install and Go back are greyed with the reason. The pin is apt\'s own hold, so a terminal respects it too.',
     desktop(P07, 'Pinned to 1.0.1', 'warn', corner_html=corner('v1.0.1', 'pinned', ''))),
])

# ------------------------------------------------------------------ u08 version list, go back

P08 = (stbox('ok', 'ok', 'SkyCtl 1.0.2 is running', ['Since today at 21:13, from 1.0.1. Checked at 21:40: the newest.'])
       + '<div class="lbl">Versions on this box</div><div class="vcols">' + version_rows('1.0.2', sel='1.0.0') + editor_100() + '</div>'
       + '<p class="why">Going back offers first the newest version you marked good. Only versions from 1.0.0 on are listed: they all have this page, so you can always come forward again from here.</p>')

PH08 = ('<div class="lbl" style="margin-top:0">Versions on this box</div>' + version_rows('1.0.2', sel='1.0.0') + '<div style="height:8px"></div>' + editor_100(True))

board('u08-versions-desktop', 'u08 versions desktop', [
    ('u08 · The version list with notes, and Go back. Each row: version, date, how long it ran here, crashes, your note; badges RUNNING, GOOD, KEPT (its installer is on the box). '
     'The editor beside it has the note, Marked good and Go back.',
     desktop(P08, '1.0.2 · up to date', corner_html=corner('v1.0.2'))),
])
board('u08-versions-phone', 'u08 versions phone', [
    ('u08 · Phone: the rows, then the editor of the selected row under them (the page scrolls inside the sheet).', phone_page(PH08)),
])

# ------------------------------------------------------------------ u09 go back confirm

C09 = ('<div class="scrim in"></div><div class="cdlg" style="width:660px"><h3>Go back to SkyCtl 1.0.0?</h3>'
       '<p class="hint">You run 1.0.2. Its installer is kept on this box, so this works without internet.</p>'
       '<div class="lbl">Settings</div>'
       '<div class="opt on"><span class="rad"></span><div class="m"><b>The settings of 10 Jan, when you left 1.0.0</b>'
       '<div>Recommended: 1.0.0 knows them. Changes since then are undone: the guiding settings, the name of power port 3, one Wi-Fi network.</div></div></div>'
       '<div class="opt"><span class="rad"></span><div class="m"><b>Today\'s settings</b>'
       '<div>Kept as they are. 1.0.0 reads what it knows; a section it does not understand starts from its defaults.</div></div></div>'
       '<ul class="chk"><li class="ok">Recordings, calibration frames, logs and your notes are not touched.</li>'
       '<li class="ok">Today\'s settings are copied first: going forward again can bring them back.</li>'
       '<li class="warn">SkyCtl restarts: about a minute without the page.</li></ul>'
       '<div class="br">' + btn('Cancel') + btn('Go back and restart', 'pri') + '</div></div>')

board('u09-go-back-desktop', 'u09 go back desktop', [
    ('u09 · Go back asks which settings to use. The default is the copy taken when you left that version (README, question 3). The list of what differs is computed by the server from the two copies.',
     desktop(P08, '1.0.2 · up to date', corner_html=corner('v1.0.2'), over=C09)),
])

# ------------------------------------------------------------------ u10 offline

PH10 = (stbox('', 'info', 'No internet: could not look for updates',
              ['Last looked on 12 Jan at 18:02 (2 days ago). What this box knew then is below. Versions kept on the box can still be installed.'],
              btn('Look again'))
        + AUTO + '<div class="lbl">Versions on this box</div>' + version_rows('1.0.1', sel='1.0.0', offline=True)
        + '<p class="why">1.0.2 needs internet to download. 1.0.0 is kept on the box: Go back works here.</p>')

board('u10-offline-phone', 'u10 offline phone', [
    ('u10a · Phone, in the field with no internet: the Updates row says when it last looked.', phone_list('1.0.1 · last looked 2 days ago')),
    ('u10b · Phone, Updates offline: no error colour (being offline in a field is normal), the date it last looked, and the kept versions still usable.', phone_page(PH10)),
])

# ------------------------------------------------------------------ u11 recording

REC = '<div class="recbar2"><span class="recdot"></span><b>Recording 12:40</b><span class="muted">· until you press Stop</span></div>'
P11 = (REC + stbox('info', 'info', 'SkyCtl 1.0.2 is available', ['Published 13 Jan. You run <b>1.0.1</b>.', '<b>In short</b>' + notes_102(short=True)],
                   btn('Install 1.0.2…', 'dis'))
       + '<p class="why" style="margin:-4px 0 8px">Not during a recording: an update restarts SkyCtl. Install is offered again when the recording ends.</p>'
       + AUTO + swrow('Stay on this version (pin)', 'Pin and unpin also wait for the recording to end.', False, grey=True)
       + '<div class="lbl">Versions on this box</div><div class="vcols">' + version_rows('1.0.1', sel='1.0.1')
       + editor_101().replace(btn('Running now', 'dis'), btn('Running now', 'dis')) + '</div>'
       + '<p class="why">Notes and Marked good can be changed at any time, also now.</p>')

PH11 = (REC + stbox('info', 'info', '1.0.2 is available', ['13 Jan · you run <b>1.0.1</b>.'], btn('Install 1.0.2…', 'dis grow'))
        + '<p class="why" style="margin:-4px 0 8px">Not during a recording: an update restarts SkyCtl. Offered again when it ends.</p>'
        + swrow('Stay on this version (pin)', 'Waits for the recording to end.', False, grey=True)
        + '<div class="lbl">Versions on this box</div>' + version_rows('1.0.1'))

board('u11-recording-desktop', 'u11 recording desktop', [
    ('u11 · A recording runs: Install, Go back, pin and unpin are greyed (dashed) with the reason written under them; the notes stay editable. The same reasons cover a run, a flip, '
     'tracking, guiding, a stack in progress and a mount that moves (the list the desktop app already uses).',
     desktop(P11, '1.0.2 available', 'info', msg='Recording', corner_html=corner('v1.0.1', '1.0.2 available', 'info'), lock=True)),
])
board('u11-recording-phone', 'u11 recording phone', [
    ('u11a · Phone, Settings list during a recording: the padlock on rows whose actions wait (existing pattern).', phone_list('1.0.2 available', 'info', lock=True)),
    ('u11b · Phone, Updates during a recording.', phone_page(PH11)),
])

# ------------------------------------------------------------------ u12 the desktop app (Windows)

P12 = (stbox('info', 'info', 'SkyCtl for Windows 1.0.2 is available',
             ['Published 13 Jan. You run <b>1.0.1</b>.', '<b>In short</b>' + notes_102(short=True)],
             btn('Install 1.0.2…', 'pri') + '<span class="btn link">All the release notes</span>')
       + '<div class="lbl">What an update does here</div><ul class="chk">'
       '<li class="ok">SkyCtl closes, Windows\' installer runs (a small progress window) and SkyCtl opens again. Phones lose the page for about a minute.</li>'
       '<li class="ok">The installer is checked against the project\'s update key before it runs. Settings are copied first.</li>'
       '<li class="warn">Going back downloads the older installer: it needs internet.</li></ul>'
       + AUTO + PINROW
       + '<div class="lbl">Versions on this computer</div><div class="vcols">'
       + version_rows('1.0.1', sel='1.0.0').replace('Kept', 'Signed') + editor_100().replace('kept on this box: works without internet', 'downloaded and checked when you go back')
       .replace(badge('Kept', ''), badge('Signed', '')) + '</div>')

board('u12-windows-desktop', 'u12 windows desktop', [
    ('u12 · The Windows and macOS apps: the same section and the same words, served by the app\'s own server; the installing is done by the app (its Tauri updater), '
     'never by the page. Versions are downloaded on demand and checked with the update key; no installer is kept (README, question 7).',
     desktop(P12, '1.0.2 available', 'info', corner_html=corner('v1.0.1', '1.0.2 available', 'info'))),
])

# ------------------------------------------------------------------ u13 the status bar corner

def bar(msg, ver, extra='', tone='', mcls=''):
    return f'<div class="sbar"><span class="m {mcls}">{msg}</span>{corner(ver, extra, tone)}</div>'


CORN = ('<div class="corners">'
        '<p class="lab">Up to date (today\'s corner, unchanged)</p>' + bar('Ready to record', 'v1.0.1')
        + '<p class="lab">An update is available (info, a button that opens Settings › Updates)</p>' + bar('Ready to record', 'v1.0.1', '1.0.2 available', 'info')
        + '<p class="lab">Installing (everyone sees it, also a phone that did not start it)</p>' + bar('Installing SkyCtl 1.0.2: downloading', 'v1.0.1', 'Installing 1.0.2', 'run')
        + '<p class="lab">Updated (the message goes after a minute; the corner stays plain)</p>' + bar('Updated to 1.0.2. Tracking resumed.', 'v1.0.2', mcls='ok')
        + '<p class="lab">Went back by itself (stays until the Updates page has been opened)</p>' + bar('1.0.2 did not start: back on 1.0.1', 'v1.0.1', 'went back', 'bad', 'bad')
        + '<p class="lab">Pinned (plain: a choice, not a problem)</p>' + bar('Ready to record', 'v1.0.1', 'pinned')
        + '<p class="lab">A local build (today\'s, unchanged): the Updates page says it was not installed from the repository and offers nothing</p>' + bar('Ready to record', 'v1.0.2 (local 3f9c2a1)')
        + '</div>')

board('u13-status-corner', 'u13 status corner', [
    ('u13 · The version corner of the status bar, in each state (desktop width; the phone\'s is the same, shortened to the badge).', CORN),
])
print('ok')
