# Sequencer settings and the plan, in the approved deep-sky language (2026-12-23). Static mockups, not product code.
# Reuses the CSS, icons and helpers of the approved visual mockups (../visual/lib.py). Run: python3 gen.py
import os, sys, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
VIS = os.environ.get('SKYCTL_VISUAL') or os.path.join(HERE, '..', 'visual')  # the approved 2026-12-22 mockups (on main)
sys.path.insert(0, VIS)
import lib
from lib import ic, badge, num, fl, picture, rail, nightband, rig_svg, rig_refractor, walk, series, page as _page

# ---------------------------------------------------------------- extensions (no new tokens: the approved ones only)
lib.EXT_CSS += r"""
/* ---- 2026-12-23 sequencer mockups: only layouts of existing parts ---- */
.dev.ipadp2{width:820px;height:1180px;border-radius:20px}
.step{border-style:solid;border-color:var(--line-soft);background:var(--surface);cursor:pointer;color:var(--muted)}
.step.sel{border-color:var(--accent);background:#211814}
body.red .step.sel{background:var(--raised)}
.tgt{cursor:pointer}
.tgt.off{opacity:.55}
.blk{grid-template-columns:44px 1fr 120px 70px}.blk .n{white-space:nowrap}
.blk .goal{font-size:11.5px;color:var(--faint)}
.wsbar{display:flex;align-items:center;gap:8px;padding:6px 8px 0;min-width:0;white-space:nowrap}
.wsbar .quiet{color:var(--faint);font-size:12.5px}
.insp .bd{gap:8px}
.ihead{display:flex;align-items:center;gap:8px;min-width:0}
.ihead b{font-size:15.5px;white-space:nowrap}
.ihead .why{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.ihead .sp,.btnrow .sp{flex:1}
.brow{display:grid;grid-template-columns:42px 1fr auto;gap:8px;align-items:center;min-height:36px;padding:0 8px;border:1px solid var(--line-soft);border-radius:8px;font-size:13px;cursor:pointer;background:var(--bg)}
.brow.sel{border-color:var(--accent);background:#211814}
body.red .brow.sel{background:var(--raised)}
.brow .t{color:var(--faint);font-size:12px;white-space:nowrap}
.bed{border:1px solid var(--line-soft);border-radius:8px;padding:8px;display:flex;flex-direction:column;gap:6px;background:var(--surface)}
.bed .r3{display:grid;grid-template-columns:1fr 1fr 1fr;gap:8px}
.bed .r2{display:grid;grid-template-columns:1fr 1fr;gap:8px}
.r2{display:grid;grid-template-columns:1fr 1fr;gap:8px}
.r3{display:grid;grid-template-columns:1fr 1fr 1fr;gap:8px}
.inp.lock{border-style:dashed;color:var(--disabled-fg);background:transparent}
.sw.dis{color:var(--disabled-fg)}.sw.dis .tr{border-style:dashed;background:transparent}
.rule{display:grid;grid-template-columns:84px 1fr;gap:2px 8px;align-items:center;padding:1px 0;border-bottom:1px solid var(--line-soft);font-size:13px}
.rule:last-of-type{border-bottom:0}
.rule>span:first-child{color:var(--faint);font-size:12px;font-weight:700;letter-spacing:.03em;text-transform:uppercase;align-self:start;padding-top:11px}
.rule .ln{display:flex;align-items:center;gap:7px;flex-wrap:nowrap;white-space:nowrap;min-height:var(--ctl)}
.rule .ln .inp{width:50px;justify-content:flex-end}.rule .ln .inp.sel{width:auto}
.rule .why{grid-column:2}
.mini{width:60px;justify-content:flex-end}
.menu2{position:absolute;z-index:8;background:#1d1917;border:1px solid var(--line);border-radius:10px;box-shadow:var(--shadow);padding:4px;display:flex;flex-direction:column;min-width:210px}
body.red .menu2{background:var(--surface)}
.menu2 a{display:flex;align-items:center;gap:8px;min-height:40px;padding:0 12px;border-radius:7px;color:var(--fg);text-decoration:none;font-size:13.5px}
.menu2 a.dang{color:var(--bad)}
.menu2 a:hover,.menu2 a.on{background:var(--raised)}
.menu2 .sepm{height:1px;background:var(--line-soft);margin:4px 0}
.gap{position:absolute;top:8px;height:22px;box-sizing:border-box;border:1px dashed var(--muted);border-radius:5px;color:var(--muted);font-size:10.5px;line-height:20px;text-align:center;white-space:nowrap;overflow:hidden}
.ofs{width:100%;border-collapse:collapse;font-size:13px}
.ofs td,.ofs th{padding:4px 4px;border-bottom:1px solid var(--line-soft);text-align:left;white-space:nowrap}
.ofs th{font-size:11.5px;color:var(--faint);font-weight:600}
.ofs td.n{text-align:right;font-variant-numeric:tabular-nums}
.ofs .grp{color:var(--faint);font-size:12px}
.mk{display:inline-block;width:6px;height:6px;border-radius:50%;background:var(--info);vertical-align:2px;margin-right:4px}
.boardw{width:1180px;background:var(--bg);padding:18px 22px;display:flex;flex-direction:column;gap:12px}
.lay{display:grid;grid-template-columns:repeat(5,1fr);gap:10px}
.lay .spec{gap:6px}
.lay .spec h2{display:flex;gap:6px;align-items:center}
.lay .spec ul{margin:0;padding-left:16px;font-size:12.5px;color:var(--muted)}
.lay .spec li{margin:2px 0}
.maptbl{border-collapse:collapse;font-size:12.5px;width:100%}
.maptbl th,.maptbl td{border-bottom:1px solid var(--line-soft);padding:4px 8px;text-align:left;vertical-align:top}
.maptbl th{color:var(--faint);font-weight:600;font-size:11.5px;text-transform:uppercase;letter-spacing:.03em}
.maptbl td:first-child{color:var(--fg)}
.maptbl td{color:var(--muted)}
.maptbl tr.g td{color:var(--fg);font-weight:700;background:var(--surface);font-size:12px;letter-spacing:.03em;text-transform:uppercase}
.lv{display:inline-block;border:1px solid var(--line);border-radius:99px;padding:0 7px;font-size:11px;font-weight:700;white-space:nowrap}
.lv.l1{border-color:var(--accent);color:var(--accent)}
.lv.l2{color:var(--muted)}
.lv.l3{border-style:dotted;color:var(--faint)}
.toggle-new{position:fixed;right:170px;bottom:14px;z-index:50}
body.shownew .new{outline:2px dashed var(--accent);outline-offset:-2px}
body.red.shownew .new{outline-color:var(--fg)}
"""

NAV = [('index.html', 'Index'), ('01-settings-map.html', 'Where every setting lives'), ('02-plan-inspector.html', 'Plan: a target'),
       ('03-plan-order.html', 'Plan: add and order'), ('04-sequence-night.html', 'Sequence: the night'), ('05-target-advanced.html', 'Target: Advanced'),
       ('06-all-night.html', 'All night'), ('07-start-end.html', 'Start and End'), ('08-focus-offsets.html', 'Focus offsets'),
       ('09-start-the-night.html', 'Start the night, Check'), ('10-running-edit.html', 'Running: edit live'), ('11-run-states.html', 'Run states, resume'),
       ('12-ipad-portrait.html', 'iPad portrait'), ('13-phone.html', 'Phone')]

def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def write(name, title, body, notes):
    below = f'<section class="below"><h1>{title}</h1>{nav(name)}{notes}</section>'
    html = _page(title, body, below)
    html = html.replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is to be built</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, name), 'w').write(html)

def frames(*devs):
    out = ''
    for cap, d in devs:
        out += f'<div style="margin:0 0 22px"><p class="cap" style="margin:10px 22px 6px">{cap}</p>{d}</div>'
    return out

# ---------------------------------------------------------------- shell
RIG, SUB = 'Askar V80', 'ASI2600MM · AM5'
def topbar(now='18:31', now_h=18.52):
    return lib.topbar(now, now_h, clock_note='Dark 18:52 – 06:31 · Moon 99 %')

def runbar(state, kind, l1, l2, buttons, prog=None):
    return lib.runbar(state, kind, l1, l2, buttons, prog)

RB_READY = runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 04:40', '1 California Nebula, then 2 Rosette Nebula · ends with Park',
                  '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')
RB_RUN = runbar('Running', 'run', '1 California Nebula · Ha 85 of 120', 'Ends 04:40 · next: 2 Rosette Nebula at 23:40',
                '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', prog=71)

def stat(msg='Nothing needs you.', cls='ok'):
    return lib.statbar(msg, cls)

def device(kind, railon, toolbar, main, run, st, top=None, pip=None):
    top = top or topbar()
    tb = f'<div class="wsbar">{toolbar}</div>' if toolbar else ''
    rows = 'auto 1fr' if toolbar else '1fr'
    touch = ' touch'
    return (f'<div class="dev {kind}{touch}">{top}<div class="app">{rail(railon, pip)}<div class="wsp" style="grid-template-rows:{rows};position:relative">{tb}{main}</div></div>{run}{st}</div>')

def card(title, body, b=None, cls='', menu=True, scroll=False):
    bb = badge(*b) if b else ''
    m = '<span class="menu">&#8943;</span>' if menu else ''
    return f'<section class="card {cls}"><header><h3>{title}</h3>{bb}{m}</header><div class="bd{" scroll" if scroll else ""}">{body}</div></section>'

def sw(label, on=False, dis=False, new=False):
    return f'<div class="sw{" on" if on else ""}{" dis" if dis else ""}{" new" if new else ""}"><span class="tr"></span>{label}</div>'

def inp(v, sel=False, lock=False, w=None, cls=''):
    st = f' style="width:{w}"' if w else ''
    return f'<span class="inp{" sel" if sel else ""}{" lock" if lock else ""} {cls}"{st}>{v}</span>'

def field(label, v, sel=False, lock=False, new=False):
    return f'<div class="field{" new" if new else ""}">{label}{inp(v, sel, lock)}</div>'

# ---------------------------------------------------------------- tonight's plan (fictitious times after 17:14, rig of 2026-12-22)
TG = {
  'cal': dict(n=1, name='California Nebula', id='NGC 1499', col='var(--c1)', when='18:55 to 23:30', start='As soon as possible', at=None, end='At the next start',
              blocks=[('Ha', 120, 120)], done={'Ha': 85}, goal={'Ha': (10, '1 h 30')}, window=(0.06, 0.44), now=0.34),
  'ros': dict(n=2, name='Rosette Nebula', id='NGC 2244', col='var(--c2)', when='23:40 to 04:40', start='At a time', at=('At', '23:40'), end='When done',
              blocks=[('S', 45, 180), ('O', 45, 180)], done={'S': 0, 'O': 0}, goal={'S': (6, '0 min'), 'O': (6, '0 min')}, window=(0.46, 0.86), now=0.34),
}

def X(t):  # 18:00 .. 06:30
    t = t + 24 if t < 12 else t
    return (t - 18) / 12.5 * 100

def strip(now=None, h=58, events=True, wait=False, third=False, holding=None, gaps=(), calspan=(18.92, 23.5)):
    bars = (f'<i style="left:{X(calspan[0]):.1f}%;width:{X(calspan[1])-X(calspan[0]):.1f}%;background:var(--c1)">1 California</i>'
            f'<i style="left:{X(23.67):.1f}%;width:{X(4.67)-X(23.67):.1f}%;background:var(--c2)">2 Rosette</i>')
    if third:
        bars += f'<i style="left:{X(4.75):.1f}%;width:{X(6.3)-X(4.75):.1f}%;background:var(--c3)">3</i>'
    ev = ''
    if events:
        ev += ''.join(f'<span title="autofocus" style="position:absolute;top:30px;left:{X(t):.1f}%;width:2px;height:6px;background:var(--info)"></span>' for t in (18.9, 19.95, 20.95, 21.95, 23.7, 0.75, 1.75, 2.75, 3.75))
        ev += ''.join(f'<span title="re-centre" style="position:absolute;top:31px;left:{X(t):.1f}%;width:4px;height:4px;border-radius:50%;background:var(--faint)"></span>' for t in [19.45 + .5 * k for k in range(8)] + [0.2 + .5 * k for k in range(9)])
    w = f'<span style="position:absolute;top:2px;left:{X(23.75):.1f}%;color:var(--warn);font-size:10px">&#9650;</span>' if wait else ''
    hold = f'<span style="position:absolute;top:8px;height:24px;left:{X(holding[0]):.1f}%;width:{X(holding[1])-X(holding[0]):.1f}%;background:repeating-linear-gradient(135deg,transparent 0 3px,rgba(255,208,77,.45) 3px 6px)"></span>' if holding else ''
    nw = f'<div class="now" style="left:{X(now):.1f}%"></div>' if now else ''
    hold += ''.join(f'<span class="gap" style="left:{X(a):.1f}%;width:{X(b)-X(a):.1f}%">{why}</span>' for a, b, why in gaps)
    return (f'<div class="night" style="height:{h}px"><div class="bars">{bars}</div>{ev}{w}{hold}'
            f'<div class="flip" style="left:{X(22.68):.1f}%"></div><div class="flip" style="left:{X(1.2):.1f}%"></div>{nw}'
            f'<span class="lab" style="left:4px">18:00</span><span class="lab" style="left:{X(0):.1f}%">00:00</span><span class="lab" style="right:4px">06:30</span>'
            '<div class="moon" style="background:linear-gradient(90deg,transparent,rgba(255,255,255,.35) 8%,rgba(255,255,255,.35) 92%,transparent)"></div></div>')

def alt_curve(col, window, now=None, h=60, limit=0.3, moon=None):
    W = 300
    def y(v): return h - 6 - (h - 14) * v
    pk = (window[0] + window[1]) / 2
    pts = ' '.join(f'{x*W:.0f},{y(max(0, math.cos((x - pk) * 2.6)) * .92):.0f}' for x in [i / 50 for i in range(51)])
    mn = f'<polyline points="{" ".join(f"{x*W:.0f},{y(max(0, math.cos((x - moon) * 2.4)) * .7):.0f}" for x in [i/50 for i in range(51)])}" fill="none" stroke="var(--faint)" stroke-width="1" stroke-dasharray="2 3"/>' if moon is not None else ''
    nw = f'<line x1="{now*W:.0f}" x2="{now*W:.0f}" y1="0" y2="{h}" stroke="var(--fg)" stroke-width="1.5"/>' if now is not None else ''
    return (f'<div class="curve" style="height:{h}px"><svg viewBox="0 0 {W} {h}" preserveAspectRatio="none">'
            f'<rect x="{window[0]*W:.0f}" y="0" width="{(window[1]-window[0])*W:.0f}" height="{h}" fill="{col}" opacity=".16"/>'
            f'<line x1="0" x2="{W}" y1="{y(limit):.0f}" y2="{y(limit):.0f}" stroke="var(--faint)" stroke-dasharray="3 4"/>{mn}'
            f'<polyline points="{pts}" fill="none" stroke="{col}" stroke-width="2.2"/>{nw}'
            f'<text x="4" y="{h-3}" font-size="10" fill="var(--faint)" font-family="system-ui">18:00</text><text x="{W-4}" y="{h-3}" font-size="10" fill="var(--faint)" text-anchor="end" font-family="system-ui">06:30</text>'
            f'<text x="{W-4}" y="{y(limit)-3:.0f}" font-size="10" fill="var(--faint)" text-anchor="end" font-family="system-ui">30&deg;</text></svg></div>')

def hm(s):
    m = int(round(s / 60)); return f'{m//60} h {m%60:02d}' if m >= 60 else f'{m} min'

# ---------------------------------------------------------------- the Night document (Sequence main area)
def tgt_card(k, sel=False, state='idle', selblk=None, warn=None):
    t = TG[k]
    st = {'idle': ('', 'Planned'), 'run': ('run', 'Now'), 'wait': ('', 'Planned'), 'done': ('ok', 'Done')}[state]
    rows = ''
    for f, n, s in t['blocks']:
        d = n if state == 'done' else (t['done'][f] if state == 'run' else 0)
        if state == 'run' and k == 'ros': d = {'S': 45, 'O': 23}[f]
        g = t['goal'].get(f)
        gl = f'<span class="goal">goal {g[0]} h</span>' if g else '<span class="goal">no goal</span>'
        pr = f'<span class="prog"><i style="width:{d/n*100:.0f}%"></i></span>'
        sb = ' style="outline:1px solid var(--accent);border-radius:6px"' if selblk == f else ''
        rows += f'<div class="blk"{sb}><span>{fl(f)}</span>{pr}<span class="n">{d} of {n} &#183; {s} s</span><span class="n">{gl}</span></div>'
    w = f'<div class="warnline" style="padding-left:32px">{warn}</div>' if warn else ''
    return (f'<div class="tgt{" sel" if sel else ""}"><div class="hd">{num(t["n"])}<b>{t["name"]}</b><span class="why">{t["id"]}</span>'
            f'<span class="when">{badge(st[1], st[0])} {t["when"]}</span></div>{rows}{w}</div>')

START_LINE = '<div class="step{sel}"><b>Start</b>cool to &minus;10 &deg;C &#183; wait for dark (Sun 12&deg; down, 18:55)</div>'
END_LINE = '<div class="step{sel}"><b>End</b>at 06:31 or when done &#183; park &#183; cooler off</div>'
ALL_LINE = ('<div class="step{sel}" style="align-items:flex-start;padding:8px 12px"><b>All night</b><span>guide with the ASI462MM &#183; dither every 3 &#183; autofocus every 60 min and at 1 &deg;C &#183; '
            're-centre every 30 min beyond 1&prime; &#183; clouds: hold and alert &#183; flip 5 min after &#183; if a step fails: skip to End</span></div>')

def night_doc(sel='ros', state='idle', selblk=None, strip_now=None, warn=True, hold=None):
    s = lambda k: ' sel' if sel == k else ''
    st1 = {'run': 'run', 'late': 'done'}.get(state, 'idle')
    st2 = 'run' if state == 'late' else 'idle'
    w2 = 'The Moon is closer than 40&deg; until 00:20: the target waits 40 min. <button class="link">Show</button>' if warn else None
    body = (strip(strip_now, holding=hold) + START_LINE.format(sel=s('start')) + tgt_card('cal', sel == 'cal', st1, selblk if sel == 'cal' else None)
            + tgt_card('ros', sel == 'ros', st2, selblk if sel == 'ros' else None, w2)
            + '<button class="ghost" style="justify-content:flex-start;border-style:solid;color:var(--muted)">+ Add to the night</button>'
            + END_LINE.format(sel=s('end')) + ALL_LINE.format(sel=s('all')))
    return (f'<section class="card grow"><header><h3>Night</h3><span class="why">2 targets &#183; 8 h 30 of light &#183; 210 frames</span><span class="menu">&#8943;</span></header>'
            f'<div class="bd scroll" style="gap:8px">{body}</div></section>')

def seq_toolbar(warn=1, running=False):
    w = f'<button class="ghost" style="color:var(--warn)">&#9650; {warn} warning</button>' if warn else '<button class="ghost">&#10003; Check</button>'
    return ('<span class="inp sel" style="font-weight:700">Plan: California and Rosette</span><button class="ghost">Undo</button><button class="ghost" disabled>Redo</button>'
            + w + '<span class="sp" style="flex:1"></span><span class="quiet">saved on the box, revision 7</span>')

# ---------------------------------------------------------------- the Inspector: one editor, hosted by Sequence (column) and Plan (rail tab)
def block_rows(t, selblk, running=False):
    out = ''
    for f, n, s in t['blocks']:
        d = t['done'][f] if running else 0
        tot = hm(n * s)
        out += f'<div class="brow{" sel" if f == selblk else ""}"><span>{fl(f)}</span><span>{n} &#215; {s} s</span><span class="t">{tot}{f" &#183; {d} done" if running else ""}</span></div>'
    return out + '<button class="ghost" style="align-self:flex-start;min-height:30px">+ Filter</button>'

def block_editor(t, f, running=False):
    n, s = [(b[1], b[2]) for b in t['blocks'] if b[0] == f][0]
    g = t['goal'].get(f)
    if running:
        r3 = (f'<div class="r3">{field("Seconds", s, lock=True)}{field("Frames", n)}{field("Gain", 100, lock=True)}</div>'
              '<div class="why">Seconds and gain are in use by frame 86: change them on a filter that has not started.</div>')
    else:
        r3 = f'<div class="r3">{field("Seconds", s)}{field("Frames", n)}{field("Gain", 100)}</div>'
    tonight = hm(n * s)
    goal = (f'<div class="r2" style="align-items:end">{field("Goal across nights (h)", g[0], new=True)}'
            f'<div class="why" style="padding-bottom:6px">{g[1]} kept so far<br>tonight adds {tonight}</div></div>')
    return f'<div class="bed"><div style="display:flex;align-items:center;gap:6px;font-size:12.5px;color:var(--faint)">{fl(f)} this filter</div>{r3}{goal}</div>'

def target_adv(t, k, open_=False, f=None):
    s = ('above 30&deg; &#183; Moon &ge; 40&deg; &#183; centre &#183; angle 90&deg; &#183; bin 1' if k == 'cal'
         else 'above 30&deg; &#183; Moon &ge; 40&deg; &#183; centre &#183; camera angle &#183; bin 1')
    f = f or t['blocks'][0][0]
    body = ''
    if open_:
        body = ('<div style="display:flex;flex-direction:column;gap:8px;margin-top:6px">'
                f'<div class="r3">{field("Lowest (&deg;)", "30")}{field("Moon at least (&deg;)", "40")}{field("Moon at most lit", "&mdash; %", new=True)}</div>'
                f'{sw("Centre on the target after the Go to", True)}'
                f'<div class="r2">{field("Sky angle (CAA)", "90&deg;" if k == "cal" else "&mdash;")}{sw("Autofocus at the start")}</div>'
                f'<div class="r2">{field("Filters", "In turn", sel=True)}{field("Rounds", "1")}</div>'
                f'<div class="r2">{field(f"Offset of {lib.FNAME[f]}", "50 (camera)", new=True)}{field(f"Bin of {lib.FNAME[f]}", "1", sel=True, new=True)}</div>'
                f'<div class="field">If it fails</div><div class="r3 new">{field("Then", "Plan default", sel=True)}{field("Tries", "1")}{field("Wait between", "60 s")}</div>'
                f'{field("Note", "long side along the nebula")}'
                '</div>')
    return f'<details class="adv"{" open" if open_ else ""}><summary>Advanced <span>{s}</span></summary>{body}</details>'

def insp_target(k='ros', f=None, adv=False, running=False, host='seq', curve_h=56, warn=None):
    t = TG[k]
    f = f or t['blocks'][0][0]
    head = (f'<div class="ihead">{num(t["n"])}<b>{t["name"]}</b><span class="why">{t["id"]}</span><span class="sp"></span><span class="menu" style="color:var(--faint);width:32px;text-align:center">&#8943;</span></div>')
    curve = alt_curve(t['col'], t['window'], now=t['now'] if running else None, h=curve_h, moon=.62)
    pre = f'<div class="btnrow" style="gap:8px"><span class="field" style="flex-direction:row;align-items:center;gap:8px">Exposures {inp("Preset: " + ("Ha only" if k == "cal" else "SII + OIII"), sel=True)}</span></div>'
    w = f'<div class="warnline">{warn}</div>' if warn else ''
    if t['at']:
        when = (f'<div class="r3" style="grid-template-columns:1.25fr .75fr 1.15fr">{field("Start", t["start"], sel=True, new=True)}'
                f'{field(t["at"][0], t["at"][1])}{field("End", t["end"], sel=True)}</div>')
    else:
        when = f'<div class="r2">{field("Start", t["start"], sel=True, new=True)}{field("End", t["end"], sel=True)}</div>'
    live = '<div class="why">Running: a change applies at once, with Undo in the toolbar. The frame being taken is never changed.</div>' if running else ''
    body = head + curve + w + pre + block_rows(t, f, running) + block_editor(t, f, running and k == 'cal') + when + target_adv(t, k, adv, f) + live
    return body

def insp_card(body, title='Inspector'):
    return f'<section class="card grow insp"><header><h3>{title}</h3><span class="menu">&#8943;</span></header><div class="bd scroll">{body}</div></section>'

# ---------------------------------------------------------------- All night, Start, End
def insp_allnight(adv=False):
    def rule(name, lines, why=''):
        w = f'<div class="why">{why}</div>' if why else ''
        return f'<div class="rule"><span>{name}</span><div>{lines}{w}</div></div>'
    ln = lambda *x: '<div class="ln">' + ''.join(x) + '</div>'
    body = ('<div class="ihead" style="margin-bottom:-4px"><b>All night</b><span class="why">for every target of this plan</span></div>'
            + rule('Guiding', ln(sw('Guide with the ASI462MM', True, new=True)))
            + rule('Dither', ln('every', inp('3', cls='mini'), 'frames'))
            + rule('Autofocus', ln('every', inp('60', cls='mini'), 'min &#183;', inp('&mdash;', cls='mini'), 'frames')
                   + ln(sw('at a filter change', new=True))
                   + ln(sw('at a change of', True, new=True), inp('1.0', cls='mini new'), '&deg;C'))
            + rule('Re-centre', ln(sw('every', True, new=True), inp('30', cls='mini new'), 'min') + ln('when off by more than', inp('1.0', cls='mini new'), '&prime;'))
            + rule('Clouds', ln(sw('Hold and alert', True, new=True)))
            + rule('Flip', ln(inp('5', cls='mini'), 'min after the meridian'))
            + rule('If it fails', ln(inp('Skip to the End', sel=True)))
            + '<div class="why">Clouds never move the mount. A known focus offset (Equipment &gt; Focuser) replaces an autofocus at a filter change.</div>')
    s = 'dither 10&Prime;, settle 5 s &#183; centre after the flip &#183; cloud check 2 min &#183; 1 try &#183; guide stars lost: keep exposing'
    ab = ''
    if adv:
        ab = ('<div style="display:flex;flex-direction:column;gap:8px;margin-top:6px">'
              f'<div class="r2">{field("Dither distance (&Prime;)", "10")}{field("Settle (s)", "5")}</div>'
              f'<div class="r2">{sw("Centre again after the flip", True)}{field("Settle after the flip (s)", "10")}</div>'
              f'<div class="r2">{field("Test frame while holding, every", "2 min", new=True)}<span></span></div>'
              f'<div class="field">If a step fails</div><div class="r2 new">{field("Tries", "1")}{field("Wait between", "60 s")}</div>'
              f'<div class="field">If the guide stars are lost</div><div class="r2 new">{field("After", "&mdash; min")}{field("Then", "Keep exposing", sel=True)}</div>'
              '</div>')
    return body + f'<details class="adv"{" open" if adv else ""}><summary>Advanced <span>{s}</span></summary>{ab}</details>'

def insp_start(at=None):
    begin = (f'<div class="r2">{field("Begin", "At a time", sel=True, new=True)}{field("At", at)}</div>'
             f'<div class="why">Press Start the night any time and leave it: the box waits until {at}, mount parked, then cools and begins.</div>'
             if at else f'<div class="r2">{field("Begin", "When dark", sel=True, new=True)}{field("Dark: the Sun below", "12&deg; (18:55)", sel=True)}</div>')
    return ('<div class="ihead"><b>Start of the night</b></div>' + begin
            + '<div class="r2" style="align-items:end">' + sw('Cool the camera to', True) + inp('&minus;10 &deg;C') + '</div>'
            + sw('Open the cover', dis=True) + '<div class="why">No cover in this rig. <button class="link">Equipment</button></div>'
            + '<div class="why" style="margin-top:4px">A parked mount is unparked from the Start the night sheet. Darks and flats, Polar alignment and Autofocus before the night are tasks in Equipment.</div>')

def insp_end():
    return ('<div class="ihead"><b>End of the night</b><span class="why">runs also after Skip to End</span></div>'
            + f'<div class="r2">{field("Ends when the Sun is", "12&deg; below (06:31)", sel=True)}{field("or at", "&mdash;")}</div>'
            + field('Then', 'Park', sel=True)
            + sw('Switch the cooler off', True)
            + sw('Close the cover', dis=True) + '<div class="why">No cover in this rig. <button class="link">Equipment</button></div>'
            + '<details class="adv new"><summary>Advanced <span>flats: off &#183; sky flats: off &#183; switch the box off: no</span></summary></details>'
            + '<div class="why">Then may be Park, Send home, Tracking off or Nothing. A mount fault skips the moves and waits for you.</div>')

def insp_end_adv():
    return ('<div class="ihead"><b>End of the night</b><span class="why">runs also after Skip to End</span></div>'
            + f'<div class="r2">{field("Ends when the Sun is", "12&deg; below (06:31)", sel=True)}{field("or at", "&mdash;")}</div>'
            + field('Then', 'Park', sel=True) + sw('Switch the cooler off', True)
            + sw('Close the cover', dis=True) + '<div class="why">No cover in this rig. <button class="link">Equipment</button></div>'
            + '<details class="adv new" open><summary>Advanced <span></span></summary><div style="display:flex;flex-direction:column;gap:8px;margin-top:6px">'
            + sw('Take flats with the panel', dis=True) + '<div class="why">No flat panel in this rig. With one: auto exposure, 20 per filter used tonight, before the park.</div>'
            + sw('Take sky flats at the zenith', new=True) + '<div class="why">The mount goes to the zenith and takes flats of the twilight sky for each filter used tonight, then parks.</div>'
            + sw('Switch the box off after the park') + '<div class="why">Only after a clean park; never after a mount fault.</div></div></details>')

# ---------------------------------------------------------------- sky map (Plan)
def skymap(w, h, third=False, sel=1, picked=False):
    r = random.Random(11)
    s = [f'<svg viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid slice"><defs><radialGradient id="mw" cx="50%" cy="45%" r="65%"><stop offset="0" stop-color="#1a1b30"/><stop offset="1" stop-color="#05060d"/></radialGradient></defs><rect width="{w}" height="{h}" fill="url(#mw)"/>',
         f'<path d="M-40 {h*.85} C {w*.3} {h*.55}, {w*.55} {h*.4}, {w+40} {h*.05}" stroke="#262842" stroke-width="{h*.2:.0f}" fill="none" opacity=".6"/>']
    for _ in range(520):
        x, y = r.random() * w, r.random() * h; m = r.random() ** 3
        s.append(f'<circle cx="{x:.0f}" cy="{y:.0f}" r="{.5+1.9*m:.1f}" fill="#fff" opacity="{.35+.6*m:.2f}"/>')
    s.append(f'<path d="M{w*.08} {h*.92} Q {w*.5} {h*.78} {w*.95} {h*.95}" stroke="#2f6a43" stroke-width="1.5" fill="none" stroke-dasharray="6 4"/><text x="{w*.1}" y="{h*.9}" fill="#62e38f" font-size="11" font-family="system-ui">30&deg;</text>')
    pts = [(w * .30, h * .34, '#e8894f', 'California Nebula'), (w * .62, h * .55, '#5fd8ee', 'Rosette Nebula')]
    if third: pts.append((w * .44, h * .22, '#b48cff', 'Flaming Star Nebula'))
    if picked: px, py, _, pnm = pts.pop()
    s.append('<polyline points="' + ' '.join(f'{x:.0f},{y:.0f}' for x, y, _, _ in pts) + '" stroke="#5fd8ee" stroke-width="2" stroke-dasharray="7 6" fill="none" opacity=".7"/>')
    for i, (x, y, c, nm) in enumerate(pts):
        if i + 1 == sel:
            s.append(f'<g transform="rotate(-12 {x:.0f} {y:.0f})"><rect x="{x-78:.0f}" y="{y-52:.0f}" width="156" height="104" fill="rgba(242,101,42,.08)" stroke="#F2652A" stroke-width="1.6"/></g>')
        s.append(f'<circle cx="{x:.0f}" cy="{y:.0f}" r="14" fill="none" stroke="{c}" stroke-width="2"/><circle cx="{x-22:.0f}" cy="{y-20:.0f}" r="11" fill="{c}"/>'
                 f'<text x="{x-22:.0f}" y="{y-16:.0f}" text-anchor="middle" font-size="12" font-weight="800" fill="#0e0c0b" font-family="system-ui">{i+1}</text>'
                 f'<text x="{x+20:.0f}" y="{y+5:.0f}" fill="#fff" font-size="13.5" font-weight="700" font-family="system-ui">{nm}</text>')
    if picked:
        s.append(f'<g transform="rotate(-12 {px:.0f} {py:.0f})"><rect x="{px-78:.0f}" y="{py-52:.0f}" width="156" height="104" fill="rgba(242,101,42,.08)" stroke="#F2652A" stroke-width="1.6"/></g>'
                 f'<circle cx="{px:.0f}" cy="{py:.0f}" r="14" fill="none" stroke="#fff" stroke-width="2"/><text x="{px+20:.0f}" y="{py+5:.0f}" fill="#fff" font-size="13.5" font-weight="700" font-family="system-ui">{pnm}</text>')
    mx, my = w * .80, h * .40
    s.append(f'<circle cx="{mx:.0f}" cy="{my:.0f}" r="13" fill="#ece6e0"/><text x="{mx+20:.0f}" y="{my+4:.0f}" fill="#cdc5c0" font-size="12" font-family="system-ui">Moon 99 %</text>')
    s.append('</svg>')
    return ''.join(s)

def mapwrap(w, h, tab, railbody, third=False, sel=1, rail_w=344, picked=False):
    tabs = ''.join(f'<a class="{"on" if x == tab else ""}">{x}</a>' for x in ['Target', 'Plan', 'Inspector', 'Frame'])
    search = ('<div class="ov" style="left:10px;top:10px;flex-direction:column;align-items:flex-start;gap:6px">'
              f'<span class="inp search" style="width:330px">{ic("search","s")}<span style="color:var(--faint)">Search the sky</span></span>'
              '<div class="btnrow" style="gap:6px"><span class="chip">Tonight&#39;s best</span><span class="chip">Searched before</span><span class="chip">My lists</span></div></div>'
              '<div class="ov" style="right:10px;top:10px;flex-direction:column"><span class="mapbtn">+</span><span class="mapbtn">&minus;</span><span class="mapbtn" style="font-size:13px">&#9776;</span></div>')
    return (f'<div class="mapc" style="grid-template-columns:1fr {rail_w}px"><div class="map" style="border-radius:0 0 0 9px">{skymap(w, h, third, sel, picked)}{search}</div>'
            f'<div class="mrail"><div class="tabs">{tabs}</div><div class="bd" style="overflow:hidden;gap:8px">{railbody}</div></div></div>')

def plan_toolbar(warn=1):
    w = f'<button class="ghost" style="color:var(--warn)">&#9650; {warn} warning{"s" if warn > 1 else ""}</button>' if warn else ''
    return ('<span class="inp sel" style="font-weight:700">Plan: California and Rosette</span><span class="inp sel">Tonight, Wed 23 Dec</span>'
            + w + '<span class="sp" style="flex:1"></span><button class="ghost">Column</button>')

def mapcard(inner):
    return f'<div class="ws one" style="padding:var(--gap)"><section class="card grow" style="overflow:hidden">{inner}</section></div>'

# ================================================================ pages
pages_shots = []

# ---- 02 Plan, Inspector tab: a target with a goal
def p02():
    body = insp_target('cal', 'Ha', curve_h=50)
    d1 = device('ipadl', 'plan', plan_toolbar(), mapcard(mapwrap(740, 640, 'Inspector', body)), RB_READY, stat('Nothing needs you.', 'ok'))
    body2 = insp_target('ros', 'O', curve_h=50, warn='The Moon is closer than 40&deg; until 00:20: the target waits 40 min.')
    d2 = device('ipadl', 'plan', plan_toolbar(), mapcard(mapwrap(740, 640, 'Inspector', body2, sel=2)), RB_READY, stat('Nothing needs you.', 'ok'))
    notes = """<h2>What it is for</h2><p>Change one target of tonight's plan without leaving the map: its filters, exposures, <b>goal across nights</b>, start and end. This is the <b>same Inspector</b> as in Sequence (one component, two hosts: the rail's Inspector tab here, the right column there). A row or a marker only selects.</p>
<h2>How the 16-control budget is kept (the finding of the held goal-hours branch)</h2>
<p>The held branch added a fold "Goal across nights" with one hours field per filter under the blocks; the Inspector was already far over 16 controls and needed scrolling in the 344 px rail. The answer here is <b>one block editor</b>: the filters are a short list of rows (each a 36 px select), and the fields of the <b>selected</b> filter sit in one box under them: Seconds, Frames, Gain and <b>Goal across nights (h)</b>, with "1 h 30 kept so far, tonight adds 4 h 00" beside it. The goal is per filter, so it sits with the filter. No separate fold.</p>
<ul><li>California (1 filter): <b>10 controls</b> before Advanced (menu, preset, 1 row, + Filter, 4 fields, Start, End) plus the Advanced line = 11. Rosette (2 filters): 12. LRGB (4 filters): 14. SHO plus L (4): 14. Seven filters: 17 (one over: said in the PR).</li>
<li>Fits 344 x 600 without scrolling (the closed Advanced line is the last thing).</li>
<li>Review's "no goal set" opens Plan, Inspector tab, on that target with that filter selected.</li>
<li>Gain stays in the simple view (owner 2026-12-20, item 5: per-step gain); offset and bin go to Advanced (per filter: "Offset of Ha").</li></ul>
<h2>What changes from the build</h2><ul>
<li>Built: block table with every field of every block at once (Seconds, Frames, Gain per row), Rounds and the order sentence above Start, the goal fold (held), Dither and its three numbers, Autofocus every N frames, Files (FITS/SER) in Advanced.</li>
<li>Now: rows select, one editor box; <b>Rounds and order</b> move to Advanced; <b>dither and autofocus every N</b> move to <a href="06-all-night.html">All night</a> (one place for rules of the whole night); <b>Files goes</b> (deep sky writes FITS; SER is video, rule 6).</li>
<li>Preset becomes a select ("Preset: SII + OIII"), not six buttons (saves five controls).</li></ul>
<p>Cost: <b>M</b> (block selection state, editor box, goal field from the held branch, moves to All night).</p>"""
    write('02-plan-inspector.html', 'Plan: one target in the Inspector (with its goal)', frames(
        ('1. Plan, Inspector tab: 1 California Nebula, Ha selected. Goal 10 h, 1 h 30 kept, tonight adds 4 h. 11 controls.', d1),
        ('2. 2 Rosette Nebula, OIII selected: the Moon warning leads; no goal yet becomes "6" typed here. 12 controls.', d2)), notes)
    pages_shots.append(('02-plan-inspector', 2))

# ---- 03 Plan: add to the night and order
def p03():
    rows = ''
    data = [(1, 'California Nebula', 'when dark (18:55) to 23:30', 'Ha 120 &#215; 120 s'),
            (2, 'Rosette Nebula', 'not before 23:40, when done', 'SII 45, OIII 45 &#215; 180 s'),
            (3, 'Flaming Star Nebula', 'at once after 2, to dawn', 'Ha 30 &#215; 180 s (preset)')]
    for n, nm, a, b in data:
        selc = ' sel' if n == 3 else ''
        rows += f'<div class="row{selc}"><span style="color:var(--faint)">&#8942;&#8942;</span>{num(n)}<div class="nm"><b>{nm}</b><span>{a}</span><span style="display:block">{b}</span></div><span class="menu" style="color:var(--faint)">&#8943;</span></div>'
    rows = rows.replace('class="num n3"', 'class="num n3"')
    menu = ('<div class="menu2" style="right:26px;top:300px"><a>Move up</a><a>Move down</a><a>Sort by start time</a><div class="sepm"></div><a>Edit</a><a>Turn off</a><a class="dang">Remove</a></div>')
    warn3 = '<div class="warnline">3 starts 04:40 and has 1 h 15 before dawn: 25 of 30 frames fit.</div>'
    planbody = (strip(third=True, events=False, h=50) + rows + warn3
                + '<div class="why">Drag a row by its handle, or use its menu. A row only selects: Edit opens the Inspector tab.</div>')
    rb3 = RB_READY.replace('Ready: 2 targets, 18:55 to 04:40', 'Ready: 3 targets, 18:55 to 05:55').replace('then 2 Rosette Nebula', 'then 2 Rosette, 3 Flaming Star')
    d1 = device('ipadl', 'plan', plan_toolbar(2), mapcard(mapwrap(740, 640, 'Plan', planbody + menu, third=True, sel=3)), rb3,
                stat('Added 3 Flaming Star Nebula. <button class="link">Undo</button>', ''))
    tcard = ('<div class="ihead"><b>Flaming Star Nebula</b><span class="why">IC 405 &#183; emission nebula</span></div>'
             + alt_curve('var(--c3)', (0.15, 0.95), h=56, moon=.62)
             + '<dl class="kv"><dt>Tonight</dt><dd>above 30&deg; 18:40 to 05:20 &#183; Moon 31&deg; at 02:00</dd><dt>Fits</dt><dd>after 2 Rosette: 04:40 to 05:55</dd></dl>'
             + '<div class="btnrow"><button>Add to the night</button><button>Go there now&#8230;</button></div>'
             + '<div class="why">Add to the night fills the filters from the wheel (preset Ha only with the full Moon) and puts it last. Nothing moves.</div>')
    d2 = device('ipadl', 'plan', plan_toolbar(), mapcard(mapwrap(740, 640, 'Target', tcard, third=True, sel=0, picked=True)), RB_READY, stat())
    notes = """<h2>What it is for</h2><p>Build tonight's list: find a target, <b>Add to the night</b> (the one route, rule 5), then put the targets in order. The order is the run's order; a start time can hold a target back.</p>
<h2>What it shows</h2><ul>
<li>Frame 1: after a search, the map's <b>Target</b> tab: tonight's curve, when it fits, <b>Add to the night</b> (a plain button: while idle the only filled button is the run bar's Start the night, rule 5) and <i>Go there now&#8230;</i> (asks; ADR 0070).</li>
<li>Frame 2: the <b>Plan</b> tab: the night strip, rows with number, colour, when, what; a drag handle and a menu with the same moves (Move up, Move down, Sort by start time, Edit, Turn off, Remove with Undo). A warning sits under its row.</li></ul>
<h2>What changes from the build</h2><ul><li>Built: row menu has Move up / down / Sort / Turn off / Remove (kept). New: the drag handle (every drag has its menu twin), Undo in the status bar after an add, the preset chosen from the wheel and the Moon.</li></ul>
<p>Cost: <b>S</b> (drag handle; the rest is built).</p>"""
    write('03-plan-order.html', 'Plan: add to the night and order the targets', frames(
        ('1. A search result: Add to the night (the one way to add a target).', d2),
        ('2. The Plan tab: three targets in order, a row menu open; 3 was just added (Undo in the status bar).', d1)), notes)
    pages_shots.append(('03-plan-order', 2))

# ---- 04 Sequence: the night document, a target selected
def p04():
    ins = insp_card(insp_target('ros', 'S', curve_h=56, warn='The Moon is closer than 40&deg; until 00:20: the target waits 40 min.'))
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px">{"<div class=col>" + night_doc("ros", selblk="S") + "</div>"}<div class="col">{ins}</div></div>'
    d1 = device('ipadl', 'sequence', seq_toolbar(), ws, RB_READY, stat())
    notes = """<h2>What it is for</h2><p>See the whole night in the order it will run, and change any part of it in the one Inspector: <b>Start</b>, each <b>target</b> with its filters, <b>End</b>, and <b>All night</b> (the rules for every target). Approved direction A (cohesion page 05); this page fills in what it holds.</p>
<h2>A simple plan stays simple</h2><ul>
<li>A new plan is: targets added from Plan (each gets a preset from the wheel), Start and End with defaults, All night with defaults. A beginner presses <b>Start the night</b>; nothing else must be opened.</li>
<li>The step lines say the defaults in words ("cool to &minus;10 &deg;C &#183; wait for dark"), so nothing hides behind a fold without its summary.</li>
<li>Selecting a filter row in a target card selects that filter in the Inspector (same selection as Plan).</li></ul>
<h2>What changes from the build</h2><ul>
<li>Built Night: tree-like rows (<code>seq.tree</code>) with Start, targets, End; All night was a fold of the Inspector with 2 fields. Now <b>All night is a step line</b> like Start and End, with its own Inspector (page 06).</li>
<li>Step lines are drawn solid, not dashed: dashed means greyed and nothing else (rule 4); cohesion page 05 drew them dashed.</li>
<li>Each filter row shows its goal ("goal 6 h").</li></ul>
<p>Controls: Night 6 (toolbar 4 + Add to the night + 4 selectable step lines counted as rows) &#183; Inspector 12. Cost: <b>M</b>.</p>"""
    write('04-sequence-night.html', 'Sequence: the night as one document', frames(('Sequence before the night (18:31): 2 Rosette Nebula selected, SII chosen.', d1)), notes)
    pages_shots.append(('04-sequence-night', 1))

# ---- 05 target Advanced
def p05():
    ins = insp_card(insp_target('cal', 'Ha', adv=True, curve_h=46))
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc("cal", selblk="Ha", warn=False)}</div><div class="col">{ins}</div></div>'
    d1 = device('ipadl', 'sequence', seq_toolbar(0), ws, RB_READY, stat())
    notes = """<h2>What it is for</h2><p>The target's rarely changed settings, behind one fold whose closed line says them ("above 30&deg; &#183; Moon &ge; 40&deg; &#183; centre &#183; angle 90&deg; &#183; bin 1").</p>
<h2>What is in it (14 controls)</h2><ul>
<li><b>Lowest</b> altitude, <b>Moon at least</b> (now enforced while running: the run waits for it and ends the target when it closes), <b>Moon at most lit</b> (new, S).</li>
<li><b>Centre on the target after the Go to</b> (plate solve; on). The <b>sky angle</b> turns the CAA at the start; without a rotator the field still keeps the angle and says "turn the camera by hand" (greyed with its reason, never hidden).</li>
<li><b>Autofocus at the start</b> of this target (the only per-target autofocus; the triggers are in All night).</li>
<li><b>Filters</b> in turn or one after another, <b>Rounds</b>.</li>
<li><b>Offset</b> and <b>Bin</b> of the selected filter (stored today, applied by the run after the sequencer PR).</li>
<li><b>If it fails</b>: Then (Plan default, Skip the target, Skip to the End, Stop and wait for me), <b>Tries</b>, <b>Wait between</b> (new).</li>
<li><b>Note</b>.</li></ul>
<h2>What leaves the target (one place each)</h2><ul><li>Dither and its numbers, Autofocus every N: <a href="06-all-night.html">All night</a>. Files (FITS/SER): removed. "Centre on" and Solve: Frame's Last solve card (cohesion decision).</li></ul>
<p>Fits 372 x 640 with the fold open on a laptop; on an iPad the Inspector scrolls inside itself (allowed: the first card's content is visible without scrolling). Cost: <b>S</b>.</p>"""
    write('05-target-advanced.html', 'A target: the Advanced fold open', frames(('1 California Nebula, Advanced open.', d1)), notes)
    pages_shots.append(('05-target-advanced', 1))

# ---- 06 All night
def p06():
    ws = lambda a: f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc("all", warn=False)}</div><div class="col">{insp_card(insp_allnight(a))}</div></div>'
    d1 = device('ipadl', 'sequence', seq_toolbar(0), ws(False), RB_READY, stat())
    d2 = device('ipadl', 'sequence', seq_toolbar(0), ws(True), RB_READY, stat())
    notes = """<h2>What it is for</h2><p>The rules that hold for every target, in the fixed order the box applies them when two are due (unsafe, flip, re-centre, autofocus, dither; sequencer.md). One place for each rule: a target does not repeat them.</p>
<h2>Simple (14 controls)</h2><ul>
<li><b>Guiding</b>: Guide with the ASI462MM (new: the run starts guiding after centring, calibrates if needed, stops before the flip, starts again after it). Greyed with its reason without a guide camera ("No guide camera in this rig. Equipment").</li>
<li><b>Dither</b> every N frames (empty: none). Unguided, dither is a small mount nudge (built).</li>
<li><b>Autofocus</b>: every N minutes, every N frames, <b>when the filter changes</b>, <b>when the temperature moves</b> by a chosen &deg;C (owner: optional, its value chosen; greyed without a focuser sensor). The line says that a known focus offset replaces an autofocus at a filter change.</li>
<li><b>Re-centre</b> every 30 min when off by more than 1&prime; (owner's numbers, editable; plate solve between frames).</li>
<li><b>Clouds</b>: Hold and alert when frames show no stars (owner: hold and alert only; never moves the mount).</li>
<li><b>Flip</b>: minutes after the meridian.</li>
<li><b>If a step fails</b>: the plan's default.</li></ul>
<h2>Advanced (9)</h2><ul><li>Dither distance and settle; centre again after the flip and its settle; how often a held run takes a test frame; tries and the wait between them; what happens after N minutes of lost guide stars (keep exposing by default; wait or skip the target).</li></ul>
<h2>What changes from the build</h2><ul><li>Built: All night is a fold with "autofocus every N frames for every target" and "if a step fails"; the flip has its own step. Now All night holds every night-wide rule; the flip line goes into it.</li></ul>
<p>Cost: <b>M</b> (UI S; the run behaviour is the sequencer PR).</p>"""
    write('06-all-night.html', 'All night: the rules for every target', frames(('1. All night chosen: 14 controls before Advanced.', d1), ('2. Advanced open.', d2)), notes)
    pages_shots.append(('06-all-night', 2))

# ---- 07 Start and End
def p07():
    mk = lambda s, b: device('ipadl', 'sequence', seq_toolbar(0), f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc(s, warn=False)}</div><div class="col">{insp_card(b)}</div></div>', RB_READY, stat())
    d1 = mk('start', insp_start()); d2 = mk('end', insp_end()); d3 = mk('end', insp_end_adv())
    notes = """<h2>Start (6 controls)</h2><ul><li>Cool the camera to a temperature (built), begin when dark (the Sun N&deg; below, built), open the cover (new; greyed with its reason in this rig).</li>
<li><b>Begin</b> (new, owner 2026-12-23): <i>When dark</i> or <i>At a time</i>. With a time you press Start the night whenever you like and the box waits; the strip shows the wait as a gap with its reason.</li>
<li>Each target has the same one choice, <b>Start</b>: <i>As soon as possible</i>, <i>At a time</i>, or <i>When above N&deg;</i> (the Inspector of a target). This also gives the waits between targets.</li>
<li><b>Unpark is not here</b>: it is a question of the moment, asked by the Start the night sheet only when the mount is parked (page 09). The plan does not carry it (the server's <code>POST /api/run</code> field).</li></ul>
<h2>End (6 controls)</h2><ul><li>Ends when the Sun is N&deg; below, or at a time (built); <b>Then</b>: Park, Send home, Tracking off, Nothing (built); cooler off (built); close the cover (new).</li>
<li>Advanced, all off by default: <b>flats with the panel</b> (greyed with its reason without a panel), <b>sky flats at the zenith</b> (the mount moves to the zenith after the last target; it waits for the sky to be bright enough) and <b>switch the box off</b> after a clean park.</li>
<li>Alerts at the end ("night done") are Settings &gt; Alerts, never a step here.</li></ul>
<p>What changes from the build: the cover switches and the End's Advanced are new. Cost: <b>S</b> (UI), the cover steps are wiring of existing server nodes.</p>"""
    gdoc = night_doc('start', warn=False)
    a = gdoc.index('<div class="night"'); b = gdoc.index('<div class="step')
    gdoc = gdoc[:a] + strip(None, events=False, calspan=(21.0, 22.5), gaps=((18.92, 21.0, 'waits 21:00'), (22.5, 23.67, 'waits 23:40'))) + gdoc[b:]
    gdoc = gdoc.replace('wait for dark (Sun 12&deg; down, 18:55)', 'begin at 21:00').replace('18:55 to 23:30', '21:00 to 22:30')
    d4 = device('ipadl', 'sequence', seq_toolbar(0), f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{gdoc}</div><div class="col">{insp_card(insp_start("21:00"))}</div></div>', RB_READY.replace('18:55 to 04:40', '21:00 to 04:40'), stat())
    write('07-start-end.html', 'Start and End of the night', frames(('1. Start chosen.', d1), ('2. End chosen.', d2), ('3. End, Advanced open: panel flats, sky flats at the zenith, box off.', d3), ('4. Begin at a time: the waits are gaps on the night strip, each with its reason.', d4)), notes)
    pages_shots.append(('07-start-end', 4))

# ---- 08 Equipment: focus offsets per filter
def p08():
    W, H = 700, 560
    d = rig_refractor()
    svg, _ = rig_svg(d, W, H, sel='focuser', pad=40)
    def co(x, y, t, icn, b, s, m, sel=False):
        return (f'<div class="co {"sel" if sel else ""}" style="left:{x}px;top:{y}px"><div class="t">{ic(icn,"s")}{t}{b}</div><div class="s">{s}</div><div class="m">{m}</div></div>')
    cos = (co(10, 10, 'Camera', 'camera', badge('Ready', 'ok'), 'ASI2600MM &#183; &minus;10 &deg;C', 'Matches darks')
           + co(190, 10, 'Filter wheel', 'wheel', badge('Ready', 'ok'), 'EFW 7 &#183; Ha', 'L R G B Ha S O')
           + co(370, 10, 'Focuser', 'focuser', badge('Ready', 'ok'), 'EAF &#183; 31 260 &#183; 3.2 &deg;C', 'offsets: 6 of 7', True)
           + co(10, 470, 'Guide camera', 'guide', badge('Ready', 'ok'), 'ASI462MM &#183; 32/120', 'calibrated east')
           + co(190, 470, 'Mount', 'mount', badge('Parked', ''), 'AM5 &#183; USB', 'flip limit 15 min')
           + co(370, 470, 'Rotator', 'rotator', badge('Ready', 'ok'), 'CAA &#183; 90&deg;', 'sky angle kept per serial'))
    main = (f'<div class="card grow"><header><h3>Equipment</h3><div class="seg"><button class="on">Picture</button><button>List</button></div><span class="menu">&#8943;</span></header>'
            f'<div class="rigwrap" style="position:relative">{svg}{cos}</div></div>')
    rows = [('L', '0', 'reference', 'grp'), ('R', '0', 'same focus as L', 'grp'), ('G', '0', 'same focus as L', 'grp'), ('B', '0', 'same focus as L', 'grp'),
            ('Ha', '&minus;35', 'learned &#183; 4 autofocus runs', ''), ('S', '&minus;31', 'learned &#183; 2 runs', ''), ('O', '&mdash;', 'not learned yet', '')]
    tb = ''.join(f'<tr><td>{fl(f)}</td><td class="n">{o}</td><td class="{c}">{"<span class=mk></span>" if c else ""}{w}</td><td style="text-align:right;color:var(--faint)">&#8943;</td></tr>' for f, o, w, c in rows)
    insp = (f'<div class="ihead">{ic("focuser")}<b>Focuser</b><span class="why">ZWO EAF &#183; 31 260 steps &#183; 3.2 &deg;C</span></div>'
            '<div class="btnrow fill"><button>&minus;100</button><button>&minus;10</button><button>+10</button><button>+100</button></div>'
            '<div class="sep"></div><b style="font-size:13.5px">Focus offsets per filter</b>'
            + sw('Move by the offset when the filter changes', True, new=True) + sw('Learn the offsets from each autofocus', True, new=True)
            + f'<table class="ofs new"><tr><th>Filter</th><th style="text-align:right">Steps</th><th>From</th><th></th></tr>{tb}</table>'
            '<div class="why">Kept for Askar V80 with this filter wheel. A filter marked <i>same focus as L</i> is never learned (parfocal). A row&#39;s menu: Same focus as&#8230;, Type an offset, Forget.</div>'
            '<div class="btnrow"><button class="ghost">Forget all&#8230;</button><span class="sp"></span><button>Autofocus</button></div>'
            '<details class="adv"><summary>Advanced <span>9 points, 60 steps apart, 5 s with L &#183; backlash 40</span></summary></details>')
    menu = '<div class="menu2" style="right:22px;top:470px"><a>Same focus as&#8230;</a><a>Type an offset&#8230;</a><a class="dang">Forget</a></div>'
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{main}</div><div class="col">{insp_card(insp + menu)}</div></div>'
    d1 = device('ipadl', 'equipment', '', ws, RB_READY, stat())
    notes = """<h2>What it is for</h2><p>Focus offsets belong to the rig (the optics and the wheel), not to a plan, so they live with the focuser in Equipment, set once. The plan only says when to autofocus (All night).</p>
<h2>Owner's decisions shown</h2><ul>
<li><b>Optional</b>: "Move by the offset when the filter changes" (off by default).</li>
<li><b>Parfocal filters</b>: "Same focus as L" groups (L, R, G, B here): offset 0, never learned.</li>
<li><b>Learned automatically</b> (if switched on) from each autofocus with that filter, relative to the reference; the count of runs is shown.</li>
<li><b>Saved</b> per optical setup and wheel; <b>Forget</b> per filter (row menu) or <b>Forget all</b> (asks).</li>
<li>Interplay: with "autofocus when the filter changes" on (All night), a filter whose offset is known is moved by the offset; one with no offset gets an autofocus, which also teaches its offset.</li></ul>
<p>Controls in the Inspector: 13 + the row menus (7). Cost: <b>M</b> (store, learning from autofocus, table).</p>"""
    write('08-focus-offsets.html', 'Equipment: focus offsets per filter', frames(('Equipment, the Focuser chosen, a row menu open on OIII.', d1)), notes)
    pages_shots.append(('08-focus-offsets', 1))

# ---- 09 Start the night sheet, Check
def p09():
    sheet = ('<div class="pop" style="right:14px;bottom:6px;width:540px"><h4>Start the night?</h4>'
             '<dl class="kv"><dt>Plan</dt><dd>California and Rosette &#183; 2 targets &#183; 18:55 to 04:40</dd><dt>Expected</dt><dd>210 frames, 8 h 30 of light; ends 04:40, dawn 06:31</dd>'
             '<dt>Room</dt><dd>the SD card holds 268 frames</dd><dt>It moves</dt><dd>to each target, centres, turns the CAA to 90&deg;, flips at 22:41 and 01:12, parks at the end. Check the cables.</dd></dl>'
             '<div class="warnline">1 warning: 2 Rosette waits for the Moon until 00:20.</div>'
             + sw('The mount is parked: unpark it before the first Go to', True, new=True) +
             '<div class="field">If the night is interrupted and nobody answers</div><div class="seg"><button class="on">Wait for me</button><button>Go back to the plan</button></div>'
             '<div class="why">Wait for me: after a power cut the box cools the camera again and waits for Resume. It moves nothing by itself.</div>'
             '<div class="btnrow"><span class="sp" style="flex:1"></span><button class="ghost">Keep the plan as it is</button><button class="pri">Start the night</button></div></div>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc("start")}</div><div class="col">{insp_card(insp_start())}</div></div>'
    d1 = device('ipadl', 'sequence', seq_toolbar(), ws + sheet, RB_READY.replace('<button class="pri">Start the night</button>', '<button style="border-color:var(--accent)">Start the night</button>'), stat())
    check = ('<div class="pop" style="left:240px;top:44px;width:600px"><h4>Check: tonight on a model sky</h4><div class="okline">&#10003; 0 errors &#183; <span style="color:var(--warn)">&#9650; 1 warning</span></div>'
             + strip(wait=True) +
             '<div class="legend"><span><i style="border-color:var(--info)"></i>autofocus (9)</span><span><i style="border-color:var(--faint);border-top-style:dotted"></i>re-centre (17)</span><span><i style="border-color:var(--warn);border-top-style:dotted"></i>flips (2)</span></div>'
             '<div class="row"><span class="badge warn">Warning</span><div class="nm"><b>2 Rosette waits for the Moon until 00:20</b><span>40 min lost; 45 SII and 45 OIII still fit &#183; <button class="link">Go to the target</button></span></div></div>'
             '<div class="row"><span class="badge">Skipped</span><div class="nm"><b>Dither at 22:38</b><span>the flip is due in 3 min (flip guard)</span></div></div>'
             '<div class="row"><span class="badge">Note</span><div class="nm"><b>No master dark for 180 s at &minus;10 &deg;C</b><span>Darks and flats in Equipment</span></div></div>'
             '<details class="adv"><summary>If the power is cut at 02:00 <span>Wait for me: 0 more frames unless you press Resume</span></summary></details>'
             '<div class="why">Expected: Ha 120, SII 45, OIII 45. A blocking error refuses Start; warnings are read and logged.</div></div>')
    ws2 = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc("ros", selblk="S")}</div><div class="col">{insp_card(insp_target("ros", "S", curve_h=56))}</div></div>'
    d2 = device('ipadl', 'sequence', seq_toolbar(), ws2 + check, RB_READY, stat())
    notes = """<h2>Start the night (the run bar's primary)</h2><ul>
<li>One sheet that says what will happen, what moves, the room on the drive, and the warnings (read and logged). <b>Unpark</b> is asked here, only when the mount is parked (new; the run request's <code>unpark</code>). <b>Wait for me / Go back to the plan</b> (built).</li>
<li>Built: a confirmation with sentences ("Start the plan ...?", <i>Start the plan</i>). Now titled with the verb of the table: <b>Start the night</b> on both the bar and the sheet (rule 1); "Keep the plan as it is" stays as the cancel.</li></ul>
<h2>Check (the toolbar's warning count, the dry run)</h2><ul>
<li>The model night with every predicted autofocus, re-centre and flip on the strip, the warnings with a way to the step, what was skipped and why, what is missing (darks), and the power-cut walk.</li>
<li>Built: a Dry run panel in Plan and the count in the toolbar. Now the same Check opens from both toolbars (one route), with the new rules (re-centre, Moon wait) predicted.</li></ul>
<p>Cost: <b>S</b> for the sheet (unpark line, verb), <b>M</b> for Check (the new events in the model).</p>"""
    write('09-start-the-night.html', 'Start the night, and the Check', frames(('1. Start the night pressed (mount parked).', d1), ('2. Check opened from the toolbar.', d2)), notes)
    pages_shots.append(('09-start-the-night', 2))

# ---- 10 running: edit live, run bar menu
def p10():
    ins = insp_card(insp_target('cal', 'Ha', running=True, curve_h=50))
    more = '<div class="menu2" style="right:118px;bottom:52px"><a>End the night</a><a>Park</a><div class="sepm"></div><a class="dang">Abort</a></div>'
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc("cal", "run", selblk="Ha", strip_now=22.23)}</div><div class="col">{ins}</div></div>'
    d1 = device('ipadl', 'sequence', seq_toolbar(0), ws, RB_RUN, stat(), top=topbar('22:14', 22.23))
    d2 = device('ipadl', 'sequence', seq_toolbar(0), ws + more, RB_RUN, stat(), top=topbar('22:14', 22.23))
    notes = """<h2>Editing a running night</h2><ul>
<li>Every change applies at once with Undo (built, <code>runedit</code>); the frame being taken is never changed. On the running filter, <b>Seconds</b> and <b>Gain</b> are greyed with their reason; <b>Frames</b> and the <b>goal</b> stay editable. Later filters, targets, End and All night are editable as before the night.</li>
<li>Removing or moving the running target is greyed in its menu with the reason ("Imaging now: Skip target first").</li></ul>
<h2>The run bar</h2><ul><li>Pause, <b>Skip target</b>, More, Stop motion (last, never greyed). More: End the night, Park, Abort (each asks with its own verb). Built: Skip and End both in More; the design (deepsky.md) has Skip target as a button.</li>
<li>Pause offers <b>Pause until</b> a time (page 11).</li></ul>
<p>Cost: <b>S</b> (locks per field and their reasons; the run bar's order).</p>"""
    write('10-running-edit.html', 'Running: changing the night while it runs', frames(('1. 22:14, California running, Ha 85 of 120: the Inspector on the running filter.', d1), ('2. The run bar\'s More.', d2)), notes)
    pages_shots.append(('10-running-edit', 2))

# ---- 11 run states and resume after a power cut
def p11():
    def rb(b, k, l1, l2, btn, prog=None):
        return f'<div style="width:1108px;border:1px solid var(--line-soft);border-radius:8px;overflow:hidden">{runbar(b, k, l1, l2, btn, prog)}</div>'
    S = '<button class="stopm">Stop motion</button>'
    states = [
        ('Pause pressed: a time can be given (new). Pause finishes the frame; tracking and guiding are kept.', None),
        ('Paused until a time (new):', rb('Paused', 'warn', 'Paused until 01:30 by you', 'Frame 23 was saved. Tracking and guiding kept. Resumes by itself at 01:30.', '<button class="pri">Resume</button><button>More</button>' + S)),
        ('Waiting for the plan\'s start time (new):', rb('Waiting', '', 'The night begins at 21:00', 'Mount parked. Cooling starts then. Leave it on: nothing to do.', '<button>Pause</button><button>More</button>' + S)),
        ('Waiting for a target\'s start time (new):', rb('Waiting', '', '2 Rosette Nebula starts at 23:40', '1 California Nebula is done. Tracking stopped, cooler on.', '<button>Pause</button><button>Skip target</button><button>More</button>' + S)),
        ('Waiting for a target to climb (new):', rb('Waiting', '', '2 Rosette Nebula starts when above 40&deg; (about 23:55)', 'It is at 33&deg; now. Nothing to do.', '<button>Pause</button><button>Skip target</button><button>More</button>' + S)),
        ('Waiting for the Moon (the distance is now enforced while running):', rb('Waiting', '', '2 Rosette waits for the Moon to be 40&deg; away (00:20)', 'Tracking on the target, guiding kept. Nothing to do.', '<button>Pause</button><button>Skip target</button><button>More</button>' + S)),
        ('Clouds: hold and alert (owner 2026-12-23):', rb('Waiting', 'warn', 'Holding: no stars in the last 5 frames (22:41)', 'A test frame every 2 min; goes on when stars return. Alert sent. The mount is not moved.', '<button>Pause</button><button>Skip target</button><button>More</button>' + S)),
        ('Re-centring (every 30 min, off by more than 1&prime;): only the sentence changes.', rb('Running', 'run', '1 California Nebula &#183; re-centring: off by 1.4&prime;', 'Plate solve 4 s, then Ha 86 of 120', '<button>Pause</button><button>Skip target</button><button>More</button>' + S, 72)),
        ('Guide stars lost (built): frames go on, marked unguided.', rb('Unguided', 'warn', '1 California Nebula &#183; Ha 86 of 120, exposing unguided', 'Guide stars lost 2 min ago. Frames go on (All night &gt; Advanced says what after N min).', '<button>Pause</button><button>Skip target</button><button>More</button>' + S, 72)),
        ('After a power cut, when the mount must move (built: Wait for me):', rb('Needs you', 'need', 'Interrupted: the box restarted at 02:20 during 2 Rosette, OIII 23 of 45', 'The mount must move, so the run waits for you. The half frame is not counted.', '<button class="pri">Resume&#8230;</button><button>End the night</button>' + S)),
    ]
    board = '<div class="boardw">'
    for cap, html in states:
        board += f'<p class="cap" style="margin:4px 0 0">{cap}</p>'
        if html: board += html
        else:
            board += ('<div style="position:relative;height:200px;width:1108px;border:1px solid var(--line-soft);border-radius:8px;background:var(--bg)">'
                      '<div class="pop" style="left:auto;right:300px;bottom:54px;width:380px"><h4>Pause</h4>'
                      '<div class="why">The frame being taken finishes and is kept (1 min 10 left). Tracking and guiding are kept.</div>'
                      f'<div class="btnrow"><button>Pause</button><span class="why">or until</span>{inp("01:30")}<button class="new">Pause until 01:30</button></div></div>'
                      '<div style="position:absolute;left:0;right:0;bottom:0">' + runbar('Running', 'run', '1 California Nebula &#183; Ha 85 of 120', 'Ends 04:40 &#183; next: 2 Rosette Nebula at 23:40', '<button style="border-color:var(--accent)">Pause</button><button>Skip target</button><button>More</button>' + S, 71) + '</div></div>')
    board += '</div>'
    sheet = ('<div class="sheet" style="height:430px;left:0"><div class="grab"></div><div style="padding:6px 18px 16px;display:grid;grid-template-columns:1fr 1fr;gap:20px">'
             '<div style="display:flex;flex-direction:column;gap:8px"><h3 style="margin:0">What happened</h3><dl class="kv"><dt>02:20</dt><dd>The box restarted (power). The run was on 2 Rosette, OIII frame 24.</dd>'
             '<dt>Kept</dt><dd>45 SII and 23 OIII frames, all read back.</dd><dt>Lost</dt><dd>frame 24 (half written, set aside).</dd><dt>Now</dt><dd>mount stopped tracking 0.6&deg; from Rosette; cooler back at &minus;10 &deg;C; guide camera found.</dd></dl></div>'
             '<div style="display:flex;flex-direction:column;gap:8px"><h3 style="margin:0">Resume will</h3>'
             '<ol style="margin:0;padding-left:18px;color:var(--muted);font-size:13px"><li>start tracking, go to 2 Rosette (moves the mount)</li><li>plate solve and centre</li><li>start guiding (calibration kept, west side)</li><li>autofocus: the temperature moved 2.1 &deg;C</li><li>OIII frame 24 of 45; ends 04:40 as planned</li></ol>'
             '<div class="why">Check the cables: the mount moves. Nothing moves until you press Resume.</div>'
             '<div class="btnrow"><span class="sp" style="flex:1"></span><button class="ghost">Keep waiting</button><button class="pri">Resume</button></div></div></div></div>')
    rbn = runbar('Needs you', 'need', 'Interrupted: the box restarted at 02:20 during 2 Rosette, OIII 23 of 45', 'The mount must move, so the run waits for you.', '<button class="pri">Resume&#8230;</button><button>End the night</button><button class="stopm">Stop motion</button>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night_doc("ros", "late", warn=False)}</div><div class="col">{insp_card(insp_target("ros", "O", curve_h=56))}</div></div>'
    rbn = rbn.replace('<button class="pri">Resume&#8230;</button>', '<button style="border-color:var(--accent)">Resume&#8230;</button>')
    d1 = device('ipadl', 'sequence', '', ws.replace('class="ws"', 'class="ws" style="opacity:.5"', 1) + sheet, rbn, stat('The run needs you: Resume or End the night.', 'warn'), top=topbar('02:24', 2.4))
    notes = """<h2>One run bar, every state</h2><ul>
<li>The same badge words everywhere: Ready, Waiting, Running, Paused, Needs you, Ended (plus the built Unguided). Clouds and the Moon are <b>Waiting</b> with a sentence that says why; no new state word.</li>
<li><b>Pause until</b> (new): the Pause pop-over has the time field and "Pause until 01:30". Owner 2026-12-20.</li>
<li><b>Holding for clouds</b> (new): stops frames, alerts, test frame every 2 min, goes on by itself when stars return; never parks or moves (owner 2026-12-23).</li>
<li>A conflict to settle in the build: the built Pause asks "Pause now? The frame being exposed is lost." while sequencer.md says Pause finishes the frame. Drawn here as sequencer.md says.</li></ul>
<h2>Resume after a power cut</h2><ul><li>The sheet says what happened, what was kept and lost, and in order what Resume does and what moves (built in parts in the recovery panel; drawn as cohesion page 11 with this plan's new steps: guiding, autofocus on temperature).</li></ul>
<p>Cost: <b>S</b> (Pause until, the hold sentence), resume sheet <b>M</b> (the list of steps from the recovery prologue).</p>"""
    write('11-run-states.html', 'Run states, Pause until, holding for clouds, resume', board + frames(('Resume after a power cut (the run bar\'s Resume&#8230;).', d1)), notes)
    pages_shots.append(('11-run-states', 1))

# ---- 12 iPad portrait
def p12():
    sheet = ('<div class="sheet" style="height:57%"><div class="grab"></div><div class="insp" style="padding:4px 12px 12px;display:flex;flex-direction:column;gap:8px;overflow:hidden">'
             + insp_target('ros', 'S', curve_h=40) + '</div></div>')
    main = f'<div class="ws one" style="position:relative"><div class="col">{night_doc("ros", selblk="S")}</div>{sheet}</div>'
    top = lib.topbar('18:31', 18.52, clock_note='Moon 99 %')
    d1 = device('ipadp2', 'sequence', seq_toolbar(), main, RB_READY.replace('Ready: 2 targets, 18:55 to 04:40', 'Ready: 18:55 to 04:40'), stat(), top=top)
    notes = """<h2>iPad portrait (820 x 1180)</h2><ul><li>The Night takes the width; the Inspector is a sheet inside the panel (the map component's width rule), the same content and controls as the column. The run bar and the top bar keep their parts; the night clock drops its "Dark" words.</li></ul><p>Cost: <b>S</b> (the sheet exists for the map component).</p>"""
    write('12-ipad-portrait.html', 'Sequence on an iPad held upright', frames(('iPad portrait: Rosette selected, the Inspector as a sheet.', d1)), notes)
    pages_shots.append(('12-ipad-portrait', 1))

# ---- 13 phone
def p13():
    def phone(dest, screen, rb, statline):
        tabs = [('Glance', 'monitor'), ('Live', 'camera'), ('Run', 'sequence'), ('Alerts', 'alert'), ('More', 'chev')]
        pb = ''.join(f'<a class="{"on" if n == dest else ""}">{ic(i)}<span>{n}</span></a>' for n, i in tabs)
        tb = ('<header class="top2" style="height:48px"><span class="logo"><i></i></span><span class="rig"><b>Askar V80</b><span>22:47 &#183; Moon 99 %</span></span><span class="grow"></span>'
              f'<span class="ico">{ic("help")}</span><span class="ico">{ic("gear")}</span></header>')
        return (f'<div class="dev phone touch" style="display:inline-grid;vertical-align:top;margin-right:18px">{tb}<div class="pscreen">{screen}</div>{rb}'
                f'<footer class="stat"><span>{statline}</span></footer><nav class="pbar" style="grid-template-columns:repeat(5,1fr)">{pb}</nav></div>')
    crb = ('<div class="runbar" style="height:auto;padding:8px 10px;flex-wrap:wrap;gap:8px">' + badge('Waiting', 'warn') +
           '<div class="what" style="flex:1"><b>Holding: no stars</b><span>test frame every 2 min</span></div></div>')
    glance = (card('Tonight', '<div class="ihead">' + badge('Waiting', 'warn') + '<b style="font-size:14px">Holding for clouds</b></div>'
                   '<div class="why">No stars in the last 5 frames (22:41). A test frame every 2 min; goes on when stars return. The mount is not moved.</div>'
                   '<div class="btnrow fill"><button class="stopm">Stop motion</button><button>Pause</button></div>'
                   '<div class="btnrow fill"><button>Skip target</button><button>More</button></div>', menu=False)
              + card('The night', strip(22.78, h=50, holding=(22.68, 22.8)) + '<dl class="kv"><dt>Now</dt><dd>' + num(1) + ' California, Ha 86 of 120</dd><dt>Next</dt><dd>flip 22:41 (after the hold)</dd><dt>Then</dt><dd>' + num(2) + ' Rosette at 23:40</dd></dl>', menu=False))
    p1 = phone('Glance', glance, '', 'Alert sent 22:42')
    pause = ('<div class="pop" style="position:relative;width:auto"><h4>Pause</h4><div class="why">The frame finishes and is kept. Tracking and guiding are kept.</div>'
             '<div class="btnrow fill"><button>Pause</button></div><div class="btnrow" style="gap:8px"><span class="why">or until</span>' + inp('01:30') + '<button class="new" style="flex:1">Pause until 01:30</button></div></div>')
    run = (card('Run', strip(22.23, h=50) + tgt_card('cal', state='run').replace('padding-left:32px', 'padding-left:0') + tgt_card('ros').replace('padding-left:32px', 'padding-left:0')
                + '<div class="why">Read only. The night is changed on an iPad or a laptop.</div>', menu=False))
    run = run.replace('<span class="why">NGC 1499</span>', '').replace('<span class="why">NGC 2244</span>', '')
    run = run.replace('class="blk"', 'class="blk" style="grid-template-columns:34px 1fr 82px;padding-left:0;font-size:12px"').replace('<span class="n"><span class="goal">', '<span class="n" style="display:none"><span class="goal">')
    rbc = runbar('Running', 'run', 'California &#183; Ha 85/120', 'next: Rosette 23:40', '<button>Pause</button><button class="stopm">Stop</button>').replace('Stop</button>', 'Stop motion</button>')
    p2 = phone('Run', run + pause, rbc, 'Nothing needs you.')
    body = '<div style="padding:10px 22px">' + p1 + p2 + '</div>'
    notes = """<h2>Phone: status and the rescue set only</h2><ul>
<li>Glance holds Stop motion first, then Pause, Skip target, More (End the night, Park, Abort): the run bar's set in the same order (rule 8). No setting of the sequencer is on the phone.</li>
<li>Pause until is offered on the phone too (it is the run bar's Pause).</li>
<li>Run is the night read only: strip, targets, progress; "The night is changed on an iPad or a laptop."</li></ul><p>Cost: <b>S</b>.</p>"""
    write('13-phone.html', 'Phone: holding for clouds, Pause until, the night read only', body, notes)
    pages_shots.append(('13-phone', 2))

# ---- 01 the settings map (board)
MAP = [
  ('Every night (the simple view)', [
    ('Targets of the night, their order', 'Plan &gt; Plan tab (rows, drag, menu); add with <i>Add to the night</i> on the Target tab', 'l1', 'built'),
    ('Filters of a target (preset)', 'Inspector &gt; target &gt; Preset', 'l1', 'built (buttons; becomes a select)'),
    ('Seconds, Frames, Gain per filter', 'Inspector &gt; target &gt; the selected filter&#39;s box', 'l1', 'built (table)'),
    ('Goal across nights (h) per filter', 'Inspector &gt; target &gt; the selected filter&#39;s box', 'l1', 'held branch (fold): move'),
    ('Start of a target: as soon as possible, at a time, or when above N&deg;', 'Inspector &gt; target', 'l1', 'to build'),
    ('End of a target (when done, next start, time, altitude)', 'Inspector &gt; target', 'l1', 'built'),
    ('Plan picker, night picker', 'Plan and Sequence toolbars', 'l1', 'built')]),
  ('Sometimes (Advanced of the target)', [
    ('Lowest altitude', 'Inspector &gt; target &gt; Advanced', 'l2', 'built'),
    ('Moon at least (&deg;)', 'Inspector &gt; target &gt; Advanced', 'l2', 'built; enforced while running: to build'),
    ('Moon at most lit (%)', 'Inspector &gt; target &gt; Advanced', 'l2', 'to build'),
    ('Centre on the target after the Go to', 'Inspector &gt; target &gt; Advanced', 'l2', 'built'),
    ('Sky angle (rotator)', 'Inspector &gt; target &gt; Advanced', 'l2', 'built (the Frame tab&#39;s framing writes this same field; the copy on Plan&#39;s Target card goes)'),
    ('Autofocus at the start of this target', 'Inspector &gt; target &gt; Advanced', 'l2', 'built'),
    ('Filters in turn or one after another; Rounds', 'Inspector &gt; target &gt; Advanced', 'l2', 'built (simple view today: move)'),
    ('Offset, Bin of a filter', 'Inspector &gt; target &gt; Advanced (of the selected filter)', 'l2', 'stored, not applied: to build'),
    ('If it fails: Then, Tries, Wait between (target)', 'Inspector &gt; target &gt; Advanced', 'l2', 'Then built; tries: to build'),
    ('Note', 'Inspector &gt; target &gt; Advanced', 'l2', 'built')]),
  ('The whole night (Start, End, All night steps)', [
    ('Begin of the night: when dark, or at a time', 'Inspector &gt; Start', 'l1', 'to build'),
    ('Cool the camera to', 'Inspector &gt; Start', 'l1', 'built'),
    ('Dark means: the Sun N&deg; below (with Begin: when dark)', 'Inspector &gt; Start', 'l1', 'built'),
    ('Open the cover', 'Inspector &gt; Start', 'l1', 'server only: to wire'),
    ('Ends when the Sun is / at a time', 'Inspector &gt; End', 'l1', 'built'),
    ('Then: Park, Send home, Tracking off, Nothing', 'Inspector &gt; End', 'l1', 'built'),
    ('Switch the cooler off', 'Inspector &gt; End', 'l1', 'built'),
    ('Close the cover', 'Inspector &gt; End', 'l1', 'server only: to wire'),
    ('Flats with the panel', 'Inspector &gt; End &gt; Advanced', 'l2', 'to build'),
    ('Sky flats (the mount goes to the zenith)', 'Inspector &gt; End &gt; Advanced', 'l2', 'to build'),
    ('Switch the box off after the park', 'Inspector &gt; End &gt; Advanced', 'l2', 'to build'),
    ('Guide during the run', 'Inspector &gt; All night', 'l1', 'to build'),
    ('Dither every N frames', 'Inspector &gt; All night', 'l1', 'built per target: move'),
    ('Dither distance, settle', 'Inspector &gt; All night &gt; Advanced', 'l2', 'built per target: move'),
    ('Autofocus every N min / N frames / on filter change / on temperature &deg;C', 'Inspector &gt; All night', 'l1', 'every N frames built; the rest to build'),
    ('Re-centre every N min beyond N&prime;', 'Inspector &gt; All night', 'l1', 'to build (30 min, 1&prime;)'),
    ('Clouds: hold and alert', 'Inspector &gt; All night', 'l1', 'to build (said only today)'),
    ('Test frame while holding, every', 'Inspector &gt; All night &gt; Advanced', 'l2', 'to build'),
    ('Flip: minutes after the meridian', 'Inspector &gt; All night', 'l1', 'built (own step: move)'),
    ('Centre again after the flip; settle after the flip', 'Inspector &gt; All night &gt; Advanced', 'l2', 'built'),
    ('If a step fails (plan default): Then', 'Inspector &gt; All night', 'l1', 'built'),
    ('Tries, wait between (plan default)', 'Inspector &gt; All night &gt; Advanced', 'l2', 'to build'),
    ('Guide stars lost: after N min, keep exposing / wait / skip target', 'Inspector &gt; All night &gt; Advanced', 'l2', 'to build')]),
  ('At the moment of the run', [
    ('Unpark before the first Go to (only when parked)', 'Start the night sheet', 'l1', 'to build'),
    ('If interrupted: Wait for me / Go back to the plan', 'Start the night sheet', 'l1', 'built'),
    ('Warnings read', 'Start the night sheet; Check from the toolbar', 'l1', 'built'),
    ('Pause, Pause until a time, Resume', 'Run bar (and phone Glance)', 'l1', 'Pause built; until: to build'),
    ('Skip target, End the night, Park, Abort, Stop motion', 'Run bar, its More', 'l1', 'built'),
    ('Resume after a power cut', 'Run bar &gt; Resume&#8230; sheet', 'l1', 'built in parts'),
    ('Edit while running (with Undo)', 'the same Inspector', 'l1', 'built')]),
  ('Once per rig (Equipment)', [
    ('Focus offsets per filter: use, learn, same-focus groups, forget', 'Equipment &gt; Focuser', 'l3', 'to build'),
    ('Autofocus method: points, step, exposure, filter, backlash', 'Equipment &gt; Focuser &gt; Advanced', 'l3', 'built in parts'),
    ('Guide camera, guide with which camera, calibration', 'Equipment &gt; Guide camera', 'l3', 'built'),
    ('Filter names per slot', 'Equipment &gt; Filter wheel', 'l3', 'built'),
    ('Rotator sky angle offset (per serial)', 'Equipment &gt; Rotator', 'l3', 'built'),
    ('Meridian limits of the mount, park position', 'Equipment &gt; Mount', 'l3', 'built'),
    ('Darks and flats library, Polar alignment', 'Equipment &gt; Before the night', 'l3', 'built')]),
  ('Once per box (Settings, the gear)', [
    ('Site and clock (twilight, altitudes)', 'Settings &gt; Site and clock', 'l3', 'built'),
    ('Plate solve index files', 'Settings &gt; Sky', 'l3', 'built'),
    ('Alerts to the phone (hold, needs you, night done)', 'Settings &gt; Alerts', 'l3', 'built'),
    ('Capture drive', 'Settings &gt; Storage', 'l3', 'built'),
    ('Camera reconnect after a drop', 'none: always on in a plan run', '', 'to build (no setting)')]),
]

def p01():
    lay = ('<div class="lay">'
           '<div class="spec"><h2><span class="lv l1">1</span>Every night</h2><p>What a beginner sees: a target&#39;s preset, its filters (seconds, frames, gain, goal), start and end. Start and End steps. Start the night.</p><ul><li>Plan: Inspector tab</li><li>Sequence: the Night + Inspector</li></ul></div>'
           '<div class="spec"><h2><span class="lv l2">2</span>Sometimes</h2><p>One Advanced fold per Inspector, its closed line says what is inside.</p><ul><li>target: limits, Moon, centre, angle, offset, bin, if it fails</li><li>All night: dither, flip, retries, unguided</li></ul></div>'
           '<div class="spec"><h2><span class="lv l1">1</span>All night</h2><p>The rules for every target, said once, with defaults. Shown as a sentence on the Night.</p><ul><li>guiding, dither, autofocus, re-centre, clouds, flip, if a step fails</li></ul></div>'
           '<div class="spec"><h2><span class="lv l1">1</span>At the run</h2><p>Questions of the moment, never stored in the plan.</p><ul><li>Start the night sheet: unpark, if interrupted</li><li>Run bar: Pause (until), Skip, End, Abort, Park, Stop motion</li></ul></div>'
           '<div class="spec"><h2><span class="lv l3">3</span>Set once</h2><p>The rig and the box, never per plan.</p><ul><li>Equipment: focus offsets, autofocus method, guiding, wheel, rotator, mount</li><li>Settings: site, solver, alerts, storage</li></ul></div></div>')
    rows = ''
    for g, items in MAP:
        rows += f'<tr class="g"><td colspan="4">{g}</td></tr>'
        for s, w, l, b in items:
            lvn = {'l1': 'simple', 'l2': 'Advanced', 'l3': 'set once', '': '&mdash;'}[l]
            rows += f'<tr><td>{s}</td><td>{w}</td><td><span class="lv {l}">{lvn}</span></td><td>{b}</td></tr>'
    beginner = ('<div class="bgrid two"><div class="spec"><h2>A beginner&#39;s night: 4 taps</h2><p>1. Search "California", <b>Add to the night</b> (preset from the wheel and the Moon). 2. Search "Rosette", <b>Add to the night</b>. 3. <b>Start the night</b>. 4. Read the sheet, <b>Start the night</b>. Everything else is a default said in words on the Night: cool to &minus;10 &deg;C, wait for dark, centre at each start, guide if a guide camera is there, autofocus every 60 min and at 1 &deg;C, re-centre every 30 min beyond 1&prime;, hold for clouds, flip 5 min after, park and cooler off at the end.</p></div>'
                '<div class="spec"><h2>Rules that keep it one place</h2><p>One editor (the Inspector) in two hosts. A rule for the whole night lives in All night only (no per-target copy on screen; the server may keep per-target values for the API). A thing of the rig lives in Equipment, of the box in Settings. A question of the moment is asked at Start or on the run bar and is not stored in the plan. A greyed control is dashed with its reason and its way out; nothing is hidden for a missing device except the rotator rail button.</p></div></div>')
    board = (f'<div class="boardw"><h1 style="font-size:19px;margin:0">Where every sequencer setting lives</h1><p class="sub" style="color:var(--muted);margin:0">Exactly one place each. Level: <span class="lv l1">simple</span> seen without opening anything, <span class="lv l2">Advanced</span> behind the one fold, <span class="lv l3">set once</span> in Equipment or Settings.</p>'
             f'{lay}{beginner}<table class="maptbl"><tr><th>Setting</th><th>The one place</th><th>Level</th><th>Today</th></tr>{rows}</table></div>')
    notes = '<p>The same table is in the README. Counted: ' + str(sum(len(i) for _, i in MAP)) + ' settings and actions.</p>'
    write('01-settings-map.html', 'Where every setting lives', board, notes)

def p_index():
    items = [(f, n) for f, n in NAV[1:]]
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in items)
    body = (f'<div class="boardw"><h1 style="font-size:20px;margin:0">Deep sky: the sequencer settings and the plan, 2026-12-23</h1>'
            '<p style="color:var(--muted);margin:0">Approved by the owner on 2026-12-23. iPad landscape 1180 x 820 unless said; built on the approved 2026-12-22 language (no new colour, radius or style). Tonight&#39;s rig (Askar V80, ASI2600MM, AM5, EFW 7, CAA, EAF, ASI462MM guide camera on a 32/120 guide scope) with California and Rosette; times after 17:14 are fictitious. Dashed ember outlines mark what is to be built (button at the foot).</p>'
            f'<div class="map-index">{cards}</div></div>')
    html = _page('Sequencer mockups', body, '').replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is to be built</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, 'index.html'), 'w').write(html)

for fn in (p01, p02, p03, p04, p05, p06, p07, p08, p09, p10, p11, p12, p13, p_index):
    fn()

print('written', len(pages_shots) + 2, 'pages')

# the settings-to-place table of the README is written from MAP (one source)
import re, html as _h
def _md(x):
    x = re.sub(r'<[^>]+>', '', x)
    return _h.unescape(x).replace('|', '/')
LVN = {'l1': 'simple', 'l2': 'Advanced', 'l3': 'set once', '': '-'}
tbl = ['| Setting | The one place | Level | Today |', '|---|---|---|---|']
for g, items in MAP:
    tbl.append(f'| **{_md(g)}** | | | |')
    for s_, w_, l_, b_ in items:
        tbl.append(f'| {_md(s_)} | {_md(w_)} | {LVN[l_]} | {_md(b_)} |')
rp = os.path.join(HERE, 'README.md')
if os.path.exists(rp):
    r = open(rp).read()
    r = re.sub(r'<!-- table -->.*<!-- /table -->', '<!-- table -->\n' + '\n'.join(tbl) + '\n<!-- /table -->', r, flags=re.S)
    open(rp, 'w').write(r)
