#!/usr/bin/env python3
"""Mockups of D7, Refocus during a recording (2026-12-27). Reuses the helpers of ../src/gen.py. Not product code."""
import os, sys, io, contextlib
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', 'src'))
with contextlib.redirect_stdout(io.StringIO()):
    import gen as g

CSS = '''<style>
.nxt{border:1.5px solid var(--line);border-radius:9px;padding:8px 10px;background:var(--surface);margin:6px 0;display:flex;gap:10px;align-items:center}
.nxt .tx{flex:1;min-width:0}.nxt .k{font:700 12px/1 system-ui;letter-spacing:.06em;text-transform:uppercase;color:var(--faint)}
.nxt .big{font:700 18px/1.25 system-ui;font-variant-numeric:tabular-nums}.nxt .sub{font-size:13px;color:var(--muted);line-height:1.3}
.nxt.run{border-color:var(--accent)}.nxt.warn{border-color:var(--warn)}.nxt.hold{border-style:dashed}
.nxt{min-height:84px;box-sizing:border-box}.nxt.quiet{border-color:var(--line-soft);background:none;align-items:center}.nxt.quiet .sub{font-size:14px}
.nxt .btn{height:40px;font-size:14px;flex:none}
.sheet .lbl{display:block;margin:8px 0 4px;font-size:13.5px;color:var(--muted)}
.sheet .seg span{height:42px}
.dis-row{border:1.5px dashed var(--line);border-radius:8px;padding:6px 9px;color:var(--disabled);font-size:13px;margin-top:6px}
.jr{border:1px solid var(--line-soft);border-radius:8px;padding:6px 10px;font-size:13.5px;color:var(--muted);display:flex;gap:10px}
.jr time{color:var(--faint);font-variant-numeric:tabular-nums;flex:none}.jr b{color:var(--fg)}
.sb{width:390px;border:1px solid var(--line);border-radius:6px;overflow:hidden}
.sb .sbar{border-top:0}
.cap2{font:700 12px/1.3 system-ui;color:var(--faint);margin:10px 0 3px;letter-spacing:.04em;text-transform:uppercase}
</style>'''

def page(name, body):
    open(os.path.join(HERE, name), 'w').write(
        f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{name}</title><link rel="stylesheet" href="../src/mock.css"><link rel="stylesheet" href="../src/focus.css">{CSS}</head><body><div class="board">{body}</div></body></html>\n')

def setup(val):
    return ('<div class="setup"><h3>Setup</h3>'
     '<div class="row"><div class="t"><div class="k">Autofocus</div><div class="v">Find ±400 then ±100 · Refocus ±60</div></div><span class="ch">›</span></div>'
     f'<div class="row new"><div class="t"><div class="k">Refocus during a recording</div><div class="v">{val}</div></div><span class="ch">›</span></div>'
     '<div class="row"><div class="t"><div class="k">Saved position</div><div class="v">Lunt 60 ×3: 4282 (Dec 26)</div></div><span class="ch">›</span></div>'
     '<div class="row"><div class="t"><div class="k">Focuser</div><div class="v">ZWO EAF · max 8000 · backlash 0</div></div><span class="ch">›</span></div></div>')

def nxt(cls, k, big, sub, btn=''):
    return f'<div class="nxt {cls}"><div class="tx"><div class="k">{k}</div><div class="big">{big}</div><div class="sub">{sub}</div></div>{btn}</div>'

def quiet(text): return '<div class="nxt quiet"><div class="tx"><div class="sub">' + text + '</div></div></div>'
def idle(text): return g.fhead(4282, '<span class="badge ok">in focus 15:04</span>') + g.PAD + quiet(text) + g.afbtns('refocus')
IDLE = idle('Refocus during a recording: off')
SHEET_HEAD = '<div class="scrim"></div><div class="sheet"><div class="sh"><b>Refocus during a recording</b><span class="btn">Done</span></div>'
def sw(on):
    t = 'on' if on else 'off'
    return (f'<div class="sw"><div class="tx"><b>Refocus while I record</b><small>Pauses the recording between two bursts, refocuses, goes on. Not while tracking or guiding has lost the target.</small></div><span class="swt {t}"></span></div>')

# ---- sheet variants
s_off = SHEET_HEAD + sw(False) + '<div class="dis-row">Trigger and timing apply once this is on.</div></div>'
s_int = (SHEET_HEAD + sw(True) + '<span class="lbl">When</span><div class="seg"><span class="on">Every N minutes</span><span>When the picture gets softer</span></div>'
         '<span class="lbl">Every</span><div class="seg"><span>30 min</span><span class="on">60 min</span><span>90 min</span><span>120 min</span></div>'
         '<p class="hintbox">Between bursts, never inside one. The timer starts when the recording starts and again after each refocus and each meridian flip. Next: 16:04.</p></div>')
s_soft = (SHEET_HEAD + sw(True) + '<span class="lbl">When</span><div class="seg"><span>Every N minutes</span><span class="on">When the picture gets softer</span></div>'
          '<span class="lbl">Softer than the last focus by</span><div class="seg"><span>10 %</span><span class="on">15 %</span><span>25 %</span></div>'
          '<p class="hintbox">Watches the sharpness of each burst’s stack against the value right after the last focus. It acts only when several bursts in a row are softer, never on one.</p></div>')

a = g.phone('A · Setup row, closed (off by default)', 'A fourth row in Focus › Setup. The space between the pad and the buttons is always there (the screen does not move): with no recording it holds one quiet line, and the “Next refocus” box takes its place while one runs.',
            IDLE + setup('Off'))
b = g.phone('B · Row opened: off', 'The row opens the same sheet as Autofocus. Off, the rest is dashed with its reason (greyed, never hidden).', IDLE + setup('Off'), over=s_off)
c = g.phone('C · Row opened: every N minutes (the default trigger)', 'Interval 30 / 60 / 90 / 120, default 60.', idle('Every 60 min, from the next recording') + setup('Every 60 min'), over=s_int)
d = g.phone('D · Row opened: when the picture gets softer', 'Threshold 10 / 15 / 25 %, default 15 %. Sustained drop only.', idle('When the picture gets softer by 15 %, from the next recording') + setup('Softer by 15 %'), over=s_soft)
page('d7-01-phone-setup.html', a + b + c + d)

REC = ('12 of 30 bursts', 'Burst 60 s · next in 2 min')
def rec_panel(block): return g.fhead(4282, '<span class="badge ok">in focus 15:04</span>') + g.PAD + block + g.afbtns('refocus') + setup('Every 60 min')
r1 = g.phone('E · Recording, waiting: the “next refocus” line', 'Sits between the pad and the buttons on the Focus tab only while a recording runs. The buttons stay as they are.',
             rec_panel(nxt('', 'Next refocus', '16:04 · in 41 min', 'After the burst that is running; the recording pauses for about 2 min.')),
             rec=('Recording · 12 of 30', 'Burst 60 s every 5 min'), status='Recording · burst 12 of 30')
r2 = g.phone('F · Refocusing: the recording is paused, plan kept', 'The chip names it on every tab, the recording bar says paused and why. End still ends the recording.',
             g.fhead(4280, '<span class="badge run">focusing</span>') +
             '<div class="run"><div class="tt">Refocusing · point 4 of 7</div><div class="stages"><div>Recording paused · goes on after · 12 of 30 bursts<div class="bar"><i style="width:57%"></i></div></div></div>'
             '<div class="afbtns" style="margin-top:6px"><span class="btn danger">Stop refocus</span></div><p class="last">Stop puts the focuser back at <b>4282</b> and the recording goes on.</p></div>' + setup('Every 60 min'),
             chips='<span class="chip run"><span class="spin"></span><span class="t">Refocus · 4/7 · recording paused</span></span>',
             rec=('Paused for refocus', 'Goes on by itself · 12 of 30 bursts'), status='Refocusing between bursts, recording paused', scls='busy')
r3 = g.phone('G · Held back: the line says why and when it tries again', 'Low light, flat curve: nothing moved, retry in 10 min, not a full interval.',
             rec_panel(nxt('hold', 'Held back', 'Trying again 16:14', 'Light is low (the curve was flat). Nothing was moved; the focuser is at 4282.')),
             rec=('Recording · 13 of 30', 'Burst 60 s every 5 min'), status='Recording · burst 13 of 30')
r4 = g.phone('H · Not before a flip', 'Within the minutes before the expected meridian flip. The timer restarts after the flip.',
             rec_panel(nxt('hold', 'Waiting for the flip', 'Flip at about 16:20', 'Focus after the flip will do it. The 60 min timer restarts then.')),
             rec=('Recording · 14 of 30', 'Burst 60 s every 5 min'), status='Recording · burst 14 of 30')
r5 = g.phone('I · Stopped after two failures in a row', 'Off for this recording, said once, with the one action. A warning badge, not a blocking dialog.',
             rec_panel(nxt('warn', 'Stopped for this recording', 'No refocus after two failures', 'The last two did not find a clear peak. Check focus by hand; it starts again with the next recording.', '<span class="btn">Try now</span>')),
             rec=('Recording · 20 of 30', 'Burst 60 s every 5 min'), status='Refocus stopped for this recording', scls='warn')
r6 = g.phone('J · Softer trigger, watching', 'The line shows the threshold and the current reading, not a time.',
             rec_panel(nxt('', 'Next refocus', 'when softer by 15 %', 'Now 4 % softer than after the last focus (15:04). Needs 3 bursts in a row.')),
             rec=('Recording · 12 of 30', 'Burst 60 s every 5 min'), status='Recording · burst 12 of 30')
page('d7-02-phone-recording.html', r1 + r2 + r3 + r4 + r5 + r6)

def sb(m, c=''): return f'<div class="sb"><div class="sbar"><span class="m {c}">{m}</span><span class="v">v1.0.0</span></div></div>'
j = ('<div class="col"><p class="cap">K · Status-bar messages and journal entries (all keys, ADR 0053)<small>The status bar shows the latest; the journal (More › Log) keeps all, with the event autofocus_end carrying the numbers.</small></p><div class="variants">'
 '<div class="cap2">Status bar</div>' + sb('Refocusing between bursts, recording paused', 'busy') + sb('Refocus moved 4277 → 4282, recording goes on') + sb('Refocus kept 4282, recording goes on') +
 sb('Refocus held back: light is low, trying again at 16:14', 'warn') + sb('Refocus stopped for this recording after two failures', 'warn') +
 '<div class="cap2">Journal</div>'
 '<div class="jr"><time>15:04</time><span><b>Refocus</b> moved 4277 → 4282 (+5). Score 1.14, was 1.09. Recording paused 2 min 10 s.</span></div>'
 '<div class="jr"><time>16:04</time><span><b>Refocus</b> kept 4282. The new place was not better (1.10 against 1.12); went back.</span></div>'
 '<div class="jr"><time>16:04</time><span><b>Refocus held back</b>: light is low. Trying again at 16:14.</span></div>'
 '<div class="jr"><time>16:14</time><span><b>Refocus skipped</b>: before the flip at about 16:20. Focus after the flip will do it.</span></div>'
 '<div class="jr"><time>17:01</time><span><b>Refocus skipped</b>: only 2 bursts remain.</span></div>'
 '<div class="jr"><time>17:10</time><span><b>Refocus stopped</b> for this recording after two failures (no clear peak). Focuser at 4282.</span></div>'
 '<div class="jr"><time>17:12</time><span><b>Refocus not run</b>: tracking is lost.</span></div>'
 '</div></div>')
page('d7-03-messages.html', j)

dp = (g.fhead(4282, '<span class="badge ok">in focus 15:04</span>') + g.PAD +
      nxt('', 'Next refocus', '16:04 · in 41 min', 'After the burst that is running; the recording pauses for about 2 min. Last: 15:04, +5 steps, kept.') +
      g.afbtns('refocus') + setup('Every 60 min'))
page('d7-04-desktop.html', g.desk('L · Desktop, Focus tab during a recording: the same line and the same Setup row (the sheet opens as on the phone)', dp, status='Recording · burst 12 of 30'))
