# Generates the 2026-12-22 visual mockups (self-contained HTML). python3 gen.py
import os, random, math
from lib import *
import lib, spec_draw as sd, look
lib.EXT_CSS += look.LOOK_CSS
lib.RIGS['newton'] = lambda: sd.render(sd.NEWTON)

OUT = HERE
NAV = [('index.html', 'Index'), ('00-language.html', 'Language'), ('01-approved-vs-built.html', 'Approved vs built'),
       ('02-topbar.html', 'Top bar'), ('03-equipment.html', 'Equipment'), ('04-equipment-sct.html', 'Equipment, C11'),
       ('05-equipment-readiness.html', 'Equipment, alternative'), ('06-optical-setup.html', 'Optical setup form'),
       ('07-monitor.html', 'Monitor'), ('08-monitor-focus.html', 'Monitor, Focus assist'), ('09-review.html', 'Review'),
       ('10-logs.html', 'Logs')]
def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def below(cur, title, html):
    return f'<section class="below"><h1>{title}</h1>{nav(cur)}{html}</section>'

def write(name, html):
    open(os.path.join(OUT, name), 'w').write(html)

RUN_IDLE = runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 04:40', '1 California Nebula, then 2 Rosette Nebula · ends with Park',
                  '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')
RUN_RUNNING = runbar('Running', 'run', '1 California Nebula · Ha 85 of 120', 'Ends 04:40 · next: 2 Rosette Nebula at 23:40',
                     '<button>Pause</button><button>More</button><button class="stopm">Stop motion</button>', prog=71)

# ======================================================================= Equipment
W, H = 710, 470
TOP_X = [6, 181, 356, 534]; TOP_Y = 8; BOT_Y = 396; CH = 66

def co(title, icon, b, s, m, sel=False, ghost=False):
    return (f'<div class="co {"sel" if sel else ""} {"ghost" if ghost else ""}" style="left:{{x}}px;top:{{y}}px">'
            f'<div class="t">{ic(icon, "s")}{title}{b}</div><div class="s">{s}</div><div class="m">{m}</div></div>')

def rig_panel(d, items, sel, extra_html=''):
    """items: list of (part, row, col, html-with-{x}{y})"""
    ox, oy, s = d.fit(W, BOT_Y - TOP_Y - CH - 20, 4)
    oy += TOP_Y + CH + 10
    body = d.svg(ox, oy, s, sel)
    lead = ''; boxes = ''
    for part, row, col, html in items:
        x = TOP_X[col]; y = TOP_Y if row == 0 else BOT_Y
        boxes += html.replace('{x}', str(x)).replace('{y}', str(y))
        if part in d.anch:
            ax, ay = d.anch[part]; ax = ox + ax * s; ay = oy + ay * s
            bx = x + 84; by = y + CH if row == 0 else y
            c = 'sel' if part == sel else ''
            lead += f'<path class="cl {c}" d="M{bx} {by} L{ax:.1f} {ay:.1f}"/><circle class="ca {c}" cx="{ax:.1f}" cy="{ay:.1f}" r="3.2"/>'
    cov = d.anch.get('cover')
    tag = ''
    if cov:
        tx = ox + cov[0] * s; ty = oy + cov[1] * s
        tag = f'<span class="dimtag" style="left:{tx-30:.0f}px;top:{ty+6:.0f}px">No flat cover</span>'
    svg = f'<svg viewBox="0 0 {W} {H}">{body}{lead}</svg>'
    return f'<div class="rigwrap" style="width:{W}px;height:{H}px;flex:none">{svg}{boxes}{tag}{extra_html}</div>'

def temp_curve(w=340, h=58):
    # 16:00 .. 18:30: 45 C down to 0 C in six minutes, then flat (power 83 %)
    vals = []
    r = random.Random(4)
    for i in range(151):
        t = i
        v = 45 if t < 2 else max(0, 45 - (t - 2) * 7.5)
        vals.append(v + (r.gauss(0, .15) if v < 1 else 0))
    pl = series(vals, w, h, -3, 48, 'stroke="var(--info)" stroke-width="1.6"')
    pw = series([0 if i < 2 else (100 if i < 8 else 83 + random.Random(i).gauss(0, 1.2)) for i in range(151)], w, h, -5, 160, 'stroke="var(--faint)" stroke-width="1" stroke-dasharray="3 3"')
    return f'<div class="plot" style="height:{h}px"><svg viewBox="0 0 {w} {h}">{pl}{pw}<text x="{w-4}" y="12" text-anchor="end" fill="var(--faint)" font-size="10">since 16:00</text></svg></div>'

def insp_camera():
    return f"""<section class="card grow" style="overflow:hidden"><header><h3>Camera</h3>{badge('Ready','ok')}<span class="menu">⋯</span></header>
<div class="bd">
<div style="display:flex;align-items:center;gap:8px">{ic('camera')}<div><b>ZWO ASI2600MM Pro</b><div class="why">USB 3 · 6248 × 4176 · 3.76 µm</div></div></div>
<div class="sep"></div>
<div class="meter-row">{ring('0.0 °C', .83, '83 % power', 104)}
<div style="display:flex;flex-direction:column;gap:8px;flex:1">
<div class="sw on"><span class="tr"></span>Cooler</div>
<div class="field">Target<div class="btnrow"><button>−</button><span class="inp" style="width:72px;justify-content:center">0 °C</span><button>+</button></div></div>
</div></div>
{temp_curve()}
<div class="legend"><span><i style="border-color:var(--info)"></i>sensor °C</span><span><i class="d" style="border-color:var(--faint)"></i>cooler power</span></div>
<div class="sep"></div>
<div style="display:flex;align-items:center;gap:8px"><b style="font-size:13px">Gain 100 · Offset 50 · 16-bit</b><span style="margin-left:auto">{badge('Matches darks','ok')}</span></div>
<div class="why">Darks 60 s and 120 s, 0 °C, gain 100, offset 50, made today 16:32 and 17:14.</div>
<details class="adv"><summary>Advanced<span>gain, offset, USB 60 %, 16-bit</span></summary></details>
<div class="btnrow" style="margin-top:auto"><button class="ghost">Disconnect</button></div>
</div></section>"""

def task_tiles(running=False):
    pol = f'<svg width="44" height="44" viewBox="-30 -30 60 60"><circle r="26" fill="none" stroke="var(--line)"/><circle r="14" fill="none" stroke="var(--line)"/><circle r="4" fill="none" stroke="var(--line)"/><path d="M-30 0H30M0 -30V30" stroke="var(--line-soft)"/><text y="4" text-anchor="middle" fill="var(--faint)" font-size="9">?</text></svg>'
    vc = '<svg width="44" height="36" viewBox="0 0 62 50"><path d="M4 6 C18 44 44 44 58 6" fill="none" stroke="var(--line)" stroke-dasharray="3 3"/><path d="M4 46H58" stroke="var(--line-soft)"/></svg>'
    dk = ''.join(f'<rect x="{6+i*5}" y="{6+i*5}" width="34" height="34" rx="2" style="fill:var(--bg)" stroke="var(--ok)" stroke-opacity="{.4+i*.2}"/>' for i in range(3))
    dk = f'<svg width="44" height="44" viewBox="0 0 62 62">{dk}</svg>'
    if running:
        P1, P2, A1, A2, DIS = '1′ 24″ at 18:31', 'Held while running', '19:58 · HFR 2.9 px', 'Next: about 21:30', 'disabled'
        PB = AB = badge('Done', 'ok')
    else:
        P1, P2, A1, A2, DIS = 'Not measured yet', 'Needs stars, 18:40', 'Not run tonight', 'Focuser 4.1 °C', ''
        PB = AB = badge('To do', 'need')
    return f"""<section class="card" style="flex:none"><header><h3>Before the night</h3><span class="why" style="margin-right:8px">Each opens beside the live view</span></header>
<div class="bd" style="padding-top:0"><div class="tasks">
<div class="tile"><div class="pv">{dk}</div><div class="tt"><b>Darks and flats</b><span>60 s, 120 s · 0 °C</span><span>Flats: in the morning</span><div class="btnrow"><button>Open</button>{badge('Done','ok')}</div></div></div>
<div class="tile"><div class="pv">{pol}</div><div class="tt"><b>Polar alignment</b><span>{P1}</span><span>{P2}</span><div class="btnrow"><button {DIS}>Start</button>{PB}</div></div></div>
<div class="tile"><div class="pv">{vc}</div><div class="tt"><b>Autofocus</b><span>{A1}</span><span>{A2}</span><div class="btnrow"><button {DIS}>Start</button>{AB}</div></div></div>
</div></div></section>"""

def equipment_refractor(red=False):
    d = rig_refractor()
    items = [
        ('optics', 0, 0, co('Optics', 'optics', badge('In use', ''), 'Askar V80 + 0.8× reducer', '384 mm · f/4.8 · 2.02″/px')),
        ('guide', 0, 1, co('Guider', 'guide', badge('Ready', 'ok'), 'ASI462MM on 32/120', '4.98″/px · 1 s · gain 100')),
        ('rotator', 0, 2, co('Rotator', 'rotator', badge('Ready', 'ok'), 'ZWO CAA', dial(159, 20) + 'sky angle 159.1°')),
        ('wheel', 0, 3, co('Filters', 'wheel', badge('Ready', 'ok'), 'ZWO EFW · 7 slots', wheelring(['L','R','G','B','Ha','S','O'], 'Ha', 20) + 'Ha now · L R G B Ha S O')),
        ('mount', 1, 0, co('Mount', 'mount', badge('Ready', 'ok'), 'ZWO AM5 · USB', 'Tracking off · Star rate')),
        ('box', 1, 1, co('The box', 'box', badge('Tight', 'need'), 'SD card · no drive', '<span class="space" style="width:56px;flex:none"><i style="width:79%;background:var(--warn)"></i></span>268 fit · plan 210')),
        ('focuser', 1, 2, co('Focuser', 'focuser', badge('Ready', 'ok'), 'ZWO EAF · 12 480', '4.1 °C · autofocus not run')),
        ('camera', 1, 3, co('Camera', 'camera', badge('Ready', 'ok'), 'ASI2600MM Pro', f'{ic("thermo","s")}0.0 °C · 83 % power', sel=True)),
    ]
    panel = rig_panel(d, items, 'camera')
    head = f"""<header><h3>Askar V80 + reducer</h3><span class="why">7 devices · drawing: refractor</span>
<div class="seg" style="margin-left:8px"><button class="on">Picture</button><button>List</button></div><span class="menu">⋯</span></header>"""
    ws = f"""<div class="ws"><div class="col"><section class="card" style="flex:none">{head}{panel}</section>{task_tiles()}</div>
<div class="col">{insp_camera()}</div></div>"""
    return device(topbar(), 'equipment', ws, RUN_IDLE, statbar('Saving to the SD card (no drive): room for about 268 frames; the plan takes 210.', 'warn'), pip='equipment')

notes_eq = """
<h2>What it is for</h2><p>See the whole rig at a glance, as it stands on the mount, and fix the one part that is not ready; the evening's tasks sit in their own row underneath.</p>
<h2>What changes from the build</h2><ul>
<li>The list of 10 rows (half the screen, each row a sentence) becomes a <b>line drawing of this rig</b>, drawn from the optical setup (refractor, SCT, Maksutov, Newtonian). Each device is a <b>callout</b> on the part where it really sits: state badge, one line, one meter (cooler ring, wheel ring with the current filter, rotator dial, storage bar). The callout's leader ends on the part; the selected part is drawn in orange.</li>
<li><b>Tasks get their own row</b> ("Before the night"): three tiles with a small picture each (darks stack, polar bullseye, V-curve), one secondary button each. They open as the task sheet beside the live view (K7c #1033), not in the Inspector.</li>
<li><b>The Inspector gets room</b>: 372 px for one device, with a picture-first summary (cooler ring + temperature since 16:00) and the camera settings checked against the darks ("Matches darks"). Tonight the camera sat at gain 299 / offset 12 from the Sun and nothing said so; here a mismatch turns that badge amber with a one-tap fix.</li>
<li><b>The Pi is a device</b> ("The box"): tonight the drive was pulled and the frames went to the SD card. Its callout says how many frames still fit against the plan.</li>
<li><b>Picture | List</b>: the list stays one tap away (screen readers, very small screens, a rig with no drawing).</li>
<li>Absent devices: the flat cover is a dashed outline in front of the dew shield, not a row; a rotator that is absent has no callout (rule of ADR 0045).</li></ul>
<p>Controls at 1180 × 820: 8 callouts, Picture/List (2), 3 task buttons, Inspector 6 = <b>19</b> (built: 63).</p>"""

write('03-equipment.html', page('Equipment: the rig, drawn', equipment_refractor(), below('03-equipment.html', 'Equipment: the rig, drawn (refractor, before the night, 18:31)', notes_eq)))

# ---- SCT variant with Focuser selected
def vcurve(w=340, h=110, pts=None, best=12480):
    pts = pts or [(12200, 3.6), (12280, 3.0), (12360, 2.5), (12440, 2.15), (12520, 2.12), (12600, 2.45), (12680, 2.95), (12760, 3.5)]
    xs = [p[0] for p in pts]; lo, hi = min(xs) - 40, max(xs) + 40
    ys = [p[1] for p in pts]; ylo, yhi = min(ys) - .3, max(ys) + .2
    X = lambda v: 10 + (w - 20) * (v - lo) / (hi - lo); Y = lambda v: h - 14 - (h - 26) * (v - ylo) / (yhi - ylo)
    dots = ''.join(f'<circle cx="{X(a):.1f}" cy="{Y(b):.1f}" r="3" fill="var(--info)"/>' for a, b in pts)
    bmin = min(ys); k = (max(ys) - bmin) / ((max(xs) - best) ** 2)
    fit = 'M' + ' L'.join(f'{X(v):.1f} {Y(bmin + k * (v - best) ** 2):.1f}' for v in range(int(lo) + 30, int(hi) - 30, 8))
    return (f'<div class="plot" style="height:{h}px"><svg viewBox="0 0 {w} {h}"><path d="{fit}" fill="none" stroke="var(--faint)" stroke-dasharray="4 3"/>{dots}'
            f'<path d="M{X(best):.1f} 6V{h-12}" stroke="var(--accent)"/><text x="{X(best)+4:.1f}" y="14" fill="var(--accent)" font-size="10.5">best {best:,}'.replace(',', ' ') +
            f'</text><text x="8" y="{h-3}" fill="var(--faint)" font-size="10">HFR by position · 18:40, Ha</text></svg></div>')

def insp_focuser():
    return f"""<section class="card grow" style="overflow:hidden"><header><h3>Focuser</h3>{badge('Ready','ok')}<span class="menu">⋯</span></header>
<div class="bd">
<div style="display:flex;align-items:center;gap:8px">{ic('focuser')}<div><b>ZWO EAF</b><div class="why">on the focuser's knob · 0 to 60 000 steps</div></div></div>
<div class="big"><b>31 260</b><span>steps · 3.2 °C</span></div>
<div class="btnrow fill"><button>−100</button><button>−10</button><button>+10</button><button>+100</button></div>
<div class="sep"></div>
<div style="display:flex;align-items:center;gap:8px"><b style="font-size:13px">Last autofocus</b><span class="why" style="margin-left:auto">19:58 · HFR 2.9 px</span></div>
{vcurve(340, 104, [(30860,4.6),(30960,4.0),(31060,3.45),(31160,3.0),(31260,2.92),(31360,3.15),(31460,3.6),(31560,4.2)], 31240).replace('Ha','L')}
<div class="why">Next: when the temperature drops 1 °C, or at 21:30.</div>
<details class="adv"><summary>Advanced<span>backlash 40, step size, reverse</span></summary></details>
<div class="btnrow" style="margin-top:auto"><button>Autofocus</button><button class="ghost">Disconnect</button></div>
</div></section>"""

def equipment_sct():
    d = rig_sct()
    items = [
        ('optics', 0, 0, co('Optics', 'optics', badge('In use', ''), 'C11 + 0.7× reducer', '1960 mm · f/7 · 0.40″/px')),
        ('guide', 0, 1, co('Guider', 'guide', badge('Guiding', 'run'), 'ASI462MM on 32/120', '0.71″ RMS · 1 s')),
        ('rotator', 0, 2, co('Rotator', 'rotator', badge('Ready', 'ok'), 'ZWO CAA', dial(212, 20) + 'sky angle 212.0°')),
        ('wheel', 0, 3, co('Filters', 'wheel', badge('Ready', 'ok'), 'ZWO EFW · 7 slots', wheelring(['L','R','G','B','Ha','S','O'], 'L', 20) + 'L now · L R G B Ha S O')),
        ('mount', 1, 0, co('Mount', 'mount', badge('Tracking', 'run'), 'ZWO AM5 · USB', 'West of the pier · flip 23:05')),
        ('box', 1, 1, co('The box', 'box', badge('Ready', 'ok'), 'Drive · 1.6 TB free', '<span class="space" style="width:56px;flex:none"><i style="width:8%;background:var(--ok)"></i></span>30 000+ frames')),
        ('focuser', 1, 2, co('Focuser', 'focuser', badge('Ready', 'ok'), 'ZWO EAF · 31 260', '3.2 °C · last 19:58', sel=True)),
        ('camera', 1, 3, co('Camera', 'camera', badge('Exposing', 'run'), 'ASI2600MM Pro', f'{ic("thermo","s")}−10.0 °C · 61 %')),
    ]
    panel = rig_panel(d, items, 'focuser')
    head = f"""<header><h3>C11 + 0.7× reducer</h3><span class="why">7 devices · drawing: SCT</span>
<div class="seg" style="margin-left:8px"><button class="on">Picture</button><button>List</button></div><span class="menu">⋯</span></header>"""
    tiles = task_tiles(running=True)
    ws = f"""<div class="ws"><div class="col"><section class="card" style="flex:none">{head}{panel}</section>{tiles}</div>
<div class="col">{insp_focuser()}</div></div>"""
    run = runbar('Running', 'run', '2 M 51 · L 14 of 40', 'Ends 04:10 · flip at 23:05', '<button>Pause</button><button>More</button><button class="stopm">Stop motion</button>', prog=35)
    return device(topbar('21:02', 21.03, rig='C11', sub='ASI2600MM · AM5', clock_note='Dark 18:52 – 06:31 · Moon 97 %'), 'equipment', ws, run, statbar('Nothing needs you.', 'ok'))

notes_sct = """<h2>Same screen, another optical setup</h2><p>The drawing follows the optical setup in use: here a C11 (280 mm, the tube is about 312 mm across and 610 mm long), drawn at its real proportions next to the same AM5, guide scope and imaging train. The guide scope looks small because it is. The callouts keep their places on the screen (top row: optics, guide, rotator, wheel; bottom row: mount, box, focuser, camera), so the eye learns one map whatever the telescope.</p>
<p>During a run the tasks are greyed with their reason under the dashed button ("Held while the night runs") and the badges say what each device does now (Guiding, Tracking, Exposing). The Inspector shows the Focuser: position as the big number, the nudge pad, and the last autofocus curve.</p>
<p>Fictitious night (M 51 with the C11) to show the second drawing; the Askar pages use tonight's real setup.</p>"""
write('04-equipment-sct.html', page('Equipment: C11 drawing', equipment_sct(), below('04-equipment-sct.html', 'Equipment with a C11 (SCT drawing, during a run)', notes_sct)))

# ---- Alternative B: readiness-first
def equipment_readiness():
    chain = [('optics', 'Optics', 'Askar V80 + 0.8× reducer', '384 mm · f/4.8', badge('In use', '')),
             ('rotator', 'Rotator', 'ZWO CAA', '159.1°', badge('Ready', 'ok')),
             ('wheel', 'Filter wheel', 'ZWO EFW', 'Ha · L R G B Ha S O', badge('Ready', 'ok')),
             ('focuser', 'Focuser', 'ZWO EAF', '12 480 · 4.1 °C', badge('Ready', 'ok')),
             ('camera', 'Camera', 'ASI2600MM Pro', '0.0 °C · gain 100', badge('Ready', 'ok'))]
    nodes = ''
    for i, (k, n, a, b, bd) in enumerate(chain):
        nodes += f"""<div class="row {'sel' if k=='camera' else ''}" style="position:relative;z-index:1">{ic(k)}<div class="nm"><b>{n}</b><span>{a} · {b}</span></div>{bd}</div>"""
    side = ''
    for k, n, a, bd in [('guide', 'Guide camera', 'ASI462MM on 32/120 · 4.98″/px', badge('Ready', 'ok')), ('mount', 'Mount', 'ZWO AM5 · USB · tracking off', badge('Ready', 'ok')), ('box', 'The box', 'SD card · 268 frames fit', badge('Tight', 'need'))]:
        side += f'<div class="row">{ic(k)}<div class="nm"><b>{n}</b><span>{a}</span></div>{bd}</div>'
    light = f"""<section class="card grow"><header><h3>The light path</h3><span class="menu">⋯</span></header><div class="bd" style="position:relative">
<div style="display:flex;align-items:center;gap:8px;color:var(--faint);font-size:12px">{ic('star','s')} Sky</div>
<div style="position:absolute;left:30px;top:24px;height:300px;border-left:2px solid var(--line)"></div>
{nodes}
<div class="sep"></div><div class="why">Beside the light path</div>{side}
<div class="dimtag" style="position:static">No flat cover · no rotator would simply leave its row out</div></div></section>"""
    steps = [('ok', 'Connect', 'Six devices, 15:40', 'check'), ('ok', 'Cool to 0 °C', 'Reached 16:06 at 83 %', 'check'),
             ('ok', 'Darks match', '60 s and 120 s, gain 100, offset 50', 'check'), ('need', 'Polar alignment', 'Needs stars: from 18:40', 'alert'),
             ('need', 'Autofocus', 'Not run tonight', 'alert'), ('', 'Plate solve a test frame', 'After the polar alignment', 'clock'),
             ('need', 'Room for the night', '268 frames fit; the plan takes 210', 'alert')]
    rows = ''
    for i, (k, n, s, g) in enumerate(steps):
        col = {'ok': 'var(--ok)', 'need': 'var(--warn)', '': 'var(--faint)'}[k]
        btn = '<button>Start</button>' if n in ('Polar alignment', 'Autofocus') else ('<button>Settings</button>' if n.startswith('Room') else '')
        rows += f"""<div class="row" style="min-height:54px"><span style="width:30px;height:30px;border-radius:50%;border:2px solid {col};display:grid;place-items:center;color:{col};flex:none">{ic(g,'s')}</span>
<div class="nm"><b>{n}</b><span>{s}</span></div>{btn}</div>"""
    ready = f"""<section class="card grow"><header><h3>Before the night</h3><span class="why" style="margin-right:8px">3 of 7 done · dark at 18:52</span></header>
<div class="bd"><div class="prog ok"><i style="width:43%"></i></div>{rows}</div></section>"""
    ws = f'<div class="ws" style="grid-template-columns:400px 1fr">{"<div class=col>" + light + "</div>"}<div class="col">{ready}</div></div>'
    return device(topbar(), 'equipment', ws, RUN_IDLE, statbar('Saving to the SD card (no drive): room for about 268 frames; the plan takes 210.', 'warn'))

notes_b = """<h2>Alternative: the light path and the evening's checklist</h2><p>For the owner to compare with the drawing. The devices are a schematic in the order the light meets them (sky, optics, rotator, filter wheel, focuser, camera), with guide camera, mount and the box beside it. The right half is not a task list but the evening as a checklist that fills itself in (connect, cool, darks match, polar, focus, plate solve, room for the night). Tapping a device opens the Inspector as a sheet over the checklist.</p>
<p><b>Cheaper</b> (S/M: no drawings, works for any telescope, any camera count) and closer to how the evening is lived, but less of a picture: the owner asked for something that is not "panels like other apps", and this is nearer to that.</p>"""
write('05-equipment-readiness.html', page('Equipment alternative', equipment_readiness(), below('05-equipment-readiness.html', 'Equipment, alternative B: the light path and the evening', notes_b)))

# ---- Optical setup form with the drawing type
def optical_form():
    thumbs = ''
    for k, n, sub in [('refractor', 'Refractor', 'lens in front'), ('sct', 'SCT', 'C8 to C14'), ('mak', 'Maksutov', 'SkyMax, MCT'), ('newton', 'Newtonian', 'side focuser')]:
        on = k == 'refractor'
        thumbs += f"""<button style="flex-direction:column;height:auto;padding:6px 4px 5px;gap:2px;flex:1;{'border-color:var(--accent);background:#211814' if on else ''}"><span style="width:104px;height:60px;display:block">{rig_thumb(k,104,60)}</span><b style="font-size:12.5px">{n}</b><span class="why">{sub}</span></button>"""
    thumbs += """<button style="flex-direction:column;height:auto;padding:6px 4px 5px;gap:2px;flex:1;border-style:dashed;border-color:var(--line)"><span style="width:104px;height:60px;display:grid;place-items:center;color:var(--faint);font-size:24px">+</span><b style="font-size:12.5px">My telescope</b><span class="why">with an assistant</span></button>"""
    d = rig_refractor(); prev, (ox, oy, s) = rig_svg(d, 420, 250, sel='optics', pad=10)
    dlg = f"""<div style="position:absolute;inset:0;background:var(--scrim,rgba(0,0,0,.72));z-index:8;display:grid;place-items:center">
<div class="card" style="width:1060px;height:640px;box-shadow:var(--shadow)"><header><h3 style="font-size:15px">Optical setup: Askar V80 + reducer</h3><span class="menu">✕</span></header>
<div class="bd" style="display:grid;grid-template-columns:1fr 420px;gap:16px;flex:1">
<div style="display:flex;flex-direction:column;gap:10px">
<div class="field">Name<span class="inp">Askar V80 + reducer</span></div>
<div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:8px"><div class="field">Aperture<span class="inp">80 mm</span></div><div class="field">Focal length<span class="inp">480 mm</span></div><div class="field">Reducer or Barlow<span class="inp sel">0.8×</span></div></div>
<div class="field">Camera<span class="inp sel">ZWO ASI2600MM Pro</span></div>
<div style="display:grid;grid-template-columns:auto 1fr;gap:12px"><div class="field">Used for<div class="seg"><button>Sun</button><button>Moon and planets</button><button class="on">Deep sky</button></div></div>
<div class="field">Guiding<div class="seg"><button class="on">Guide scope</button><button>Off-axis guider</button><button>None</button></div></div></div>
<div class="why" style="margin-top:-4px">Guide scope: 32 / 120 mm on the handle. An off-axis guider is drawn in the train before the filter wheel and guides at this setup's focal length.</div>
<div class="field">Drawing<div class="btnrow" style="flex-wrap:nowrap">{thumbs}</div><span class="why">Guessed from the name ("Askar V80" is a refractor). Change it if the guess is wrong, or make an exact one of your telescope with an AI assistant.</span></div>
<details class="adv"><summary>Drawing size<span>tube 100 mm × 430 mm, from the aperture</span></summary></details>
</div>
<div style="display:flex;flex-direction:column;gap:8px"><div class="why">Preview, as Equipment will draw it</div>
<div class="plot" style="height:250px;background:var(--bg)">{prev}</div>
<div class="big"><b>384 mm</b><span>f/4.8 · 2.02″/px · field 3.5° × 2.3°</span></div>
<div class="why">The drawing is a side view at real proportions: aperture and focal length set the tube, the connected devices set the train (rotator, wheel, focuser motor, camera, guide scope).</div>
<div class="btnrow" style="margin-top:auto;justify-content:flex-end"><button class="ghost">Cancel</button><button class="pri">Save and use</button></div></div>
</div></div></div>"""
    base = equipment_refractor()
    return base.replace('</div><div class="runbar">', dlg + '</div><div class="runbar">', 1).replace('<div class="dev ipadl touch">', '<div class="dev ipadl touch" style="position:relative">', 1)

notes_form = """<h2>Where the drawing type is chosen</h2><p>In the optical setup itself (Equipment > Optics > the setup), one field "Drawing" with four pictures: Refractor, SCT, Maksutov, Newtonian. It is guessed from the name and the focal ratio when the setup is made (C11, C8, EdgeHD → SCT; SkyMax, Mak → Maksutov; f/4 and f/5 reflectors → Newtonian; otherwise refractor) and the person changes it with one tap. The proportions come from the aperture and the focal length; an optional "Drawing size" lets an unusual tube look right. A RASA or a Ritchey-Chrétien can come later as two more drawings; until then the SCT drawing stands in.</p>
<p>The modal's own primary ("Save and use") is the one filled button while it is open (rule 5 counts per state).</p>"""
write('06-optical-setup.html', page('Optical setup form', optical_form(), below('06-optical-setup.html', 'Optical setup: choosing the drawing', notes_form)))

# ======================================================================= Monitor
def night_strip(now=22.23, h=58, w=332):
    def X(t):
        t = t + 24 if t < 12 else t
        return (t - 18) / 12.5 * 100
    bars = (f'<i style="left:{X(18.92):.1f}%;width:{X(23.5)-X(18.92):.1f}%;background:var(--c1)">1 California</i>'
            f'<i style="left:{X(23.67):.1f}%;width:{X(4.67)-X(23.67):.1f}%;background:var(--c2)">2 Rosette</i>')
    af = ''.join(f'<span style="position:absolute;top:30px;left:{X(t):.1f}%;width:2px;height:6px;background:var(--info)"></span>' for t in (18.67, 19.97, 21.52, 22.52, 1.0, 2.5))
    cl = f'<span style="position:absolute;top:2px;left:{X(20.68):.1f}%;color:var(--warn);font-size:10px">▲</span>'
    return f"""<div class="night" style="height:{h}px"><div class="bars">{bars}</div>{af}{cl}
<div class="flip" style="left:{X(22.68):.1f}%"></div><div class="now" style="left:{X(now):.1f}%"></div>
<span class="lab" style="left:4px">18:00</span><span class="lab" style="left:{X(0):.1f}%">00:00</span><span class="lab" style="right:4px">06:30</span>
<div class="moon" style="background:linear-gradient(90deg,transparent,rgba(255,255,255,.35) 8%,rgba(255,255,255,.35) 92%,transparent)"></div></div>"""

def guide_plot(w=338, h=86):
    ra = walk(120, 5, .22, .7); de = walk(120, 6, .25, .72)
    z = f'<path d="M0 {h/2}H{w}" stroke="var(--line-soft)"/>'
    return (f'<div class="plot" style="height:{h}px"><svg viewBox="0 0 {w} {h}">{z}'
            + series(ra, w, h, -2, 2, 'stroke="var(--info)" stroke-width="1.4"')
            + series(de, w, h, -2, 2, 'stroke="var(--warn)" stroke-width="1.4" stroke-dasharray="4 2"')
            + f'<text x="4" y="11" fill="var(--faint)" font-size="10">±2″ · last 10 min</text></svg></div>')

def hfr_plot(w=338, h=96):
    r = random.Random(8); hfr = []; st = []
    for i in range(96):
        t = 19.0 + i * (3.2 / 96)
        base = 2.1 + .12 * ((t - 18.67) % 1.3)
        v = base + r.gauss(0, .04); s = 1450 + r.gauss(0, 35)
        if abs(t - 20.68) < .04 or abs(t - 21.97) < .03: v += 1.8; s -= 800
        hfr.append(v); st.append(s)
    bars = ''.join(f'<rect x="{4+i*(w-8)/96:.1f}" y="{h-6-(s/1600)*(h*.45):.1f}" width="{(w-8)/96-1:.1f}" height="{(s/1600)*(h*.45):.1f}" fill="var(--line)"/>' for i, s in enumerate(st))
    af = ''.join(f'<path d="M{4+(t-19)/3.2*(w-8):.1f} 4V{h-4}" stroke="var(--info)" stroke-dasharray="2 3"/>' for t in (19.97, 21.52))
    return (f'<div class="plot" style="height:{h}px"><svg viewBox="0 0 {w} {h}">{bars}{af}'
            + series(hfr, w, h * .62, 1.6, 4.2, 'stroke="var(--ok)" stroke-width="1.6"')
            + f'<text x="{4+(20.68-19)/3.2*(w-8):.0f}" y="{h*.18:.0f}" fill="var(--warn)" font-size="10" text-anchor="middle">cloud?</text></svg></div>')

def chip(html, cls=''):
    return f'<span class="chip {cls}">{html}</span>'

def ring_small(frac, size=20):
    rr = size / 2 - 2.5; c = 2 * math.pi * rr
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 {size} {size}"><circle cx="{size/2}" cy="{size/2}" r="{rr}" fill="none" style="stroke:var(--line-soft)" stroke-width="3"/>'
            f'<circle cx="{size/2}" cy="{size/2}" r="{rr}" fill="none" stroke="var(--accent)" stroke-width="3" stroke-dasharray="{c*frac:.1f} {c:.1f}" transform="rotate(-90 {size/2} {size/2})"/></svg>')

def monitor_running():
    pw, ph = 738, 520
    pic = picture(pw, ph, 'california', seed=3, uid='mon')
    film = ''
    for i, n in enumerate(range(73, 86)):
        out = n == 79
        cls = 'out' if out else ('now' if n == 85 else '')
        film += f'<div class="fr {cls}"><div class="th">{picture(116, 80, "california", seed=3, uid=f"f{n}", nstars=50, cloud=.85 if out else 0)}</div><div class="q"></div>{n}</div>'
    pic_card = f"""<section class="card grow"><header><h3>Live view</h3>
<div class="seg"><button class="on">Follows the run</button><button>Focus assist</button></div><span class="menu">⋯</span></header>
<div class="pic">{pic}
<div class="ov" style="left:10px;top:10px">{chip(num(1)+'<b>California Nebula</b>','acc')}{chip(ring_small(.72)+fl('Ha')+' 85 of 120 · 120 s')}</div>
<div class="ov" style="right:10px;top:10px">{chip('HFR 2.3 px')}{chip('1 480 stars')}</div>
<div class="ov" style="left:10px;bottom:10px">{chip(ic('thermo','s')+'0.0 °C · 83 %')}{chip(ic('guide','s')+'0.62″')}{chip(ic('flip','s')+'Flip 22:41')}{chip(ic('drive','s')+'SD card: 125 frames left','warn')}</div>
</div>
<div class="film"><span class="lab">Last frames</span>{film}</div></section>"""
    pts = [(random.Random(i).gauss(0, .45), random.Random(i + 99).gauss(0, .5)) for i in range(70)]
    right = f"""<div class="col">
<section class="card"><header><h3>Tonight</h3><span class="why" style="margin-right:8px">22:14</span></header><div class="bd">{night_strip()}
<dl class="kv"><dt>Next</dt><dd>Autofocus at 22:31 · flip at 22:41</dd><dt>Then</dt><dd>{num(2)} Rosette at 23:40, S and O</dd></dl></div></section>
<section class="card"><header><h3>Guiding</h3>{badge('Guiding','run')}<span class="menu">⋯</span></header><div class="bd">{guide_plot()}
<div class="meter-row">{bullseye(pts, 70)}<div><div class="big"><b>0.62″</b><span>RMS</span></div><div class="why">RA 0.41 · Dec 0.47 · 1 s · star SNR 38</div><div class="legend"><span><i style="border-color:var(--info)"></i>RA</span><span><i class="d" style="border-color:var(--warn)"></i>Dec</span></div></div></div>
<div class="btnrow fill"><button>Pause guiding</button><button>Dither now</button></div></div></section>
<section class="card grow"><header><h3>Sky and focus</h3><span class="menu">⋯</span></header><div class="bd">{hfr_plot()}
<div class="legend"><span><i style="border-color:var(--ok)"></i>HFR</span><span><i style="border-color:var(--line);border-top-width:6px"></i>stars</span><span><i class="d" style="border-color:var(--info)"></i>autofocus</span></div>
<div class="why">Since 19:00 · 2 frames left out (cloud at 20:41 and 21:58)</div></div></section>
</div>"""
    ws = f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{pic_card}</div>{right}</div>'
    return device(topbar('22:14', 22.23), 'monitor', ws, RUN_RUNNING, statbar('Nothing needs you.', 'ok'))

notes_mon = """<h2>What it is for</h2><p>Watch the night without touching anything: what is being taken now, whether the sky and the guiding are good, and what happens next.</p>
<h2>What changes from the build</h2><ul>
<li><b>No camera controls under the picture.</b> Video/Still, exposure, Off/Auto/Faint, Histogram, Save 10 frames, Focus assist, Run a focus loop and two help lines go (rule 6: no Video/Still in deep sky). The one switch is the approved Monitor C one: <b>Follows the run | Focus assist</b> (next page).</li>
<li><b>Numbers live on the picture as chips</b>, from the approved mockup: target with its number and colour, the filter letter with a ring for the current exposure, HFR, stars; at the foot cooler, guiding, the flip and the space left (amber: the SD card).</li>
<li><b>A filmstrip of the last frames</b> replaces "Image history" (built: "has not counted a frame yet"). Each thumbnail has a quality bar; a left-out frame is amber and looks cloudy. A tap opens it in Review.</li>
<li><b>The Run state card goes</b> (rule 3: the run bar says it once). Its place is the approved <b>night strip</b>: numbered target bars, the now line, the flip (dotted), autofocus ticks, the cloud mark, the Moon band.</li>
<li><b>Guiding is a graph and a number</b> (approved): RA solid, Dec dashed (shape, not colour, for the red theme), a bullseye of the last 70 corrections, RMS as the one big number. Built showed the guide camera's noise picture.</li>
<li><b>Sky and focus</b>: HFR line over the star-count bars with autofocus marks; a cloud reads as a spike up and a dip down.</li></ul>
<p>Controls: 2 (switch) + 2 (guiding) + 13 thumbnails (one target each, counted as one list) = <b>5 + list</b> (built: 42).</p>"""
write('07-monitor.html', page('Monitor', monitor_running(), below('07-monitor.html', 'Monitor: the night watched (22:14, frame 85 of 120)', notes_mon)))

def monitor_focus():
    pw, ph = 738, 560
    pic = picture(pw, ph, 'california', seed=3, uid='mf', cloud=0)
    sx, sy = 452, 236
    star = '<svg viewBox="0 0 120 120">' + ''.join(f'<circle cx="60" cy="60" r="{r}" fill="#fff" opacity="{o}"/>' for r, o in ((26, .05), (18, .1), (11, .25), (7, .55), (4, 1))) + '</svg>'
    prof = ''.join(f'{8+i*3:.0f},{70-58*math.exp(-((i-20)/5.2)**2):.1f} ' for i in range(41))
    pic_card = f"""<section class="card grow"><header><h3>Live view</h3>
<div class="seg"><button>Follows the run</button><button class="on">Focus assist</button></div><span class="menu">⋯</span></header>
<div class="pic">{pic}
<div style="position:absolute;left:{sx-16}px;top:{sy-16}px;width:32px;height:32px;border:1.5px solid var(--accent);z-index:2"></div>
<div style="position:absolute;right:12px;top:56px;width:200px;z-index:2;background:var(--map-btn);border:1px solid var(--line);border-radius:10px;padding:8px;display:flex;flex-direction:column;gap:6px">
<div class="picbox" style="height:120px">{star}</div>
<svg viewBox="0 0 136 76" style="width:100%;height:60px"><polyline points="{prof}" fill="none" stroke="var(--info)" stroke-width="1.5"/><path d="M4 72H132" stroke="var(--line)"/></svg>
<div style="font-size:12px"><b>HFR 2.9 px</b> · FWHM 6.1″ · peak 61 %</div></div>
<div class="ov" style="left:10px;top:10px">{chip(fl('Ha')+' 5 s · bin 2')}{chip('86 stars')}{chip('HFR 2.9 px')}</div>
<div class="tbbar" style="right:10px;left:10px"><span>Focus score</span>
<svg viewBox="0 0 520 26" style="flex:1;height:26px">{series([3.6,3.4,3.3,3.1,3.0,2.95,2.9,2.92,3.0,2.94,2.9,2.88,2.9], 520, 26, 2.6, 3.8, 'stroke="var(--ok)" stroke-width="1.6"')}</svg><b>best 2.88</b></div>
</div></section>"""
    right = f"""<div class="col">
<section class="card"><header><h3>Focuser</h3>{badge('Ready','ok')}<span class="menu">⋯</span></header><div class="bd">
<div class="big"><b>12 480</b><span>steps · 4.1 °C</span></div>
<div class="btnrow fill"><button>−100</button><button>−10</button><button>+10</button><button>+100</button></div>
<button>Autofocus</button><div class="why">Autofocus runs on this filter (Ha) and saves the best position for it.</div></div></section>
<section class="card"><header><h3>Take frames</h3><span class="menu">⋯</span></header><div class="bd">
<div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:8px"><div class="field">Filter<span class="inp sel">Ha</span></div><div class="field">Exposure<span class="inp sel">5 s</span></div><div class="field">Frames<span class="inp">10</span></div></div>
<button>Take 10 frames</button><div class="why">Saved in Review under "Test frames"; nothing is added to the night.</div></div></section>
<section class="card grow"><header><h3>Tonight</h3><span class="why" style="margin-right:8px">18:40</span></header><div class="bd">{night_strip(18.67)}
<dl class="kv"><dt>Dark</dt><dd>from 18:52</dd><dt>First</dt><dd>{num(1)} California at 18:55, Ha 120 s</dd></dl></div></section></div>"""
    ws = f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{pic_card}</div>{right}</div>'
    return device(topbar('18:40', 18.67), 'monitor', ws, RUN_IDLE, statbar('Nothing needs you.', 'ok'))

notes_mf = """<h2>Focus assist (before the night, or paused)</h2><p>The other half of the approved Monitor C switch: the picture stays the live frames, a star is picked (orange square) and shown enlarged with its profile and HFR; a focus-score line runs along the foot of the picture so turning a knob or tapping the pad shows at once whether it is better. The Focuser card holds the pad and <b>Autofocus</b> (one name, rule 2). <b>Take 10 frames</b> (rule 1's "Take N frames") replaces "Save 10 frames" / "Test exposure", plain, not orange: the only filled button is the run bar's Start the night (rule 5).</p>
<p>No Video/Still: in deep sky the camera always takes stills; the exposure is in the Take frames card.</p>"""
write('08-monitor-focus.html', page('Monitor, Focus assist', monitor_focus(), below('08-monitor-focus.html', 'Monitor in Focus assist (18:40, before the night)', notes_mf)))

# ======================================================================= Review
def quality_strip(w=700, h=70, n=85):
    r = random.Random(11); out = []
    for i in range(n):
        t = 19.0 + i * (3.2 / n)
        s = 1450 + r.gauss(0, 40); bad = abs(t - 20.68) < .025 or abs(t - 21.97) < .025
        if bad: s -= 820
        x = 4 + i * (w - 8) / n; bh = (s / 1600) * (h - 18)
        out.append(f'<rect x="{x:.1f}" y="{h-12-bh:.1f}" width="{(w-8)/n-1.4:.1f}" height="{bh:.1f}" rx="1" fill="{"var(--warn)" if bad else "var(--ok)"}" opacity="{1 if bad else .7}"/>')
        if i == 61: out.append(f'<path d="M{x+3:.1f} {h-12-bh-6:.1f}l-4 -6h8z" fill="var(--accent)"/>')
    for t, lab in ((19.97, 'AF'), (21.52, 'AF')):
        x = 4 + (t - 19) / 3.2 * (w - 8)
        out.append(f'<path d="M{x:.1f} 2V{h-12}" stroke="var(--info)" stroke-dasharray="2 3"/><text x="{x+3:.1f}" y="10" fill="var(--info)" font-size="10">{lab}</text>')
    for t, lab in ((19, '19:00'), (20, '20:00'), (21, '21:00'), (22, '22:00')):
        x = 4 + (t - 19) / 3.2 * (w - 8)
        out.append(f'<text x="{x:.1f}" y="{h-1}" fill="var(--faint)" font-size="10">{lab}</text>')
    return f'<div class="plot" style="height:{h}px"><svg viewBox="0 0 {w} {h}">{"".join(out)}</svg></div>'

def fbar(f, done, plan, goal, label):
    return (f'<div class="fbar">{fl(f)}<div class="tr"><i class="plan" style="width:{plan/goal*100:.0f}%"></i><i style="width:{done/goal*100:.0f}%;background:{FCOL[f]}"></i></div><span class="n">{label}</span></div>')

def review():
    best = picture(372, 300, 'california', seed=3, uid='rv')
    REVFILM = ''.join(f'<div class="fr {c}"><div class="th" style="width:104px;height:70px">{picture(208,140,"california",seed=3,uid=f"rf{n}",nstars=90,cloud=cl)}</div><div class="q" style="width:104px"></div>{lab}</div>'
                      for n, lab, c, cl in ((1,'1 · first','',0),(40,'40','',0),(61,'61 · best','now',0),(33,'33 · left out','out',.85),(76,'76 · left out','out',.9),(85,'85 · latest','',0)))
    main = f"""<section class="card grow"><header><h3 style="display:flex;align-items:center;gap:8px">{num(1)} California Nebula</h3><span class="why">tonight so far</span>
<span class="menu">⋯</span></header><div class="bd">
<div style="display:grid;grid-template-columns:372px 1fr;gap:14px">
<div class="picbox" style="height:300px">{best}<div class="ov" style="left:8px;top:8px">{chip('Best: frame 61 · HFR 2.0')}</div></div>
<div style="display:flex;flex-direction:column;gap:10px">
<div class="big"><b>2 h 46 min</b><span>of light kept tonight</span></div>
{fbar('Ha', 166, 240, 240, '2 h 46 of 4 h')}
<div class="why">Hatched: what the plan still takes tonight (until 23:30).</div>
<div class="sep"></div>
<div style="font-size:13px"><b>All nights</b> <span class="why">goal 10 h of Ha</span></div>
<div class="fbar">{fl('Ha')}<div class="tr"><i style="width:31.7%;background:var(--fHa);opacity:.55"></i><i style="left:31.7%;width:27.7%;background:var(--fHa)"></i></div><span class="n">5 h 56 of 10 h</span></div>
<div class="why">14 Dec: 3 h 10 · tonight: 2 h 46</div>
<div class="btnrow" style="margin-top:auto"><button>Show the frame</button><button>{ic('download','s')}Download the night</button></div>
</div></div>
<div style="display:flex;align-items:center;gap:8px"><b style="font-size:13px">Every frame, by stars found</b><span class="why" style="margin-left:auto">Kept 83 · left out 2 · tap one to see it</span></div>
{quality_strip(700, 96)}
<div style="display:grid;grid-template-columns:repeat(2,1fr);gap:8px">
<div class="row">{ic('cloud')}<div class="nm"><b>Frame 33 · 20:41</b><span>HFR 3.9 px, 610 stars: cloud?</span></div><button>Put back</button></div>
<div class="row">{ic('cloud')}<div class="nm"><b>Frame 76 · 21:58</b><span>HFR 4.2 px, 540 stars: cloud?</span></div><button>Put back</button></div></div>
<div class="film" style="border:0;padding:0;gap:8px">{REVFILM}</div>
</div></section>"""
    right = f"""<div class="col">
<section class="card"><header><h3>Tonight</h3><div class="seg" style="margin-right:4px"><button>14 Dec</button><button class="on">22 Dec</button></div></header><div class="bd">
<div class="row sel">{num(1)}<div class="nm"><b>California Nebula</b><span>Ha · 83 kept · 2 h 46</span></div>{badge('Running','run')}</div>
<div class="row">{num(2)}<div class="nm"><b>Rosette Nebula</b><span>S, O · from 23:40</span></div>{badge('Waiting','wait')}</div>
<div class="row">{ic('darks')}<div class="nm"><b>Darks</b><span>60 s, 120 s · 0 °C</span></div>{badge('Done','ok')}</div></div></section>
<section class="card grow"><header><h3>Where the files are</h3></header><div class="bd">
<div class="meter-row">{ic('drive')}<div style="flex:1"><b>SD card</b> <span class="why">no drive tonight</span><div class="space" style="margin-top:5px"><i style="width:68%;background:var(--warn)"></i></div><div class="why" style="margin-top:3px">85 frames · 4.4 GB · 9.6 GB free</div></div></div>
<div class="why">Each target is a folder of FITS frames, named by date, target and filter, plus the night's log. Copy them to the computer you process on; nothing here is stacked or changed.</div>
<button>Storage settings</button></div></section></div>"""
    ws = f'<div class="ws" style="grid-template-columns:1fr 330px"><div class="col">{main}</div>{right}</div>'
    return device(topbar('22:14', 22.23), 'review', ws, RUN_RUNNING, statbar('Nothing needs you.', 'ok'))

notes_rev = """<h2>What Review is for (answer first)</h2><p><b>"Did tonight work, and how far am I on each target?"</b> It is the morning-after page (and the mid-night look): the light kept per target and filter against the goal, the best frame, every frame as one bar so a cloud shows as a dip, and the frames that were left out with "Put back". It is <b>not</b> a file manager and not a viewer of one file (built: "Choose a file in the Library", a folder list). The owner stacks and keeps darks on his processing computer, so Review ends with <b>Download the night</b> and where the files are.</p>
<h2>What changes from the build</h2><ul>
<li>Viewer + Library + Image history (three panels of data) become one page per target: picture, integration bars by filter (with the hatched "still planned tonight"), all nights toward a goal, the frame-by-frame quality strip.</li>
<li>Target colour and number as everywhere else (approved language).</li>
<li>The file browser moves to Settings > Storage (one "Manage files" there), or a Files sheet.</li>
<li>Left-out frames are never deleted: the runner only marks them (raw data is the product); Put back un-marks.</li></ul>
<p>If the owner prefers fewer workspaces: merge Review into Monitor as a third switch position ("Results"). Recommendation: keep it as its own place; the morning-after use is real.</p>"""
write('09-review.html', page('Review', review(), below('09-review.html', 'Review: what the night made (22:14)', notes_rev)))

# ======================================================================= Logs
T0, T1 = 15.5, 30.5   # 15:30 .. 06:30 next day
def tx(t, w):
    t = t + 24 if t < 12 else t
    return (t - T0) / (T1 - T0) * w

def logs():
    LW = 1108 - 16 - 2 - 86 - 24  # lane width
    def lane(icon, name, svg):
        return f'<div class="lane"><span>{ic(icon,"s")}{name}</span><div class="lt"><svg viewBox="0 0 {LW} 30" preserveAspectRatio="none">{svg}</svg></div></div>'
    nowx = tx(22.23, LW)
    # sky: twilight shading, moon
    sky = (f'<defs><linearGradient id="sk" x1="0" x2="1"><stop offset="0" stop-color="#6b5a70"/><stop offset="{tx(17.3,LW)/LW:.3f}" stop-color="#3a3350"/>'
           f'<stop offset="{tx(18.87,LW)/LW:.3f}" stop-color="#06060e"/><stop offset="{tx(6.52,LW)/LW:.3f}" stop-color="#06060e"/><stop offset="1" stop-color="#3a3350"/></linearGradient></defs>'
           f'<rect x="0" y="4" width="{LW}" height="22" rx="4" fill="url(#sk)"/><text x="{tx(18.9,LW)+4:.0f}" y="19" fill="var(--faint)" font-size="11">dark 18:52</text>'
           f'<text x="{tx(3,LW):.0f}" y="19" fill="var(--faint)" font-size="11">Moon 97 %, all night</text>')
    def bar(a, b, col, label, plan=False, ink='#0e0c0b'):
        x0, x1 = tx(a, LW), tx(b, LW)
        fill = col
        s = f'<rect x="{x0:.1f}" y="6" width="{x1-x0:.1f}" height="18" rx="4" fill="{fill}" opacity="{.35 if plan else 1}"/>'
        return s + f'<text x="{x0+5:.1f}" y="19" font-size="11" font-weight="800" fill="{ink if not plan else "var(--fg)"}">{label}</text>'
    run = (bar(15.58, 16.0, 'var(--line)', '', ink='var(--fg)') + bar(16.17, 17.23, '#6a6290', 'Darks', ink='#fff')
           + bar(18.33, 18.85, 'var(--line)', '', ink='var(--fg)')
           + bar(18.92, 22.23, 'var(--c1)', '1 California · Ha') + bar(22.23, 23.5, 'var(--c1)', '', plan=True)
           + bar(23.67, 4.67, 'var(--c2)', '2 Rosette · S, O (planned)', plan=True))
    # camera temp: 45 -> 0
    pts = []
    for i in range(0, 61):
        t = 15.5 + i * .25
        v = 45 if t < 16.0 else max(0, 45 - (t - 16.0) * 450)
        if t <= 22.23: pts.append(f'{tx(t,LW):.1f},{26-22*v/45:.1f}')
    cam = f'<polyline points="{" ".join(pts)}" fill="none" stroke="var(--info)" stroke-width="1.6"/><text x="{tx(16.1,LW)+6:.0f}" y="12" fill="var(--faint)" font-size="10.5">45 → 0 °C in 6 min</text>'
    # exposures density
    cam += ''.join(f'<rect x="{tx(t,LW):.1f}" y="22" width="1" height="5" fill="var(--faint)"/>' for t in [16.17 + i * .0175 for i in range(60)] + [18.95 + i * .038 for i in range(86)])
    gd = (f'<rect x="{tx(18.97,LW):.1f}" y="10" width="{tx(22.23,LW)-tx(18.97,LW):.1f}" height="10" rx="3" fill="var(--ok)" opacity=".75"/>'
          f'<rect x="{tx(20.65,LW):.1f}" y="10" width="{tx(20.75,LW)-tx(20.65,LW):.1f}" height="10" fill="var(--warn)"/>'
          f'<text x="{tx(19.1,LW):.0f}" y="18.5" font-size="10" fill="#0e0c0b" font-weight="700">0.6″ – 0.7″</text>')
    fo = ''.join(f'<circle cx="{tx(t,LW):.1f}" cy="15" r="5" fill="var(--info)"/>' for t in (18.67, 19.97, 21.52))
    fo += ''.join(f'<circle cx="{tx(t,LW):.1f}" cy="15" r="4.5" fill="none" stroke="var(--info)" stroke-dasharray="2 2"/>' for t in (22.52, 1.0, 2.5))
    mo = (f'<path d="M{tx(18.88,LW):.1f} 15h14m-5-5l5 5-5 5" stroke="var(--fg)" fill="none" stroke-width="1.5"/>'
          f'<path d="M{tx(22.68,LW):.1f} 7l8 8-8 8-8-8z" fill="none" stroke="var(--warn)" stroke-dasharray="2 2"/>'
          f'<text x="{tx(22.68,LW)+10:.0f}" y="19" fill="var(--faint)" font-size="10.5">flip 22:41</text>'
          f'<path d="M{tx(23.6,LW):.1f} 15h14m-5-5l5 5-5 5" stroke="var(--fg)" fill="none" stroke-dasharray="2 2" stroke-width="1.5"/>'
          f'<text x="{tx(4.75,LW):.0f}" y="19" fill="var(--faint)" font-size="10.5">Park 04:45</text>')
    def tri(t, sel=False):
        x = tx(t, LW)
        return (f'<path d="M{x:.1f} 6l7 13h-14z" fill="{"var(--warn)" if not sel else "var(--accent)"}"/>' +
                (f'<circle cx="{x:.1f}" cy="14" r="11" fill="none" stroke="var(--accent)" stroke-width="1.5"/>' if sel else ''))
    nd = tri(15.67) + tri(16.13) + tri(20.68, True) + tri(21.97)
    nowl = f'<div style="position:absolute;left:{86+nowx:.1f}px;top:0;bottom:0;width:2px;background:var(--fg);z-index:2"></div><div style="position:absolute;left:{86+nowx+4:.1f}px;top:-1px;font-size:10.5px;font-weight:700;z-index:2">now 22:14</div>'
    fut = f'<div style="position:absolute;left:{86+nowx+2:.1f}px;right:0;top:0;bottom:0;background:rgba(14,12,11,.35);z-index:1"></div>'
    ticks = ''.join(f'<b style="left:{tx(t,LW):.0f}px">{t%24:02.0f}:00</b>' for t in range(16, 31, 2))
    timeline = f"""<section class="card" style="flex:none"><header><h3>Tonight · 22 Dec</h3>
<div class="seg" style="margin-right:6px"><button class="on">All</button><button>Needs you</button><button>Run</button><button>Mount</button><button>Guiding</button><button>Camera</button></div><span class="menu">⋯</span></header>
<div class="bd" style="gap:0"><div class="tl" style="position:relative">{nowl}{fut}
{lane('moon','Sky',sky)}{lane('sequence','Night',run)}{lane('thermo','Camera',cam)}{lane('guide','Guiding',gd)}{lane('autofocus','Focus',fo)}{lane('mount','Mount',mo)}{lane('alert','Needs you',nd)}
<div class="tax"><span></span><div class="lt">{ticks}</div></div></div></div></section>"""
    S = [('ch', 'Setting up'),
         ('15:35', 'equipment', 'Switched to deep sky; connected six devices (the AM5 over USB)', ''),
         ('15:40', 'drive', 'No capture drive: saving to the SD card', 'w'),
         ('16:00', 'thermo', 'Cooler 45 → 0 °C in 6 minutes, 83 % power', ''),
         ('16:08', 'camera', 'Camera was at the Sun\'s gain 299, offset 12: set to 100 / 50', 'w'),
         ('16:32', 'darks', 'Dark master 60 s ready (20 frames, 0 °C)', ''),
         ('17:14', 'darks', 'Dark master 120 s ready (20 frames, 0 °C)', ''),
         ('ch', 'The night'),
         ('18:40', 'autofocus', 'Autofocus on Ha: 12 480, HFR 2.1 px', ''),
         ('18:53', 'solve', '1 California: Go to, plate solve 0.4′ off, centred', ''),
         ('18:58', 'guide', 'Guiding calibrated; 0.62″ RMS', ''),
         ('20:41', 'cloud', 'Frame 33 left out: HFR 3.9 px, 610 stars (cloud?)', 'sel'),
         ('21:31', 'autofocus', 'Autofocus: 12 520 (−1.5 °C since 19:58)', ''),
         ('21:58', 'cloud', 'Frame 76 left out: HFR 4.2 px (cloud?)', 'w')]
    rows = ''
    for s in S:
        if s[0] == 'ch':
            rows += f'<div class="st ch"><span></span>{s[1]}</div>'; continue
        t, icn, txt, k = s
        mark = badge('Look', 'need') if k == 'w' else (badge('Look', 'need') if k == 'sel' else '')
        rows += f'<div class="st {"sel" if k=="sel" else ""}"><time>{t}</time><span class="{"w" if k else ""}">{ic(icn,"s")}</span><span>{txt}</span>{mark}</div>'
    story = f"""<section class="card grow"><header><h3>The story</h3><span class="why" style="margin-right:8px">14 of 312 events · the rest under ⋯</span></header><div class="bd story" style="padding-top:0;gap:0">{rows}</div></section>"""
    detail = f"""<section class="card grow"><header><h3>20:41 · Frame 33 left out</h3>{badge('Look','need')}<span class="menu">⋯</span></header><div class="bd">
<div style="display:grid;grid-template-columns:150px 150px;gap:8px"><div><div class="picbox" style="height:100px">{picture(150,100,'california',seed=3,uid='d1',nstars=60,cloud=.85)}</div><div class="why">Frame 33</div></div>
<div><div class="picbox" style="height:100px">{picture(150,100,'california',seed=3,uid='d2',nstars=60)}</div><div class="why">Frame 32, for comparison</div></div></div>
<p style="margin:0;font-size:13px">HFR 3.9 px against 2.0 for the ten before, and 610 stars against about 1 450. Most likely a thin cloud. Guiding held (0.9″ for one minute).</p>
<p style="margin:0;font-size:13px;color:var(--muted)">What the box did: kept the file on the card, marked it left out, carried on with frame 34.</p>
<div class="btnrow"><button>Show in Review</button><button class="ghost">Events around it</button></div>
<div class="sep"></div><div class="sw"><span class="tr"></span>Show event names (for a bug report)</div>
</div></section>"""
    ws = f'<div class="ws one" style="grid-template-rows:auto 1fr"><div class="col" style="flex-direction:column">{timeline}<div style="display:grid;grid-template-columns:1fr 372px;gap:8px;min-height:0;flex:1">{story}{detail}</div></div></div>'
    return device(topbar('22:14', 22.23), 'logs', ws, RUN_RUNNING, statbar('Nothing needs you.', 'ok'))

notes_logs = """<h2>What it is for</h2><p>The night told as a story you can scan in five seconds: what happened when, what went wrong, what the box did about it. Debugging detail stays reachable (event names, mount commands) but is not the page.</p>
<h2>What changes from the build</h2><ul>
<li><b>A timeline of the whole night</b> (15:30 to 06:30) in seven lanes: sky (twilight, the Moon), the night's blocks (set-up, darks, targets in their colours, the planned rest faded), camera temperature and exposures, guiding RMS as a coloured band, autofocus dots, mount moves (Go to arrows, the planned flip and park dashed), and the "needs you" marks. The now line splits done from planned.</li>
<li><b>The story</b>: one sentence per meaningful event, in chapters, the icon of its lane, amber when it needed a look. Built: "Dec 22, 2:26:18 PM buffer_sized · Details" per row.</li>
<li><b>One event opened</b> on the right with pictures (the left-out frame next to the one before), what it means, what the box did, and the way to Review. The raw event names are a switch at the foot (for a bug report); Mount commands become the Mount filter's ⋯ view.</li>
<li>Tonight's real findings are in it: the drive missing at 15:40 and the Sun's gain left at 16:08.</li></ul>"""
write('10-logs.html', page('Logs', logs(), below('10-logs.html', "Logs: the night's story (22:14)", notes_logs)))

# ======================================================================= Top bar board
def topbar_board():
    calm = topbar('22:14', 22.23)
    watch = topbar('22:14', 22.23, clock_note='', right_extra=f'<span class="trouble w">{ic("eye","s")}Watching: the laptop has control <button style="min-height:26px;margin-left:4px">Take control</button></span>')
    viewer = topbar('22:14', 22.23, right_extra=f'<span class="trouble q">{ic("eye","s")}1 watching</span>')
    lost = topbar('22:14', 22.23, clock_note='', right_extra=f'<span class="trouble">{ic("link","s")}Connection lost · trying again</span>')
    multi = topbar('22:14', 22.23, rig_multi=True)
    pop = f"""<div class="pop2" style="left:96px;top:46px;width:280px"><div class="row sel"><span class="dot"></span><div class="nm"><b>Askar V80</b><span>ASI2600MM · AM5 · box "astropi"</span></div></div>
<div class="row"><span class="dot" style="background:var(--faint)"></span><div class="nm"><b>C11</b><span>ASI2600MC · CEM70 · box "skybox"</span></div></div></div>"""
    phone = f"""<div style="width:390px;height:48px;display:flex;align-items:center;gap:8px;padding:0 10px;border-bottom:1px solid var(--line-soft)"><span class="logo"><i></i></span><span class="rig"><b>Askar V80</b><span>RUNNING · 85 of 120</span></span><span style="flex:1"></span><b>22:14</b><span class="ico">{ic('gear')}</span></div>"""
    LB0 = '<b>Built today.</b> "astropi / Deep sky" is the computer&#39;s name and the box mode: neither is the thing at the end of the cable. "Online" and "In control" are always on, so they mean nothing (In control = this device holds the controller role; the other roles are Observer and Admin).'
    LB1 = '<b>Two boxes.</b> The rig name gets a border and a chevron; it opens the switcher. The box&#39;s computer name appears only here, as the second line.'
    def demo(html, lab, extra=''):
        return f'<div class="tbdemo" style="{extra}">{html}<div class="lab">{lab}</div></div>'
    built = '<div style="height:44px;display:flex;align-items:center;gap:10px;padding:0 10px;border-bottom:1px solid var(--line-soft)"><span class="logo"><i></i>SkyCtl</span><span class="scope"><b>astropi</b>Deep sky</span><span class="sp"></span><span><span class="dot"></span>Online</span><span class="chip" style="min-height:24px">In control</span><span class="ico">' + ic('theme') + '</span><span class="ico">' + ic('help') + '</span><span class="ico">' + ic('gear') + '</span></div>'
    return f"""<div class="board">
<h1>The top bar: the rig and the night, nothing that is fine</h1>
<p class="sub">It answers "which telescope am I driving, and where are we in the night". Online, the role and the box mode are silent while they are normal, and speak (as one chip) only when they are not.</p>
{demo(built, LB0)}
{demo(calm, '<b>Calm (one device).</b> The rig is named after its optical setup, with the camera and mount under it. The night clock: the time, the night from 16:00 to 07:00 with the dark part shaded and a now tick, and the one sentence that matters (dark until, the Moon). Help, theme, gear.')}
{demo(watch, '<b>Another device has control.</b> The only time a role is shown: this screen is watching, so its buttons are greyed with this reason, and <b>Take control</b> is one tap (it asks the other device first).')}
{demo(viewer, '<b>You have control, and someone watches</b> (a guest on the phone): a quiet chip, no colour.')}
{demo(lost, '<b>Connection lost.</b> Red chip (a chip takes the place of the clock&#39;s sentence when space is short); the picture keeps the last frame dimmed with its time (see Language, pictures). Back to calm when it returns.')}
<div style="position:relative;margin-bottom:96px">{demo(multi, LB1, 'height:auto')}{pop}</div>
{demo(phone, '<b>Phone (status and rescue only).</b> Rig name, the run state in one line, the time, the gear.', 'width:392px')}
</div>"""
notes_tb = """<h2>What changes</h2><ul>
<li><b>"astropi / Deep sky" → the rig name</b> ("Askar V80", from the optical setup in use; editable in Settings > Box as a nickname). The mode (Deep sky) is a box setting and is not repeated on every screen; the rail itself (Plan, Frame, Sequence...) says it is deep sky.</li>
<li><b>"In control" disappears</b> while this is the only device or it holds the controls. A role is shown only when it limits you (Watching + Take control), or quietly when others watch.</li>
<li><b>"Online" disappears</b>; a lost connection is a red chip with "trying again".</li>
<li><b>The night clock</b> is new: the time and a 150 px night band (twilight, dark, now) with "Dark 18:52 – 06:31 · Moon 97 %". The run state is not here (rule 3: the run bar says it).</li></ul>"""
write('02-topbar.html', page('Top bar', topbar_board(), below('02-topbar.html', 'Top bar', notes_tb)))

# ======================================================================= Language
def language():
    icons = ''.join(f'<div>{ic(k)}<span>{n}</span></div>' for k, n in [
        ('camera', 'Camera'), ('guide', 'Guide camera'), ('mount', 'Mount'), ('focuser', 'Focuser'), ('wheel', 'Filter wheel'), ('rotator', 'Rotator'),
        ('optics', 'Optics'), ('cover', 'Flat cover'), ('box', 'The box'), ('drive', 'Drive'), ('polar', 'Polar alignment'), ('autofocus', 'Autofocus'),
        ('darks', 'Darks and flats'), ('solve', 'Plate solve'), ('flip', 'Meridian flip'), ('dither', 'Dither'), ('park', 'Park'), ('target', 'Target'),
        ('cloud', 'Cloud'), ('moon', 'Moon'), ('thermo', 'Temperature'), ('eye', 'Watching'), ('link', 'Connection'), ('search', 'Search')])
    states = ''.join(badge(w, k) for w, k in [('Ready', 'ok'), ('Running', 'run'), ('Guiding', 'run'), ('To do', 'need'), ('Done', 'ok'), ('Waiting', 'wait'), ('Off', 'off'), ('Failed', 'bad'), ('In use', '')])
    filt = ''.join(fl(f) for f in ['L', 'R', 'G', 'B', 'Ha', 'O', 'S'])
    pts = [(random.Random(i).gauss(0, .45), random.Random(i + 99).gauss(0, .5)) for i in range(60)]
    calm = f"""<div class="card" style="padding:0;overflow:hidden"><div style="padding:8px;display:flex;gap:6px;align-items:center;border-bottom:1px solid var(--line-soft)"><span class="inp search" style="flex:1">{ic('search','s')} Pleiades</span></div>
<div style="padding:8px 10px;display:flex;flex-direction:column;gap:6px"><b>Pleiades (M 45)</b><span class="why">Up until 04:10 · 71° at 21:30 · fits the Askar</span>
<div class="btnrow"><button>Add to the night</button><button disabled>Go to</button></div>
<span class="why">Go to waits: the night is running. <a class="link" style="padding:0">Pause</a> first, or add it to the night.</span></div></div>"""
    d = rig_refractor(); dsvg, _ = rig_svg(d, 340, 150, sel='wheel', pad=4)
    return f"""<div class="board">
<h1>One visual language for deep sky (extends the approved 2026-12-21 language)</h1>
<p class="sub">The base is the approved <code>mockups-deepsky-cohesive-2026-12-21/00-language.html</code>: its tokens, buttons, uppercase badges, target colours with numbers, chips on the picture, the night strip. Added here: icons, state glyphs, filter colours, meters, picture states, the line drawings, and the calm state during a run.</p>
<div class="bgrid">
<div class="spec"><h2>Targets and filters</h2><div class="btnrow">{num(1)} California {num(2)} Rosette {num(3)} third</div><div class="btnrow">{filt}</div>
<p>A target is always its number and its colour. A filter is its letter on its colour (Ha pink-red, OIII teal, SII amber, L R G B as named). In the red theme colours collapse, so the number and the letter carry it.</p></div>
<div class="spec"><h2>States: word + glyph, one badge per row</h2><div class="btnrow">{states}</div>
<p>Glyph by meaning: tick ready/done, dot running, triangle needs you, clock waiting, dash off (dashed), cross failed. Same words everywhere (Equipment callouts, Review rows, Logs).</p></div>
<div class="spec"><h2>Callout (a device on the drawing)</h2><div style="position:relative;height:72px">{co('Camera','camera',badge('Ready','ok'),'ASI2600MM Pro', ic('thermo','s')+'0.0 °C · 83 %',sel=True).replace('{x}','0').replace('{y}','0')}{co('Flat cover','cover',badge('Off','off'),'Not connected','Connect…',ghost=True).replace('{x}','176').replace('{y}','0')}</div>
<p>Title + state, one line, one meter. Selected: orange border and the part drawn orange. Absent: dashed.</p></div>
<div class="spec"><h2>Meters</h2><div class="meter-row">{ring('0.0 °C',.83,'83 %',84)}{wheelring(['L','R','G','B','Ha','S','O'],'Ha',58)}{dial(159,50)}{bullseye(pts,70)}</div>
<p>Cooler ring (power as arc), filter wheel (current slot ringed), rotator dial, guiding bullseye.</p></div>
<div class="spec"><h2>Progress and amounts</h2>{fbar('Ha',166,240,240,'2 h 46 of 4 h')}{fbar('O',0,90,90,'planned 1 h 30')}
<div class="space"><i style="width:79%;background:var(--warn)"></i></div><p>Integration per filter (hatched = still planned), space as frames that fit. Numbers say hours and frames, never bytes alone.</p></div>
<div class="spec"><h2>Trends</h2>{hfr_plot(330,70)}<p>Shape before colour: solid HFR, bars for stars, dashed autofocus, RA solid / Dec dashed. One label per plot, the time span in it.</p></div>
<div class="spec"><h2>Pictures</h2><div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:6px">
<div class="picbox" style="height:74px">{picture(110,74,'rosette',seed=9,uid='l1',nstars=40)}</div>
<div class="picbox" style="height:74px">{picture(110,74,'california',seed=3,uid='l2',nstars=40)}<div class="stale"></div><span class="chip" style="position:absolute;left:4px;bottom:4px;z-index:4;min-height:20px;font-size:10.5px">22:12 · stale</span></div>
<div class="picbox" style="height:74px;border:1px dashed var(--line);display:grid;place-items:center;font-size:11px;color:var(--faint);text-align:center">No frame yet<br>Take 10 frames</div></div>
<p>A picture panel always shows a real frame: live, the last one dimmed with its time when stale, or an empty frame with one sentence and its one button. Never a black box, never the guide camera's noise.</p></div>
<div class="spec"><h2>Drawings</h2><div class="plot" style="height:150px;background:var(--bg)">{dsvg}</div>
<p>Side elevation at real proportions, one 1.15 px line, no shading, no perspective; the optical axis as a dash-dot line. Parts placed where they sit; the selected part orange; an absent part dashed. Four types: refractor, SCT, Maksutov, Newtonian.</p></div>
<div class="spec"><h2>Calm during a run (owner, item g)</h2>{calm}<p>Searching, planning, Review and Logs stay live during a run. Only what would move or change the camera waits, greyed with its reason and the one-tap way out.</p></div>
</div></div>"""
write('00-language.html', page('Language', language(), below('00-language.html', 'Language', '<p>Toggle the red theme with the button at the bottom right, or open the page with <code>#red</code>.</p>')))

# ======================================================================= Approved vs built
CMP = [('Monitor', 'img/approved-monitor.jpg', 'img/built-monitor.jpg', 'Approved 01-monitor.html (2026-12-21, laptop)', 'Built, on the real rig tonight (Pi build 57aab9a9, before the night started)',
        ['The star picture with the target in it (built: a black box until a frame arrives, and the guide camera\'s noise picture in the Guiding card)',
         'Chips on the picture: target number and colour, frame of N with filter and exposure, HFR, stars, temperature (built: none while idle; three during a run)',
         'Follows the run | Focus assist switch (built: Video/Still, exposure, Off/Auto/Faint, Histogram, Save 10 frames, Focus assist, Run a focus loop)',
         'Run card with the night strip: numbered target bars, now line, flip (built: Run state card with "Nothing is running." and a badge)',
         'Guiding graph (RA, Dec) and the big RMS number (built: "Not measured yet" in a table)',
         'Image history as an HFR graph with autofocus and cloud marks (built: "There is no run to show")'], '07-monitor.html'),
       ('Equipment', 'img/approved-equipment.jpg', 'img/built-equipment.jpg', 'Approved 08-equipment.html', 'Built, tonight',
        ['Uppercase state badges at the right of each row (CONNECTED, IN USE, TO DO) (built: a green dot and "Connected", the same grey for every row)',
         'One-line summaries with the numbers that matter (cooler −10 °C 38 %, field, steps) (built: partly, "Cooler on")',
         'Cooler temperature trend in the Inspector (built: sliders and ±1/±10 buttons for gain, offset, USB)',
         'Tasks with a state and a button on the row (Start / TO DO) (built: "▲ 2 missing")',
         'Inspector of 6 controls with Advanced closed (built: gain, offset, USB bandwidth open, about 20 controls)'], '03-equipment.html'),
       ('Review', 'img/approved-review.jpg', 'img/built-review.jpg', 'Approved 10-review.html', 'Built (simulators, 2026-12-22 review; Review was not opened tonight)',
        ['The picture as the main area, with chips (target, filter, frame, HFR, stars)',
         'The Library grouped by night and by target with the target\'s number and colour and its frames and hours',
         'Recordings | Image history switch (built: Image history is a collapsed card)',
         'Drive space and Storage settings in one quiet line (built: the same line, but the Viewer is empty: "Choose a file in the Library")'], '09-review.html')]
def compare():
    out = ''
    for name, a, b, ca, cb, lost, link in CMP:
        items = ''.join(f'<li>{x}</li>' for x in lost)
        out += f"""<h2>{name}</h2><div class="cmp"><figure><img src="{img_data(os.path.join(OUT,a))}" alt="approved {name}"><figcaption>{ca}</figcaption></figure>
<figure><img src="{img_data(os.path.join(OUT,b))}" alt="built {name}"><figcaption>{cb}</figcaption></figure></div>
<p><b>Lost in the build:</b></p><ul class="lost">{items}</ul><p>This proposal: <a href="{link}">{link}</a></p>"""
    return out
intro = """<p>The owner is not imagining it: the approved mockups of 2026-12-21 (<code>mockups-deepsky-cohesive-2026-12-21</code>, with <code>-eaa-</code> and <code>-map-</code>) had a visual language that the build kept in structure (rail, cards, run bar, Inspector) but lost in its pictures and meters. Left: approved. Right: built. The list under each pair names what was lost; the new pages put each one back and extend it.</p>
<p>Also lost everywhere: the numbered target colours (1 orange, 2 cyan, 3 violet) outside the map; the night strip outside Sequence; graphs in place of "not measured yet" sentences.</p>"""
write('01-approved-vs-built.html', page('Approved vs built', '', below('01-approved-vs-built.html', 'Approved mockups vs what was built', intro + compare())))

# ======================================================================= OAG, Newtonian, custom drawings
NAV += [('11-equipment-sct-oag.html', 'C11 with OAG'), ('12-equipment-newton.html', 'Newtonian'),
        ('13-drawing-prompt.html', 'My telescope: paste'), ('14-drawing-preview.html', 'My telescope: preview'), ('15-equipment-redcat.html', 'RedCat 71')]

def insp_guider_oag():
    return f"""<section class="card grow" style="overflow:hidden"><header><h3>Guide camera</h3>{badge('Guiding','run')}<span class="menu">⋯</span></header>
<div class="bd">
<div style="display:flex;align-items:center;gap:8px">{ic('guide')}<div><b>ZWO ASI462MM</b><div class="why">through the off-axis guider · 2.9 µm</div></div></div>
<dl class="kv"><dt>Focal length</dt><dd>1960 mm (the C11's, with the reducer)</dd><dt>Scale</dt><dd>0.31″/px · 2 s exposures</dd><dt>Prism</dt><dd>before the filter wheel: the guide star is unfiltered</dd></dl>
{guide_plot(340, 80)}
<div class="big"><b>0.71″</b><span>RMS · RA 0.52 · Dec 0.48</span></div>
<div class="why">The setup's Guiding answer (Off-axis guider) set this focal length; no guide-scope optics to enter.</div>
<details class="adv"><summary>Advanced<span>gain 300, binning 2, star SNR 24</span></summary></details>
<div class="btnrow" style="margin-top:auto"><button>Pause guiding</button><button class="ghost">Disconnect</button></div>
</div></section>"""

def equipment_sct_oag(rich=False):
    d = look.render_rich(look.C11_RICH, uid='c11') if rich else sd.render(sd.SCT_OAG)
    items = [
        ('optics', 0, 0, co('Optics', 'optics', badge('In use', ''), 'C11 + 0.7× reducer', '1960 mm · f/7 · 0.40″/px')),
        ('rotator', 0, 1, co('Rotator', 'rotator', badge('Ready', 'ok'), 'ZWO CAA', dial(212, 20) + 'sky angle 212.0°')),
        ('guide', 0, 2, co('Guider', 'guide', badge('Guiding', 'run'), 'ASI462MM · off-axis', '0.71″ RMS · 0.31″/px', sel=True)),
        ('wheel', 0, 3, co('Filters', 'wheel', badge('Ready', 'ok'), 'ZWO EFW · 7 slots', wheelring(['L','R','G','B','Ha','S','O'], 'L', 20) + 'L now')),
        ('mount', 1, 0, co('Mount', 'mount', badge('Tracking', 'run'), 'ZWO AM5 · USB', 'West of the pier · flip 23:05')),
        ('box', 1, 1, co('The box', 'box', badge('Ready', 'ok'), 'Drive · 1.6 TB free', '<span class="space" style="width:56px;flex:none"><i style="width:8%;background:var(--ok)"></i></span>30 000+ frames')),
        ('focuser', 1, 2, co('Focuser', 'focuser', badge('Ready', 'ok'), 'ZWO EAF · 31 260', '3.2 °C · last 19:58')),
        ('camera', 1, 3, co('Camera', 'camera', badge('Exposing', 'run'), 'ASI2600MM Pro', f'{ic("thermo","s")}−10.0 °C · 61 %')),
    ]
    panel = rig_panel(d, items, 'guide')
    head = f"""<header><h3>C11 + 0.7× reducer, OAG</h3><span class="why">7 devices · drawing: SCT{' (picture)' if rich else ''} · guiding: off-axis</span>
<div class="seg" style="margin-left:8px"><button class="on">Picture</button><button>List</button></div><span class="menu">⋯</span></header>"""
    ws = f"""<div class="ws"><div class="col"><section class="card" style="flex:none">{head}{panel}</section>{task_tiles(running=True)}</div>
<div class="col">{insp_guider_oag()}</div></div>"""
    run = runbar('Running', 'run', '2 M 51 · L 14 of 40', 'Ends 04:10 · flip at 23:05', '<button>Pause</button><button>More</button><button class="stopm">Stop motion</button>', prog=35)
    return device(topbar('21:02', 21.03, rig='C11', sub='ASI2600MM · AM5 · OAG'), 'equipment', ws, run, statbar('Nothing needs you.', 'ok'))

write('11-equipment-sct-oag.html', page('Equipment: C11 with OAG', equipment_sct_oag(), below('11-equipment-sct-oag.html', 'Equipment: C11 with an off-axis guider', """
<p>When the optical setup's <b>Guiding</b> answer is <b>Off-axis guider</b>, the guide scope is not drawn. The OAG sits in the train behind the rotator and <b>before the filter wheel</b>, so the guide star is unfiltered. It is drawn as a thin body with its prism housing, and the guide camera sticks out sideways (here, upwards). The Guider callout points at that camera. Its Inspector shows that the guide focal length is the main telescope's (1960 mm, 0.31″/px), so no guide optics need entering. Tonight's log found that "set the guide optics in Devices" step confusing; here it disappears.</p>
<p>Drawn from the same declarative schema as custom drawings (<code>SCT_OAG</code> in <code>spec_draw.py</code>): a built-in drawing is just a stored JSON.</p>""")))

def equipment_newton():
    d = sd.render(sd.NEWTON)
    items = [
        ('camera', 0, 0, co('Camera', 'camera', badge('Ready', 'ok'), 'ASI2600MM Pro', f'{ic("thermo","s")}0.0 °C · 78 % power', sel=True)),
        ('wheel', 0, 1, co('Filters', 'wheel', badge('Ready', 'ok'), 'ZWO EFW · 7 slots', wheelring(['L','R','G','B','Ha','S','O'], 'L', 20) + 'L now')),
        ('rotator', 0, 2, co('Rotator', 'rotator', badge('Ready', 'ok'), 'ZWO CAA', dial(90, 20) + 'sky angle 90.0°')),
        ('guide', 0, 3, co('Guider', 'guide', badge('Ready', 'ok'), 'ASI462MM on 50/190', '3.15″/px · 1 s')),
        ('mount', 1, 0, co('Mount', 'mount', badge('Ready', 'ok'), 'ZWO AM5 · USB', 'Tracking off · Star rate')),
        ('focuser', 1, 1, co('Focuser', 'focuser', badge('Ready', 'ok'), 'ZWO EAF on the knob', '2 410 · 5.6 °C')),
        ('optics', 1, 2, co('Optics', 'optics', badge('In use', ''), '200 mm f/4 + coma corr.', '760 mm · f/3.8 · 1.02″/px')),
        ('box', 1, 3, co('The box', 'box', badge('Ready', 'ok'), 'Drive · 1.6 TB free', '<span class="space" style="width:56px;flex:none"><i style="width:8%;background:var(--ok)"></i></span>30 000+ frames')),
    ]
    panel = rig_panel(d, items, 'camera')
    head = f"""<header><h3>200 mm f/4 Newtonian</h3><span class="why">7 devices · drawing: Newtonian</span>
<div class="seg" style="margin-left:8px"><button class="on">Picture</button><button>List</button></div><span class="menu">⋯</span></header>"""
    ws = f"""<div class="ws"><div class="col"><section class="card" style="flex:none">{head}{panel}</section>{task_tiles()}</div>
<div class="col">{insp_camera().replace('83 % power','78 % power')}</div></div>"""
    return device(topbar('18:31', 18.52, rig='200P f/4', sub='ASI2600MM · AM5'), 'equipment', ws, RUN_IDLE, statbar('Nothing needs you.', 'ok'))

write('12-equipment-newton.html', page('Equipment: Newtonian', equipment_newton(), below('12-equipment-newton.html', 'Equipment: a Newtonian on the equatorial mount', """
<p>A 200 mm f/4 Newtonian, 232 mm tube, 760 mm long. The focuser is on the side near the front; here it is turned to the top, as for imaging. The coma corrector, rotator, filter wheel and camera stand off the tube at right angles, and the EAF sits on the focuser's knob. The guide scope is on the handle between the rings, and the mount is under the dovetail. The callouts keep their screen places, so a Newtonian owner reads the same map. Fictitious setup, for the drawing.</p>""")))

# ---- "Make a drawing of my telescope": paste with errors, then preview
PROMPT = open(os.path.join(OUT, 'drawing-prompt.txt')).read()

def esc(s):
    return s.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;')

def drawing_dialog(state):
    tel = 'William Optics RedCat 71, first generation'
    acc = 'ZWO EAF on a bracket with a belt on the helical focus ring (2GT); 32/120 guide scope on the handle; EFW; ASI2600MM'
    pic = 'https://astrobackyard.com/wp-content/uploads/2021/11/redcat71-telescope.jpg'
    left = f"""<div style="display:flex;flex-direction:column;gap:9px;min-height:0">
<div style="font-weight:700">1 · Tell the assistant what you have</div>
<div class="field">Telescope<span class="inp">{tel}</span></div>
<div class="field">Accessories<span class="inp" style="white-space:normal;min-height:52px;line-height:1.3;padding:6px 9px">{acc}</span></div>
<div class="field">Picture of your telescope (link, optional)<span class="inp" style="overflow:hidden;text-overflow:ellipsis">{pic}</span><span class="why">Written into the prompt for the assistant; SkyCtl never opens it. If your assistant cannot open links, attach the picture to the chat.</span></div>
<div class="plot" style="height:84px;padding:7px 9px;font:11px/1.35 ui-monospace,Menlo,monospace;color:var(--muted);white-space:pre-wrap;overflow:hidden">{esc(PROMPT.replace('{telescope}', tel).replace('{accessories}', acc).replace('{picture}', pic)[:700])}…</div>
<div class="btnrow"><button>Copy the prompt</button><span class="why">Paste it into any AI assistant (ChatGPT, Claude, Gemini…).</span></div>
<div class="sep"></div>
<div style="font-weight:700">2 · Paste its answer</div>
<div class="plot" style="flex:1;min-height:0;padding:7px 9px;font:11px/1.35 ui-monospace,Menlo,monospace;color:var(--fg);white-space:pre-wrap;overflow:hidden">{esc(sd.BROKEN_TEXT if state == 'errors' else sd.REDCAT_TEXT)}</div>
</div>"""
    if state == 'errors':
        spec, errs = sd.validate(sd.BROKEN_TEXT)
        lis = ''.join(f'<div class="{"okline" if "ignored" in e else "warnline"}" style="{"color:var(--faint)" if "ignored" in e else ""}">{esc(e)}</div>' for e in errs)
        right = f"""<div style="display:flex;flex-direction:column;gap:9px;min-height:0">
<div style="font-weight:700;display:flex;align-items:center;gap:8px">3 · Check {badge(f'{len([e for e in errs if "ignored" not in e])} problems','need')}</div>
<div style="display:flex;flex-direction:column;gap:6px">{lis}</div>
<div class="btnrow"><button>Copy the problems</button><span class="why">Send them back to the assistant: it fixes them.</span></div>
<div class="plot" style="flex:1;min-height:0;display:grid;place-items:center;background:var(--bg);border-style:dashed"><span class="why">The preview appears when the drawing has no problems.</span></div>
<div class="btnrow" style="justify-content:flex-end"><button class="ghost">Cancel</button><button disabled>Save the drawing</button></div>
<div class="why" style="text-align:right">Save waits: {len([e for e in errs if "ignored" not in e])} problems to fix.</div></div>"""
    else:
        spec, errs = sd.validate(sd.REDCAT_TEXT)
        d = look.render_rich(spec, uid='pv'); svg, _ = rig_svg(d, 470, 280, sel=None, pad=8)
        rows = ''.join(f'<tr><td>{i}</td><td>{esc(s["part"].replace("_"," "))}</td><td style="text-align:right">{s["length_mm"]:g}</td><td style="text-align:right">{s["diameter_mm"]:g}</td><td>{esc(s.get("colour","")+" "+s.get("finish",""))}</td></tr>' for i, s in enumerate(spec['optical_tube'], 1))
        right = f"""<div style="display:flex;flex-direction:column;gap:9px;min-height:0">
<div style="font-weight:700;display:flex;align-items:center;gap:8px">3 · Check {badge('No problems','ok')}</div>
<div class="plot" style="height:280px;background:var(--bg)">{svg}</div>
<div style="display:grid;grid-template-columns:1.35fr 1fr;gap:12px">
<table class="tbl"><tr><th>#</th><th>Part</th><th style="text-align:right">mm</th><th style="text-align:right">⌀</th><th>look</th></tr>{rows}</table>
<div class="why">Total 402 mm. Focuser motor: belt, below the focus ring. Guide scope on the handle. Train: filter wheel, camera (drawn from your devices).<br><br>Colours come from SkyCtl's palette by name; in the red theme every one turns red on black. <span class="seg" style="margin-top:6px"><button class="on" style="min-height:28px">Picture</button><button style="min-height:28px">Line</button></span></div></div>
<div class="btnrow" style="margin-top:auto;justify-content:flex-end"><button class="ghost">Reset to the built-in drawing</button><button class="ghost">Cancel</button><button class="pri">Save the drawing</button></div></div>"""
    return f"""<div style="position:absolute;inset:0;background:var(--scrim,rgba(0,0,0,.72));z-index:8;display:grid;place-items:center">
<div class="card" style="width:1100px;height:700px;box-shadow:var(--shadow)"><header><h3 style="font-size:15px">Make a drawing of my telescope · RedCat 71 setup</h3><span class="menu">✕</span></header>
<div class="bd" style="display:grid;grid-template-columns:1fr 490px;gap:18px;flex:1;min-height:0">{left}{right}</div></div></div>"""

def with_dialog(state):
    base = equipment_redcat(dim=True)
    return base.replace('</div><div class="runbar">', drawing_dialog(state) + '</div><div class="runbar">', 1).replace('<div class="dev ipadl touch">', '<div class="dev ipadl touch" style="position:relative">', 1)

def equipment_redcat(dim=False):
    spec, _ = sd.validate(sd.REDCAT_TEXT)
    d = look.render_rich(spec, uid='eq')
    items = [
        ('optics', 0, 0, co('Optics', 'optics', badge('In use', ''), 'RedCat 71 (gen 1)', '348 mm · f/4.9 · 2.23″/px')),
        ('guide', 0, 1, co('Guider', 'guide', badge('Ready', 'ok'), 'ASI462MM on 32/120', '4.98″/px · 1 s')),
        ('wheel', 0, 2, co('Filters', 'wheel', badge('Ready', 'ok'), 'ZWO EFW · 7 slots', wheelring(['L','R','G','B','Ha','S','O'], 'Ha', 20) + 'Ha now')),
        ('camera', 0, 3, co('Camera', 'camera', badge('Ready', 'ok'), 'ASI2600MM Pro', f'{ic("thermo","s")}0.0 °C · 83 % power')),
        ('mount', 1, 0, co('Mount', 'mount', badge('Ready', 'ok'), 'ZWO AM5 · USB', 'Tracking off · Star rate')),
        ('box', 1, 1, co('The box', 'box', badge('Ready', 'ok'), 'Drive · 1.6 TB free', '<span class="space" style="width:56px;flex:none"><i style="width:8%;background:var(--ok)"></i></span>30 000+ frames')),
        ('focuser', 1, 2, co('Focuser', 'focuser', badge('Ready', 'ok'), 'ZWO EAF · belt on helical', '8 140 · 4.0 °C', sel=True)),
    ]
    panel = rig_panel(d, items, 'focuser')
    head = f"""<header><h3>RedCat 71 (first generation)</h3><span class="why">6 devices · drawing: my telescope (picture)</span>
<div class="seg" style="margin-left:8px"><button class="on">Picture</button><button>List</button></div><span class="menu">⋯</span></header>"""
    insp = insp_focuser().replace("on the focuser's knob", 'on a bracket, belt to the helical ring').replace('31 260', '8 140').replace('3.2 °C', '4.0 °C').replace('best 31 240', 'best 8 120').replace('19:58 · HFR 2.9 px', 'last night · HFR 2.4 px')
    ws = f"""<div class="ws"><div class="col"><section class="card" style="flex:none">{head}{panel}</section>{task_tiles()}</div>
<div class="col">{insp}</div></div>"""
    return device(topbar('18:31', 18.52, rig='RedCat 71', sub='ASI2600MM · AM5'), 'equipment', ws, RUN_IDLE, statbar('Nothing needs you.', 'ok'))

write('13-drawing-prompt.html', page('My telescope: paste', with_dialog('errors'), below('13-drawing-prompt.html', 'Make a drawing of my telescope: copy, paste, problems', """
<p>Opened from the optical setup's Drawing field ("My telescope"). <b>1</b>: the telescope and the accessories, then <b>Copy the prompt</b> (the full text is <code>drawing-prompt.txt</code>; it carries the schema). <b>2</b>: paste the assistant's answer; the chatter around the code block is fine. <b>3</b>: the check lists the problems in plain words. These are the real output of the mockup's validator on this answer: an unknown part, a diameter out of range, an OAG missing from the train, an unknown drive, and an ignored "colour" key (grey, not a problem). The <b>&lt;b&gt;</b> in the name is removed, never rendered. <b>Copy the problems</b> makes the follow-up message for the assistant. Save is greyed, with its reason under it.</p>""")))
write('14-drawing-preview.html', page('My telescope: preview', with_dialog('ok'), below('14-drawing-preview.html', 'Make a drawing of my telescope: the RedCat 71 preview', """
<p>The corrected answer (<code>redcat71-gen1.json</code>) passes. The preview is drawn by OUR renderer in OUR line style, with the focuser motor highlighted: an EAF on a bracket under the helical focus ring, with the belt. The table repeats the parts and millimetres so a wrong number is easy to spot before saving. <b>Reset to the built-in drawing</b> is always there. Dimensions marked approximate are listed in <code>drawing-schema-v1.md</code>.</p>""")))
write('15-equipment-redcat.html', page('Equipment: RedCat 71', equipment_redcat(), below('15-equipment-redcat.html', 'Equipment with the RedCat 71 drawing (made with an assistant)', """
<p>The saved drawing in use. There is no rotator, so it has no callout (it is absent, not greyed). The Focuser callout points at the belt-driven EAF. The same callout map as every other telescope.</p>""")))

NAV += [('16-equipment-c11-picture.html', 'C11, picture style')]
write('16-equipment-c11-picture.html', page('Equipment: C11 picture style', equipment_sct_oag(rich=True), below('16-equipment-c11-picture.html', 'Equipment: the C11 in the picture style', """
<p>The same C11 with OAG as page 11, drawn from <code>C11_RICH</code> (schema <code>skyctl.drawing/2</code>): a black gloss tube, silver corrector ring and rear cell, Losmandy bar, and the ZWO devices in their red anodised finish (from our device catalogue, not from the answer). Open with <code>#red</code>: every palette colour turns red on black, highlights included.</p>""")))
# ======================================================================= index
cards = [('00-language.html', 'Language', 'Icons, states, filter colours, meters, picture states, drawings, calm during a run.'),
         ('01-approved-vs-built.html', 'Approved vs built', 'Monitor, Equipment, Review side by side, with what was lost.'),
         ('02-topbar.html', 'Top bar', 'The rig name and the night clock; role and connection only when not normal.'),
         ('03-equipment.html', 'Equipment (refractor)', 'The rig drawn with callouts; tasks in their own row.'),
         ('04-equipment-sct.html', 'Equipment (C11)', 'The SCT drawing, during a run, Focuser in the Inspector.'),
         ('05-equipment-readiness.html', 'Equipment, alternative', 'The light path as a schematic and the evening as a checklist.'),
         ('06-optical-setup.html', 'Optical setup form', 'Where the drawing type (refractor, SCT, Maksutov, Newtonian) is chosen.'),
         ('07-monitor.html', 'Monitor', 'Running: chips, filmstrip, night strip, guiding, sky and focus.'),
         ('08-monitor-focus.html', 'Monitor, Focus assist', 'Before the night: a star, its profile, the focus score, Autofocus.'),
         ('09-review.html', 'Review', 'What the night made: light per filter, every frame, left-out frames.'),
         ('10-logs.html', 'Logs', 'The night as a timeline and a story.'),
         ('11-equipment-sct-oag.html', 'C11 with an OAG', 'Guiding through an off-axis guider: no guide scope, the guide camera on the OAG before the filter wheel.'),
         ('12-equipment-newton.html', 'Newtonian', '200 mm f/4 with coma corrector on the equatorial mount; the train off the side focuser.'),
         ('13-drawing-prompt.html', 'My telescope: copy and paste', 'The prompt for any AI assistant, the pasted answer, problems in plain words.'),
         ('14-drawing-preview.html', 'My telescope: preview', 'RedCat 71 (first generation) with an EAF on a belt: the checked preview before saving.'),
         ('15-equipment-redcat.html', 'RedCat 71 in Equipment', 'The saved custom drawing in use, picture style (schema /2).'),
         ('16-equipment-c11-picture.html', 'C11, picture style', 'The richer rendering applied to the SCT.')]
idx = '<div class="map-index">' + ''.join(f'<a class="cardlink" href="{f}"><img src="shots/{f.replace(".html",".png")}" style="width:100%;border-radius:6px;margin-bottom:8px" alt=""><b>{n}</b><span>{s}</span></a>' for f, n, s in cards) + '</div>'
write('index.html', page('Deep sky visual mockups 2026-12-22', '', below('index.html', 'Deep sky: visual mockups (2026-12-22)', '<p>Static, self-contained mockups at iPad landscape (1180 × 820). Tonight\'s rig: Askar V80 + 0.8× reducer, ASI2600MM Pro, AM5 over USB, EFW 7 (L R G B Ha S O), CAA, EAF, ASI462MM on a 32/120 guide scope. California and Rosette nebulae, full Moon. Times are local; later events are fictitious. Read the README for decisions and costs. Every page has a red-theme toggle.</p>' + idx)))
print('ok')
