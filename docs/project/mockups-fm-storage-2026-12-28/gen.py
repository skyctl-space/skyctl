#!/usr/bin/env python3
"""Mockups of the file manager with storage devices (2026-12-28). Writes one HTML page per screen next to this file;
render.mjs turns them into PNG at the device's size (phone 390 x 844, desktop 1180 x 820). Not product code.

Every name, id, size and folder here is invented. The numbers are consistent across the screens: two session folders
(12.3 GB) plus their 6 stacks and 2 calibration masters (0.26 GB) copied from the internal data partition to a USB SSD."""
import os
# rustflare-legacy:file: the mockups name the drive folder rustflare/ that an older drive keeps for good (AGENTS.md)

HERE = os.path.dirname(os.path.abspath(__file__))

DRIVE = '<svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><rect x="3" y="7" width="18" height="10" rx="2"/><circle cx="17" cy="12" r="1.2" fill="currentColor"/><path d="M6 12h6"/></svg>'
CHIP = '<svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><rect x="5" y="5" width="14" height="14" rx="2"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/></svg>'
STICK = '<svg class="ico" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><rect x="7" y="9" width="10" height="13" rx="2"/><path d="M9 9V3h6v6M11 5v1M13 5v1"/></svg>'

# id, label, icon, kind line, total, free (GB), folder line, badges, flags
DEV = {
    'int': dict(label='Internal data', icon=CHIP, kind='Built in · ext4 · 22.4 GB', total=22.4, free=6.4, used_by_us=14.0,
                folder='Recordings in <code>skyctl/</code> · 14.0 GB · 2 GB kept free for the system', idw='id 6c1e…77a0', fixed=True),
    'ssd': dict(label='FIELD SSD', icon=DRIVE, kind='USB 3 · exFAT · 1 TB', total=1000, free=612, used_by_us=340,
                folder='Recordings in <code>skyctl/</code> · 340 GB', idw='id 4F2A-91C3'),
    'stick': dict(label='STICK 64', icon=STICK, kind='USB 2 · FAT32 · 64 GB', total=64, free=58.1, used_by_us=0,
                  folder='No SkyCtl folder yet: a copy makes <code>skyctl/</code>', idw='id 1B07-E5D2'),
    'old': dict(label='OLD ARCHIVE', icon=DRIVE, kind='USB 3 · ext4 · 2 TB', total=2000, free=1210, used_by_us=640,
                folder='Recordings in <code>rustflare/</code> (from before the rename, kept as it is) · 640 GB', idw='id a91f…03bd'),
    'ro': dict(label='LAPTOP DISK', icon=DRIVE, kind='USB 3 · ntfs · 500 GB', total=500, free=212, used_by_us=0,
               folder='Mounted read-only: you can browse and copy from it, nothing can be written to it', idw='id 7E5C…A410'),
}


def gb(x):
    return f'{x/1000:.2f} TB' if x >= 1000 else f'{x:.0f} GB' if x >= 100 else f'{x:.1f} GB'


def usage(d, add=0.0, acc=False):
    used = (d['total'] - d['free']) / d['total'] * 100
    a = f'<i class="add" style="left:{used:.1f}%;width:{max(add / d["total"] * 100, 1.2):.1f}%"></i>' if add else ''
    return f'<div class="bar{" acc" if acc else ""}"><i style="width:{used:.1f}%"></i>{a}</div>'


def badges(*bs):
    return '<span class="badges">' + ''.join(f'<span class="badge {c}">{t}</span>' for c, t in bs) + '</span>'


def devcard(key, cap=False, sel=False, mini=False, buttons=True, extra_badges=(), gone=False, override=None):
    d = dict(DEV[key], **(override or {}))
    bs = list(extra_badges)
    if cap:
        bs.insert(0, ('run', 'Capture'))
    if key == 'stick':
        bs.append(('warn', '4 GB file limit'))
    if key == 'ro':
        bs.append(('bad', 'Read-only'))
    cls = 'devc' + (' cap' if cap else '') + (' sel' if sel else '') + (' mini' if mini else '') + (' gone' if gone else '')
    free = f'{gb(d["free"])} free of {gb(d["total"])}'
    if mini:
        return (f'<div class="{cls}"><div class="h">{d["icon"]}<b>{d["label"]}</b>{badges(*bs)}</div>'
                f'{usage(d)}<div class="k">{free}</div></div>')
    btns = ''
    if buttons:
        b = ['<span class="btn sm">Open</span>']
        if not cap and key != 'ro':
            b.append('<span class="btn sm">Use for captures…</span>')
        if d.get('fixed'):
            b.append('<span class="note" style="margin-left:auto">Built in: nothing to eject</span>')
        else:
            b.append('<span class="btn sm" style="margin-left:auto">Eject…</span>')
        btns = '<div class="row" style="margin-top:3px">' + ''.join(b) + '</div>'
    return (f'<div class="{cls}"><div class="h">{d["icon"]}<b>{d["label"]}</b>{badges(*bs)}</div>'
            f'<div class="k">{d["kind"]} · <i>{d["idw"]}</i></div>{usage(d)}'
            f'<div class="k">{free}</div><div class="f">{d["folder"]}</div>{btns}</div>')


def top(summary, desk=False):
    return f'<div class="top"><h2>Files</h2><div class="sum">{summary}</div><span class="x">✕</span></div>'


def jobline(t, s, right='', bar=None):
    b = f'<div class="bar acc" style="margin-top:4px"><i style="width:{bar}%"></i></div>' if bar is not None else ''
    return f'<div class="job"><div class="t"><b>{t}</b><span>{s}</span>{b}</div>{right}</div>'


def crumbs(*parts):
    out = []
    for i, p in enumerate(parts):
        out.append(f'<span class="c{" cur" if i == len(parts) - 1 else ""}">{p}</span>')
    return '<div class="crumbs">' + '<span>›</span>'.join(out) + '</div>'


def frow(name, sub, size='', sel=None, dirn=False, state=None, scls=''):
    cb = '' if sel is None else f'<span class="cb{" on" if sel == True else " dis" if sel == "dis" else ""}">{"✓" if sel == True else ""}</span>'
    st = f'<span class="st {scls}">{state}</span>' if state else ''
    chev = '<span class="chev">›</span>' if dirn else ''
    return (f'<li class="fr{" sel" if sel == True else ""}">{cb}<div class="m"><div class="n">{name}</div><div class="s">{sub}</div></div>'
            f'<span class="sz">{size}</span>{st}{chev}</li>')


def page(name, w, h, inner, cls):
    html = (f'<!doctype html><html lang="en"><head><meta charset="utf-8"><title>{name}</title><!-- rustflare-legacy:file (the drive folder kept for good) -->'
            f'<link rel="stylesheet" href="fm.css"><style>body{{width:{w}px;height:{h}px}}</style></head>'
            f'<body><div class="dev {cls}">{inner}</div></body></html>')
    with open(os.path.join(HERE, name + '.html'), 'w') as f:
        f.write(html)


def phone(name, inner):
    page(name, 390, 844, inner, 'phone')


def desk(name, inner):
    page(name, 1180, 820, inner, 'desk')


CAPJOB = jobline('Capture drive: Internal data', '6.4 GB free · about 9 min of video at 60 fps', '<span class="badge run">Idle</span>')

# --------------------------------------------------------------------------- 01 places (the devices)
phone('01-places-phone',
      top('5 places · 1.88 TB free in all')
      + CAPJOB + crumbs('Places')
      + '<div class="list" style="display:flex;flex-direction:column;gap:7px;padding-top:2px">'
      + devcard('int', cap=True) + devcard('ssd') + devcard('stick') + devcard('old') + devcard('ro')
      + '</div>')

desk('01-places-desktop',
     top('5 places · 1.88 TB free in all') + CAPJOB
     + '<div class="body"><div class="side"><h3>Places</h3>'
     + devcard('int', cap=True, mini=True, sel=True) + devcard('ssd', mini=True) + devcard('stick', mini=True) + devcard('old', mini=True) + devcard('ro', mini=True)
     + '</div><div class="list" style="padding:8px 14px">' + crumbs('Places')
     + '<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px">'
     + devcard('int', cap=True) + devcard('ssd') + devcard('stick') + devcard('old') + devcard('ro')
     + '<div class="box"><div class="k">How a copy lands</div><p>On every drive SkyCtl uses <b>one</b> folder: the one it already has '
       '(<span class="mono">rustflare/</span> on an older drive stays as it is), or <span class="mono">skyctl/</span> on a fresh one. '
       'A copy keeps the same day folders, session folders and names inside it.</p><p>Drives are told apart by their id, '
       'never by their name or where they are plugged.</p></div>'
     + '</div></div></div>')

# --------------------------------------------------------------------------- 02 browse and select
SESS = [
    ('jupiter_ASI462MC_c8-barlow2x', '8 recordings · 6 stacks · catalog', '6.2 GB', True),
    ('moon_ASI462MC_c8', '4 recordings · 1 video over 4 GB', '6.1 GB', True),
    ('sun_ha_ASI174MM_lunt60', '22 bursts · 22 stacks', '9.4 GB', False),
    ('other_ASI462MC_c8', '3 single frames', '41 MB', False),
]
rows = ''.join(frow(n, s, z, sel=on, dirn=True) for n, s, z, on in SESS)
SELFOOT_P = ('<div class="foot"><div class="selsum"><b>2 selected</b> · 12.3 GB · 19 files</div>'
             '<div class="row"><span class="btn pri grow">Copy to…</span><span class="btn grow">Move to…</span></div>'
             '<div class="row" style="margin-top:8px"><span class="btn grow">Download .tar</span><span class="btn dan grow">Delete…</span></div></div>')
phone('02-browse-phone',
      top('Internal data · 6.4 GB free') + CAPJOB + crumbs('Places', 'Internal data', '2026-12-27')
      + '<div class="chips">Target <span class="chip">jupiter</span><span class="chip">moon</span><span class="chip">sun_ha</span><span class="chip">other</span></div>'
      + '<div class="chips">Show <span class="chip on">All</span><span class="chip">Recordings</span><span class="chip">Stacks</span><span class="chip">Darks and flats</span></div>'
      + '<div class="list"><ul class="fl">' + frow('Select all in 2026-12-27', '4 folders · 21.7 GB', sel=False) + rows + '</ul></div>' + SELFOOT_P)

FILES = [
    ('burst_213405_001.ser', '21:34:05 · 1200 frames · 1280×960 · stacked', '1.6 GB', True),
    ('burst_213912_002.ser', '21:39:12 · 1200 frames · stacked', '1.6 GB', True),
    ('burst_214420_003.ser', '21:44:20 · 1200 frames · stacked', '1.6 GB', True),
    ('burst_215031_004.ser', '21:50:31 · 900 frames · not stacked yet', '1.2 GB', False),
    ('catalog.json', 'names the dark and flat of each recording', '3 KB', None),
]
frows = ''.join(frow(n, s, z, sel=on) for n, s, z, on in FILES)
desk('02-browse-desktop',
     top('Internal data · 6.4 GB free') + CAPJOB
     + '<div class="body"><div class="side"><h3>Places</h3>'
     + devcard('int', cap=True, mini=True, sel=True) + devcard('ssd', mini=True) + devcard('stick', mini=True) + devcard('old', mini=True)
     + '<h3>Internal data</h3><div class="tree"><div>▾ skyctl</div><div>&nbsp;&nbsp;▾ 2026-12-27</div>'
       '<div class="cur">&nbsp;&nbsp;&nbsp;&nbsp;jupiter_ASI462MC_c8-barlow2x</div><div>&nbsp;&nbsp;&nbsp;&nbsp;moon_ASI462MC_c8</div>'
       '<div>&nbsp;&nbsp;▸ 2026-12-26</div><div>&nbsp;&nbsp;▸ stacks</div><div>&nbsp;&nbsp;▸ calibration</div><div>&nbsp;&nbsp;▸ logs</div></div>'
     + '</div><div style="flex:1;display:flex;flex-direction:column;min-width:0">'
     + crumbs('Places', 'Internal data', '2026-12-27', 'jupiter_ASI462MC_c8-barlow2x')
     + '<div class="chips">Show <span class="chip on">All</span><span class="chip">Recordings</span><span class="chip">Stacks</span><span class="chip">Darks and flats</span>'
       '<span style="margin-left:auto" class="chip">Sort: name</span><span class="chip">Select all</span></div>'
     + '<div class="list"><ul class="fl">' + frows + '</ul>'
     + '<p class="note" style="margin:10px 6px">A recording is one item: its <span class="mono">.ser</span>, its <span class="mono">.json</span> note and any '
       '<span class="mono">_part2</span>, <span class="mono">_part3</span> pieces always travel together. Its stacks and the darks and flats its catalog names can go with it (asked in the next step).</p></div>'
     + '<div class="foot"><div class="row"><div class="selsum" style="margin:0;flex:1"><b>3 selected</b> · 4.8 GB · 6 files (3 recordings with their notes)</div>'
       '<span class="btn pri">Copy to…</span><span class="btn">Move to…</span><span class="btn">Download .tar</span><span class="btn dan">Delete…</span></div></div>'
     + '</div></div>')

# --------------------------------------------------------------------------- 03 the copy / move dialog
def dests(chosen='ssd'):
    ssd = DEV['ssd']
    return (
        f'<div class="dest{" on" if chosen == "ssd" else ""}"><span class="rad"></span><div class="m"><b>FIELD SSD</b><div>exFAT · 612 GB free · 599 GB after</div></div>{usage(ssd, 12.6)}</div>'
        f'<div class="dest"><span class="rad"></span><div class="m"><b>OLD ARCHIVE</b><div>ext4 · 1.21 TB free · lands in <span class="mono">rustflare/</span></div></div>{usage(DEV["old"], 12.6)}</div>'
        '<div class="dest dis"><span class="rad"></span><div class="m"><b>STICK 64</b><div>FAT32 holds no file over 4 GB: seq_221030.ser is 4.6 GB</div></div></div>'
        '<div class="dest dis"><span class="rad"></span><div class="m"><b>LAPTOP DISK</b><div>Read-only: nothing can be written to it</div></div></div>')


phone('03-copy-phone',
      top('Internal data · 6.4 GB free') + CAPJOB + crumbs('Places', 'Internal data', '2026-12-27')
      + '<div class="scrim"></div><div class="sheet" style="height:790px"><div class="sh"><h3>Copy 2 folders</h3><span class="x">✕</span></div><div class="sb">'
      + '<div class="seg"><span class="on">Copy</span><span>Move</span></div>'
      + '<div class="lbl">To</div>' + dests()
      + '<div class="lbl">With them</div>'
        '<div class="opt"><span class="cb on">✓</span><div class="m">Their stacks<div>6 stacks · 240 MB, from <span class="mono">stacks/2026-12-27</span></div></div></div>'
        '<div class="opt"><span class="cb on">✓</span><div class="m">The darks and flats their catalogs name<div>2 masters · 18 MB · always copied, never moved</div></div></div>'
      + '<div class="lbl">Checks</div><ul class="chk">'
        '<li><span><b>Room:</b> 12.6 GB needed, 612 GB free on FIELD SSD</span></li>'
        '<li><span><b>Lands in</b> FIELD SSD › skyctl › 2026-12-27, same names</span></li>'
        '<li class="info"><span>1 stack is already there and identical: skipped</span></li>'
        '<li><span>Each file is read back from FIELD SSD and compared</span></li></ul>'
      + '</div><div class="sf"><div class="note" style="margin-bottom:8px">27 files · about 8 min (copy and check) · runs on the box, you can close the page</div>'
        '<span class="btn pri" style="width:100%">Copy 2 folders · 12.6 GB</span></div></div>')

desk('03-move-desktop',
     top('Internal data · 6.4 GB free') + CAPJOB
     + '<div class="body"><div class="side"><h3>Places</h3>' + devcard('int', cap=True, mini=True, sel=True) + devcard('ssd', mini=True) + devcard('stick', mini=True) + devcard('old', mini=True) + '</div><div class="list"></div></div>'
     + '<div class="scrim"></div><div class="dlg"><div class="sh"><h3>Move 2 folders from Internal data</h3><span class="x">✕</span></div>'
     + '<div class="sb" style="display:grid;grid-template-columns:1fr 1fr;gap:18px">'
     + '<div><div class="seg"><span>Copy</span><span class="on">Move</span></div><div class="lbl">To</div>' + dests()
     + '<div class="lbl">With them</div>'
       '<div class="opt"><span class="cb on">✓</span><div class="m">Their stacks<div>6 stacks · 240 MB · moved with them</div></div></div>'
       '<div class="opt"><span class="cb on">✓</span><div class="m">The darks and flats their catalogs name<div>2 masters · 18 MB · copied: 5 other recordings on Internal data still use them</div></div></div></div>'
     + '<div><div class="lbl">What is moved</div><ul class="fl" style="font-size:13px">'
     + frow('jupiter_ASI462MC_c8-barlow2x', '8 recordings and notes, catalog', '6.2 GB')
     + frow('moon_ASI462MC_c8', '4 recordings and notes, catalog', '6.1 GB')
     + frow('6 stacks', 'stacks/2026-12-27 and their manifest entries', '240 MB')
     + '</ul><div class="lbl">Checks</div><ul class="chk">'
       '<li><span><b>Room:</b> 12.6 GB needed, 612 GB free on FIELD SSD (599 GB after)</span></li>'
       '<li><span><b>Lands in</b> FIELD SSD › skyctl › 2026-12-27 and stacks/2026-12-27, same names</span></li>'
       '<li><span><b>No recording now</b>, and none planned in the next 2 h</span></li>'
       '<li class="warn"><span><b>The originals are deleted</b> from Internal data one recording at a time, only after its copy is read back from FIELD SSD and matches. This frees 12.5 GB.</span></li>'
       '<li class="info"><span>Internal data is the capture drive: the next recording still goes there.</span></li></ul></div></div>'
     + '<div class="sf row"><span class="note" style="flex:1">27 files · about 8 min · each original goes as soon as its copy matches</span><span class="btn">Cancel</span><span class="btn pri">Move 2 folders · 12.6 GB</span></div></div>')

# --------------------------------------------------------------------------- 04 progress
PROG = [
    ('burst_213405_001 (.ser, .json)', '1.6 GB', 'checked ✓', 'ok'),
    ('burst_213912_002 (.ser, .json)', '1.6 GB', 'checked ✓', 'ok'),
    ('burst_214420_003 (.ser, .json)', '1.6 GB', 'checking 70 %', 'run'),
    ('burst_215031_004 (.ser, .json)', '1.2 GB', 'copying 35 %', 'run'),
    ('burst_215540_005 (.ser, .json)', '0.5 GB', 'waiting', ''),
    ('moon_ASI462MC_c8, 4 recordings', '6.1 GB', 'waiting', ''),
]
prows = ''.join(frow(n, z, '', state=s, scls=c) for n, z, s, c in PROG)
RUNJOB = jobline('Copying to FIELD SSD · 42 %', '5.3 of 12.6 GB · 4 of 27 files checked · 41 MB/s · about 4 min left', '<span class="badge run">Running</span>', 42)
phone('04-progress-phone',
      top('Internal data · 6.4 GB free') + RUNJOB + crumbs('Places', 'Copy to FIELD SSD')
      + '<div class="list"><div class="box run" style="margin:4px 0 8px"><div class="k"><span class="big">42 %</span><span class="badge run" style="margin-left:auto">Running</span></div>'
        '<div class="bar acc"><i style="width:42%"></i></div><p><b>5.3 of 12.6 GB</b> · 4 of 27 files checked · 41 MB/s · about 4 min left</p>'
        '<p>Each file is written, flushed, then read back from the drive and compared before the next one counts.</p></div>'
      + '<ul class="fl">' + prows + '</ul>'
      + '<p class="note" style="margin:8px 4px">This runs on the box: you can close this page or put the phone away. It pauses by itself if a recording starts.</p></div>'
      + '<div class="foot"><div class="row"><span class="btn grow">Back to the files</span><span class="btn dan grow">Stop copying…</span></div></div>')

desk('04-progress-desktop',
     top('Internal data · 6.4 GB free') + RUNJOB
     + '<div class="body"><div class="side"><h3>Places</h3>' + devcard('int', cap=True, mini=True) + devcard('ssd', mini=True, sel=True, extra_badges=[('run', 'Copying')]) + devcard('stick', mini=True) + devcard('old', mini=True)
     + '<p class="note">Eject FIELD SSD is greyed while the copy uses it.</p></div>'
     + '<div style="flex:1;display:flex;flex-direction:column;min-width:0">' + crumbs('Places', 'Copy to FIELD SSD')
     + '<div class="list"><ul class="fl">' + prows + '</ul>'
     + '<div class="box" style="margin-top:12px"><div class="k">Stop copying?</div><p>The <b>4 files already checked</b> stay on FIELD SSD. The file being copied is removed. '
       '<b>Nothing is deleted from Internal data.</b></p><div class="row" style="margin-top:6px"><span class="btn">Keep copying</span><span class="btn dan">Stop copying</span></div></div></div>'
     + '<div class="foot"><div class="row"><span class="note" style="flex:1">Started 10:15 · runs on the box · pauses for a recording</span><span class="btn dan">Stop copying…</span></div></div>'
     + '</div></div>')

# --------------------------------------------------------------------------- 05 done, with the check
DONEJOB = jobline('Copied and checked: 2 folders, 12.6 GB', 'FIELD SSD · 8 min 12 s · finished 10:23', '<span class="badge ok">Done</span>')
phone('05-done-phone',
      top('Internal data · 6.4 GB free') + DONEJOB + crumbs('Places', 'Copy to FIELD SSD')
      + '<div class="list"><div class="box ok" style="margin:6px 0 10px"><div class="k"><span>Copied and checked</span><span class="badge ok" style="margin-left:auto">Done</span></div>'
        '<p><b>27 files · 12.6 GB</b> in 8 min 12 s</p></div>'
      + '<ul class="chk"><li><span><b>Every file was read back</b> from FIELD SSD and matched (size and checksum)</span></li>'
        '<li><span><b>On FIELD SSD</b> in skyctl › 2026-12-27, with 6 stacks and 2 darks and flats</span></li>'
        '<li class="info"><span>1 stack was already there and identical: skipped</span></li>'
        '<li><span><b>Internal data</b> is unchanged: nothing was deleted</span></li>'
        '<li class="info"><span>A record with every checksum is on FIELD SSD: <span class="mono">skyctl/logs/transfers/2026-12-28_101503.json</span></span></li></ul>'
      + '</div><div class="foot"><span class="btn pri" style="width:100%">Eject FIELD SSD</span>'
        '<div class="row" style="margin-top:8px"><span class="btn grow">Show on FIELD SSD</span><span class="btn grow">Close</span></div></div>')

desk('05-done-desktop',
     top('Internal data · 18.9 GB free') + jobline('Moved and checked: 2 folders, 12.6 GB', 'FIELD SSD · 8 min 31 s · originals deleted after their check · 12.5 GB freed on Internal data', '<span class="badge ok">Done</span>')
     + '<div class="body"><div class="side"><h3>Places</h3>' + devcard('int', cap=True, mini=True, override=dict(free=18.9)) + devcard('ssd', mini=True, sel=True, override=dict(free=599)) + devcard('stick', mini=True) + devcard('old', mini=True) + '</div>'
     + '<div style="flex:1;display:flex;flex-direction:column;min-width:0">' + crumbs('Places', 'Move to FIELD SSD')
     + '<div class="list" style="display:grid;grid-template-columns:1.1fr 1fr;gap:14px;padding-top:6px"><div>'
     + '<div class="box ok"><div class="k"><span>Moved and checked</span><span class="badge ok" style="margin-left:auto">Done</span></div>'
       '<p><b>27 files · 12.6 GB</b> in 8 min 31 s</p><p>Each recording was deleted from Internal data only after all its files were read back from FIELD SSD and matched.</p></div>'
     + '<ul class="chk" style="margin-top:10px"><li><span><b>27 of 27 files</b> matched (size and checksum)</span></li>'
       '<li><span><b>12 recordings and 6 stacks</b> deleted from Internal data: 12.5 GB freed</span></li>'
       '<li class="info"><span>The 2 darks and flats were copied and stay on Internal data too (other recordings use them)</span></li>'
       '<li class="info"><span>The stacker\'s list on both drives was updated: nothing will be stacked again</span></li></ul></div>'
     + '<div><div class="lbl">Now on FIELD SSD</div><ul class="fl">'
     + frow('jupiter_ASI462MC_c8-barlow2x', '2026-12-27 · 8 recordings · 6 stacks', '6.2 GB', dirn=True)
     + frow('moon_ASI462MC_c8', '2026-12-27 · 4 recordings', '6.1 GB', dirn=True)
     + '</ul><div class="row" style="margin-top:12px"><span class="btn pri">Eject FIELD SSD</span><span class="btn">Show on FIELD SSD</span><span class="btn">Close</span></div></div>'
     + '</div></div></div>')

# --------------------------------------------------------------------------- 06 errors
phone('06-unplugged-phone',
      top('Internal data · 6.4 GB free') + jobline('Paused: FIELD SSD was unplugged', '4 of 27 files copied and checked', '<span class="badge warn">Paused</span>', 42) + crumbs('Places', 'Copy to FIELD SSD')
      + '<div class="list"><div class="box warn" style="margin:6px 0 10px"><div class="k"><span>FIELD SSD was unplugged</span><span class="badge warn" style="margin-left:auto">Paused</span></div>'
        '<p><b>4 files</b> were copied and checked before it went: they are on it.</p>'
        '<p>The files that were not checked yet (burst_214420_003 and burst_215031_004) will be copied again from the start.</p>'
        '<p><b>Nothing was deleted from Internal data.</b></p></div>'
      + '<ul class="chk"><li class="info"><span>Plug FIELD SSD in again: the box knows it by its id <span class="mono">4F2A-91C3</span>, whatever name or port it gets.</span></li>'
        '<li class="warn"><span>A drive pulled without ejecting can come back <b>read-only</b>; the copy then waits and says so.</span></li></ul>'
      + devcard('ssd', gone=True, buttons=False, override=dict(kind='Not plugged in · last seen 10:19', folder='Waiting for id 4F2A-91C3'))
      + '</div><div class="foot"><span class="btn dis" style="width:100%">Resume</span><div class="why">Resume needs FIELD SSD plugged in.</div>'
        '<div class="row" style="margin-top:8px"><span class="btn dan grow">Stop and keep what was checked…</span></div></div>')

phone('06-recording-phone',
      top('Internal data · 6.1 GB free') + '<div class="recbar"><b>● Recording</b> burst 4 of 20 · Stop is on the main screen</div>'
      + jobline('Capture drive: Internal data', 'Writing 38 MB/s · 6.1 GB free', '<span class="badge run">Recording</span>')
      + crumbs('Places', 'Internal data', '2026-12-26')
      + '<div class="list"><ul class="fl">'
      + frow('sun_ha_ASI174MM_lunt60', '22 bursts · 22 stacks', '9.4 GB', sel=True, dirn=True)
      + frow('moon_ASI462MC_c8', '3 recordings', '2.0 GB', sel=False, dirn=True)
      + '</ul><div class="box" style="margin-top:12px"><div class="k">A copy that was running</div><p>A copy pauses by itself when a recording starts, and carries on when the recording and its stacking are done. Start is never held back by a copy.</p></div></div>'
      + '<div class="foot"><div class="selsum"><b>1 selected</b> · 9.4 GB · 44 files</div>'
        '<div class="row"><span class="btn dis grow">Copy to…</span><span class="btn dis grow">Move to…</span></div>'
        '<div class="why">Not while recording: a copy competes with the recorder for the drive and the USB bus.</div>'
        '<div class="row" style="margin-top:8px"><span class="btn grow">Download .tar</span><span class="btn dis grow">Delete…</span></div>'
        '<div class="why">Downloads are slowed while recording. Delete is off while recording, as today.</div></div>')


def card(cap, title, badge, ps, btns, cls='warn'):
    return (f'<div class="box {cls}"><div class="cap">{cap}</div><div class="k">{title}<span class="badge {badge[0]}" style="margin-left:auto">{badge[1]}</span></div>'
            + ''.join(f'<p>{p}</p>' for p in ps) + f'<div class="row">{btns}</div></div>')


desk('06-errors-desktop',
     top('States of a copy or a move: what the job line and the job page say') + '<div class="board">'
     + card('Unplug during the copy', 'FIELD SSD was unplugged', ('warn', 'Paused'),
            ['<b>4 of 27 files</b> are on it, checked. The unfinished file is copied again.', '<b>Nothing was deleted</b> from Internal data.', 'Plug it in again: found by its id 4F2A-91C3.'],
            '<span class="btn dis sm">Resume</span><span class="btn dan sm">Stop…</span>')
     + card('It came back read-only', 'FIELD SSD came back read-only', ('warn', 'Paused'),
            ['The drive was pulled without ejecting and its filesystem needs a check before anything is written to it.', 'Eject it, check it on a computer (or with Check and repair), and plug it in again.'],
            '<span class="btn sm">How to check it</span><span class="btn dan sm">Stop…</span>')
     + card('Full during the copy', 'FIELD SSD is full', ('bad', 'Paused'),
            ['It had room when the copy started; something else wrote <b>3.1 GB</b> to it since. 2.4 GB are still to copy.', 'Free some space on FIELD SSD and Resume, or stop and keep the 19 files checked.'],
            '<span class="btn sm">Open FIELD SSD</span><span class="btn sm">Resume</span>', 'bad')
     + card('A copy did not match', '1 file did not match', ('bad', 'Problem'),
            ['<b>burst_214420_003.ser</b> read back different, twice. The bad copy was removed; the original stays on Internal data.', 'The other 26 files matched. FIELD SSD may be failing: try another drive.'],
            '<span class="btn sm">Copy it again</span><span class="btn sm">Details</span>', 'bad')
     + card('A recording started', 'Paused for the recording', ('info', 'Paused'),
            ['The copy carries on by itself when the recording, its writing and its stacking are done.', '4 of 27 files are already on FIELD SSD, checked.'],
            '<span class="btn dan sm">Stop…</span>', 'run')
     + card('FAT32 destination', 'STICK 64 cannot take 1 file', ('warn', 'Not started'),
            ['FAT32 holds no file over 4 GB: <b>seq_221030.ser</b> is 4.6 GB. Nothing is split and nothing is left out without asking.', 'Choose an exFAT or ext4 drive, or copy without that recording.'],
            '<span class="btn sm">Leave it out</span><span class="btn sm">Choose another drive</span>')
     + card('After a restart or a power cut', 'The box restarted during a copy', ('warn', 'Interrupted'),
            ['<b>11 files</b> were checked before; they are checked again before anything else happens.', 'The file that was being written is copied again. Nothing was deleted.'],
            '<span class="btn pri sm">Resume</span><span class="btn dan sm">Stop…</span>')
     + card('Not enough room (before it starts)', 'Not enough room on STICK 64', ('bad', 'Not started'),
            ['Needs <b>62.4 GB</b>, has 58.1 GB free. Nothing was copied.', 'Choose fewer items or another drive. The check counts the drive\'s cluster size and a small margin.'],
            '<span class="btn sm">Choose another drive</span>', 'bad')
     + '</div>')

# --------------------------------------------------------------------------- 07 the capture drive
phone('07-capture-phone',
      top('5 places · 1.88 TB free in all') + CAPJOB + crumbs('Places')
      + '<div class="scrim"></div><div class="sheet" style="height:700px"><div class="sh"><h3>Record to FIELD SSD</h3><span class="x">✕</span></div><div class="sb">'
      + devcard('ssd', buttons=False)
      + '<div class="lbl">From the next recording</div><ul class="chk">'
        '<li><span>New recordings, stacks and logs go to <b>FIELD SSD › skyctl</b> (the folder it already has)</span></li>'
        '<li><span><b>exFAT</b>: no 4 GB limit · <b>USB 3</b>: fast enough for big bursts</span></li>'
        '<li><span>Writable: checked just now</span></li>'
        '<li class="info"><span>What is on Internal data stays there; it is still in Places</span></li></ul>'
      + '<div class="lbl">Darks and flats</div>'
        '<div class="opt"><span class="cb on">✓</span><div class="m">Copy the darks and flats library to FIELD SSD<div>14 masters · 210 MB on Internal data. Without them, the next stacks have no dark or flat until you take new ones.</div></div></div>'
      + '</div><div class="sf"><span class="btn pri" style="width:100%">Record to FIELD SSD</span><div class="note" style="margin-top:6px">The drive changes between recordings only; during one this button is greyed with that reason.</div></div></div>')

desk('07-capture-desktop',
     top('5 places · 1.88 TB free in all') + CAPJOB
     + '<div class="body"><div class="side"><h3>Places</h3>' + devcard('int', cap=True, mini=True) + devcard('ssd', mini=True) + devcard('stick', mini=True) + devcard('old', mini=True, sel=True) + '</div><div class="list"></div></div>'
     + '<div class="scrim"></div><div class="dlg" style="width:640px"><div class="sh"><h3>Record to OLD ARCHIVE</h3><span class="x">✕</span></div><div class="sb">'
     + devcard('old', buttons=False)
     + '<div class="lbl">From the next recording</div><ul class="chk">'
       '<li><span>Recordings go to <b>OLD ARCHIVE › rustflare</b>: this drive already has that folder from before the rename, so it keeps using it. Nothing is renamed or moved, and no second folder is made.</span></li>'
       '<li><span><b>ext4</b>: no 4 GB limit · <b>USB 3</b></span></li>'
       '<li class="warn"><span><b>ext4 is not read by Windows or a Mac</b> without extra software: to take files to a laptop, copy them to an exFAT drive here first, or download them.</span></li>'
       '<li><span>The box finds it again by its id <span class="mono">a91f…03bd</span>, whatever name it is mounted under</span></li></ul>'
     + '<div class="lbl">Darks and flats</div>'
       '<div class="opt"><span class="cb on">✓</span><div class="m">Copy the darks and flats library to OLD ARCHIVE<div>14 masters · 210 MB · 3 are already there and identical: skipped</div></div></div>'
     + '</div><div class="sf row"><span class="note" style="flex:1">Also in Settings › Storage (the same sheet).</span><span class="btn">Cancel</span><span class="btn pri">Record to OLD ARCHIVE</span></div></div>')

# --------------------------------------------------------------------------- 08 eject
phone('08-eject-phone',
      top('5 places · 1.88 TB free in all') + CAPJOB + crumbs('Places')
      + '<div class="list" style="display:flex;flex-direction:column;gap:7px;padding-top:2px">' + devcard('int', cap=True) + '</div>'
      + '<div class="scrim"></div><div class="sheet"><div class="sh"><h3>Eject FIELD SSD?</h3><span class="x">✕</span></div><div class="sb">'
      + devcard('ssd', buttons=False)
      + '<ul class="chk" style="margin-top:8px"><li><span>Nothing is using it: no copy, no download, not the capture drive</span></li>'
        '<li><span>What is still in memory is written, then it is unmounted and the port is switched off</span></li>'
        '<li class="info"><span>Unplug it when it says <b>Safe to unplug</b></span></li></ul>'
      + '</div><div class="sf"><span class="btn pri" style="width:100%">Eject FIELD SSD</span></div></div>')

desk('08-eject-desktop',
     top('4 places · 1.27 TB free in all') + jobline('FIELD SSD: safe to unplug', 'Ejected 10:25 · written and unmounted, the port is off', '<span class="badge ok">Ejected</span>')
     + '<div class="body"><div class="side"><h3>Places</h3>' + devcard('int', cap=True, mini=True) + devcard('ssd', mini=True, gone=True, extra_badges=[('ok', 'Ejected')], override=dict(free=599)) + devcard('stick', mini=True) + devcard('old', mini=True) + devcard('ro', mini=True) + '</div>'
     + '<div class="list" style="padding:8px 14px">' + crumbs('Places') + '<div style="display:grid;grid-template-columns:1fr 1fr;gap:8px">'
     + devcard('int', cap=True)
     + '<div class="devc gone"><div class="h">' + DRIVE + '<b>FIELD SSD</b><span class="badges"><span class="badge ok">Safe to unplug</span></span></div>'
       '<div class="k">Ejected 10:25 · id 4F2A-91C3</div><div class="f">Plug it in again to use it; it is found by its id.</div></div>'
     + devcard('stick')
     + '<div class="box"><div class="k">Ejecting the capture drive</div><p>Allowed between recordings. Until it is plugged in again or another place is chosen, Start says <b>Drive not available</b> with the reason.</p>'
       '<p>Eject is greyed, with the reason under it, while a recording, a copy, a download or the stacker uses the drive.</p></div>'
     + devcard('old') + devcard('ro') + '</div></div></div>')

print('written')
