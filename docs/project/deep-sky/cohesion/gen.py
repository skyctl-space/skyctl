# Builds the cohesive deep-sky mockup set (static HTML). Run: python3 -I gen.py  (from this folder). Untracked, never committed.
import os, sys, re
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gen_chrome import *

OUT = os.path.dirname(os.path.abspath(__file__))
def write(name, s):
    open(os.path.join(OUT, name), 'w').write(s)

def fr(cap, dev):
    return f'<div><p class="cap">{cap}</p>{dev}</div>'

# ------------------------------------------------------------------ shared bodies
def live_view(state='running', w=820, h=560, extra_ov=''):
    if state == 'running':
        ov = ('<div class="ov" style="left:10px;top:10px"><div class="seg"><button class="on">Follows the run</button><button>Focus assist</button></div><span class="chip acc"><span class="num n2" style="width:18px;height:18px;font-size:11px">2</span><b>M 42</b> Orion Nebula</span></div>'
              '<div class="ov" style="right:10px;top:10px"><span class="chip">Frame 23 &#183; L &#183; 60 s</span><span class="chip">HFR 2.1 px</span><span class="chip">412 stars</span><span class="chip">&minus;10.0 &deg;C</span></div>'
              '<div class="ov" style="left:10px;right:10px;bottom:10px"><div class="tbbar" style="position:static;flex:1"><span>Exposing frame 24 &#183; 36 of 60 s</span><span class="prog" style="flex:1"><i style="width:60%"></i></span><span>New picture in 24 s</span></div><button class="mapbtn" title="Stretch and histogram">&#9681;</button></div>')
    else:
        ov = ('<div class="ov" style="left:10px;top:10px"><span class="chip">Last picture 23:12 &#183; 5 s &#183; gain 100</span></div>'
              '<div class="ov new" style="left:10px;bottom:10px;right:10px"><div class="tbbar" style="position:static;flex:1;gap:8px"><span>Test</span><span class="inp sel" style="min-width:80px">5 s</span><button class="pri">Take one</button><button>Loop</button><span class="sp"></span><span class="why">Not saved. A run sets the camera itself.</span></div><button class="mapbtn">&#9681;</button></div>')
    return card('Live view', f'<div class="pic" style="margin:0 -12px -12px">{galaxy_pic(w, h)}{ov}{extra_ov}</div>', cls='grow', aria='Live view').replace('<div class="bd">', '<div class="bd" style="flex:1;padding-bottom:12px">')

def run_card(compact=False):
    body = ('<dl class="kv"><dt>Target</dt><dd><span class="num n2" style="width:18px;height:18px;font-size:11px">2</span> M 42, L 24 of 40</dd><dt>Next</dt><dd>Autofocus at 00:10 (every 60 min)</dd><dt>Flip</dt><dd>at 23:58, in 18 min</dd><dt>Ends</dt><dd>00:40, then 3 &#183; NGC 2244</dd></dl>'
            + night_strip(label=False))
    return card('Run', body, badge=('run', 'Running'))

def guide_card(state='locked'):
    if state == 'locked':
        b = guide_graph() + '<div class="big"><b>0.62&Prime;</b><span>RMS &#183; RA 0.48 &#183; Dec 0.39 &#183; 6 stars</span></div><div class="btnrow"><button>Pause guiding</button><button>Dither now</button></div>'
        return card('Guiding', b, badge=('ok', 'Locked'))
    if state == 'calib':
        b = '<div class="big"><b>Step 3 of 8</b><span>Learning RA: moved 14 px of 25</span></div><div class="prog"><i style="width:38%"></i></div><div class="btnrow"><button>Cancel</button></div>'
        return card('Guiding', b, badge=('run', 'Learning'))
    if state == 'lost':
        b = '<div class="warnline">The guide star faded 2 frames ago (cloud?). The run waits, guiding looks again every 5 s.</div>' + guide_graph(seed=8) + '<div class="btnrow"><button>Choose another star</button><button>Stop guiding</button></div>'
        return card('Guiding', b, badge=('warn', 'Star lost'))
    if state == 'none':
        b = '<div>No guide camera. Guide with the main camera, or connect one.</div><div class="btnrow"><button class="pri">Guide with the main camera</button><button class="ghost">Open Equipment</button></div>'
        return card('Guiding', b, badge=('', 'Off'))

def history_card():
    return card('Image history', hfr_strip() + '<div class="why">HFR of the last 40 frames &#183; dashed: autofocus 22:10 &#183; 1 left out (cloud)</div>')

# ------------------------------------------------------------------ 01 Monitor
def p_monitor():
    main = f'<div class="ws">{"<div class=col>" + live_view() + "</div>"}<div class="col">{run_card()}{guide_card()}{history_card()}</div></div>'
    lap = device('laptop', 'monitor', main)
    main2 = f'<div class="ws" style="grid-template-columns:1fr 330px"><div class="col">{live_view("idle", 640, 520)}</div><div class="col">{card("Run", "<div>Nothing running. <b>Winter three</b> is ready: 3 targets from 18:31.</div><div class=btnrow><button class=ghost>Open Sequence</button></div>", badge=("", "Idle"))}{guide_card("none")}</div></div>'
    ipad = device('ipad', 'monitor', main2, run='idle', running=False)
    body = '<div class="frames">' + fr('Laptop 1280 x 800, running. <span class="count">13 controls</span> (built: 34, of which 12 greyed or Coming soon). Run controls are in the run bar, not in a card.', lap) + fr('iPad landscape 1024 x 768, nothing running: the test exposure is ONE bar on the picture, not two rows of controls under it.', ipad) + '</div>'
    notes = '''<h2>Monitor: what changed from the built screen</h2><ul>
<li>The picture keeps its size; everything that comes and goes is a chip on it (ADR 0022). The mode switch is the 2026-12-19 decision (Monitor C): <i>Follows the run</i> or <i>Focus assist</i>, no Video, no Still.</li>
<li>The built Run state card (10 controls: Start the plan, Start N frames, Stop motion, Pause, Park, Abort, Skip, Refocus, four of them "Coming soon") becomes the <b>run bar</b> at the foot of every workspace, and a <b>Run</b> card that only reports.</li>
<li>Meridian flip and Image history were two collapsed strips that said nothing: the flip is a line of the Run card and a mark on the night strip; Image history is a small card with the HFR line.</li>
<li>Guiding shows one state at a time with its badge (Locked, Learning, Star lost, Off): see <a href="12-guiding.html">Guiding</a>.</li>
<li>Status bar: the run sentence (never "Ready to record", a solar phrase).</li></ul>'''
    write('01-monitor.html', page('Monitor', 'Monitor: the picture and the night, watched', '<p>Picture page archetype: the picture is the main area; at most three cards on the right; the run bar at the foot.</p>', '01-monitor.html', body, notes))

# ------------------------------------------------------------------ 02 EAA
def p_eaa():
    ov = ('<div class="ov" style="left:10px;top:10px"><div class="seg"><button class="on">Stack</button><button>Last frame</button></div><span class="chip acc"><b>M 42</b> Orion Nebula</span></div>'
          '<div class="ov" style="right:10px;top:10px"><span class="chip">48 frames &#183; 8 min</span><span class="chip">Aligned on 212 stars</span><span class="chip warn">3 left out</span></div>'
          '<div class="ov" style="left:10px;bottom:10px"><button class="chip" style="min-height:36px">Names in the field</button></div>')
    lv = card('Live view', f'<div class="pic" style="margin:0 -12px -12px">{galaxy_pic(820, 560, stack=1)}{ov}</div>', cls='grow').replace('<div class="bd">', '<div class="bd" style="flex:1;padding-bottom:12px">')
    ls = card('Live stack', '<div class="big"><b>48 frames</b><span>8 min 00 s of light</span></div><div class="why">3 left out: 2 by cloud, 1 trailed. Each frame 10 s, gain 100.</div>'
              '<div class="field">Stretch<span class="inp">Auto</span></div><div class="seg"><button class="on">Natural</button><button>Vivid</button><button>Mono</button></div>'
              '<div class="btnrow fill"><button class="pri">Snapshot</button><button>Reset stack</button></div><div class="btnrow fill"><button>Show to guests&#8230;</button></div>'
              '<div class="sw on"><span class="tr"></span>Save raw frames (FITS)</div>', badge=('run', 'Stacking'), cls='new')
    rc = card('Run', '<dl class="kv"><dt>Run</dt><dd>Live stack of M 42, since 21:04</dd><dt>Ends</dt><dd>when you stop, or at dawn 05:47</dd></dl>', badge=('run', 'Running'))
    main = f'<div class="ws"><div class="col">{lv}</div><div class="col">{ls}{rc}</div></div>'
    rb = '<div class="runbar"><span class="badge run">Running</span><div class="what"><b>Live stack &#183; M 42 &#183; frame 49 of &infin;</b><span>10 s frames, saved as FITS</span></div><span class="sp"></span><button>Pause</button><button>Stop the stack</button><button class="stopm">Stop motion</button></div>'
    lap = f'<div class="dev laptop">{top()}<div class="app">{rail("monitor")}<div class="wsp"><div></div>{main}</div></div>{rb}{status()}</div>'
    show = (f'<div class="dev laptop screen"><div class="pic" style="border-radius:0">{galaxy_pic(1280, 800, stack=1, seed=4)}'
            '<div class="ov" style="left:36px;top:28px;flex-direction:column;align-items:flex-start;gap:4px"><div style="font-size:50px;font-weight:800;text-shadow:0 2px 12px #000">The Orion Nebula</div><div style="font-size:22px;color:#e8dfd9">M 42 &#183; a cloud where stars are born &#183; 1,340 light years away</div></div>'
            '<div class="ov" style="left:30px;bottom:26px"><span class="chip" style="font-size:20px;min-height:52px;padding:0 20px"><b>48</b>&nbsp;pictures added &#183; 8 minutes of light</span></div>'
            '<div class="ov" style="right:30px;bottom:26px"><span class="chip" style="font-size:16px;min-height:44px">One picture &#8594; all together</span></div></div></div>')
    body = '<div class="frames">' + fr('Laptop 1280 x 800: Monitor in the <b>Outreach</b> layout (Live view, Live stack, Run). Same cards, chips and run bar as every other page.', lap) + fr('The guest page <code>#show</code>, 1280 x 800, read only: no rail, no top bar, no control.', show) + '</div>'
    notes = '''<h2>EAA in the one language</h2><ul><li>The EAA mockups (<a href="../../mockups-deepsky-eaa-2026-12-21/index.html">E1 to E6</a>) are the benchmark of this set; this page only shows them with the shared run bar (a live stack is a run: Pause, Stop the stack, Stop motion in the same place as a night).</li>
<li>Its start (<i>Live stack&#8230;</i>) is on the map's Target tab, next to <i>Add to plan</i> and <i>Go there now</i>, with the same in-place confirmation: see <a href="03-plan.html">Plan</a>.</li><li>The Run card loses its buttons here too: the run bar has them.</li></ul>'''
    write('02-eaa.html', page('EAA', 'EAA: the live stack in Monitor, and the guest page', '<p>Not built (design accepted 2026-12-21). Shown here only to prove it fits the same language.</p>', '02-eaa.html', body, notes))

# ------------------------------------------------------------------ map component
def map_component(tab='plan', w=864, h=600, kind='laptop', sel=None, rail_w=344, sheet=False, readonly=False, pick=False, title='Sky map'):
    mw = w - (0 if sheet else rail_w)
    svg = skymap(mw if not sheet else w, h, sel=sel, frame_on=2 if tab in ('frame',) else 0)
    search = ('<div class="ov" style="left:10px;top:10px;right:60px;flex-direction:column;align-items:stretch;gap:6px;max-width:420px">'
              f'<div class="inp search">&#128269;&nbsp; {"M 78" if sel else "<span style=color:var(--faint)>Search the sky</span>"}</div>'
              '<div class="btnrow" style="gap:6px"><span class="chip">Tonight&#39;s best</span><span class="chip">Searched before</span><span class="chip">My lists</span><span class="chip">Solar system</span></div></div>')
    if readonly:
        search = ''
    ctrls = ('<div class="ov" style="right:10px;top:10px"><button class="chip" style="min-height:36px">Layers</button></div>'
             '<div class="ov" style="right:10px;bottom:60px;flex-direction:column"><span class="mapbtn">+</span><span class="mapbtn">&minus;</span><span class="mapbtn">&#8982;</span></div>'
             '<div class="tbbar"><b>Tonight 23:40</b><span class="tr"></span><span>Now</span></div>')
    tabs = {'plan': ('Target', 'Plan <small>3</small>', 'Frame'), 'frame': ('Frame', 'Target', 'Plan <small>3</small>'), 'target': ('Target', 'Plan <small>3</small>', 'Frame')}[tab if tab != 'pick' else 'target']
    on = {'plan': 1, 'frame': 0, 'target': 0}[tab if tab != 'pick' else 'target']
    tabs_html = '<div class="tabs">' + ''.join(f'<a href="#" class="{"on" if i == on else ""}">{t}</a>' for i, t in enumerate(tabs)) + '</div>'
    body = rail_body(tab, readonly=readonly, pick=pick)
    if sheet:
        inner = f'<div class="map" style="border-radius:0 0 9px 9px">{svg}{search}{ctrls}<div class="sheet" style="height:{int(h*0.48)}px"><div class="grab"></div>{tabs_html}<div class="bd" style="padding:10px 12px;display:flex;flex-direction:column;gap:10px;overflow:hidden">{body}</div></div></div>'
        return f'<section class="card grow" aria-label="Sky map"><header><h3>{title}</h3><span class="menu">&#8943;</span></header>{inner}</section>'
    inner = f'<div class="mapc" style="grid-template-columns:1fr {rail_w}px"><div class="map" style="border-radius:0 0 0 9px">{svg}{search}{ctrls}</div><div class="mrail">{tabs_html}<div class="bd">{body}</div></div></div>'
    return f'<section class="card grow" aria-label="Sky map"><header><h3>{title}</h3><span class="menu">&#8943;</span></header>{inner}</section>'

def rail_body(tab, readonly=False, pick=False):
    if tab == 'plan':
        rows = ''.join([
            '<div class="row"><span class="num n1">1</span><div class="nm"><b>M 31 Andromeda Galaxy</b><span>19:05 to 22:20 &#183; LRGB 2 h 24</span></div><span class="badge ok">Done</span></div>',
            '<div class="row sel"><span class="num n2">2</span><div class="nm"><b>M 42 Orion Nebula</b><span>not before 22:30 &#183; L 40 min</span></div><span class="badge run">Now</span></div>',
            '<div class="row"><span class="num n3">3</span><div class="nm"><b>NGC 2244 Rosette</b><span>00:45 to 05:30 &#183; Ha, OIII 5 h</span></div><span class="menu" style="color:var(--faint)">&#8943;</span></div>',
            '<div class="warnline" style="padding-left:34px">3 goes below 30&deg; at 04:50: 8 frames lost</div>'])
        extra = '' if readonly else '<div class="btnrow"><button class="ghost">Find a target</button><span class="sp"></span><button class="link">Exposures in Sequence &#8594;</button></div>'
        ro = '<div class="why">Plans and framing are edited on an iPad or a laptop.</div>' if readonly else ''
        return night_strip(label=True) + rows + extra + ro
    if tab == 'target':
        add = '<div class="btnrow"><button class="pri">Add to this night</button><button class="ghost">Cancel</button></div>' if pick else (
            '<div class="btnrow"><button class="pri">Add to plan</button><button>Use as target</button><button>Frame</button><button class="icon-btn">&#8943;</button></div>'
            '<div class="sep"></div><div class="btnrow"><button>Go there now</button><button class="new">Live stack&#8230;</button></div><div class="why">Both ask first, naming the target and the distance; the box checks the Sun guard.</div>')
        if readonly:
            add = '<div class="why">Read only on a phone.</div>'
        return ('<div><b style="font-size:16px">M 78</b><div class="why" style="font-size:12.5px">Reflection nebula in Orion &#183; 8&prime; x 6&prime; &#183; mag 8.3</div></div>'
                + alt_curve(color='#F2652A', now=0.55, window=(0.18, 0.78)) +
                '<dl class="kv"><dt>Now</dt><dd>41&deg; high, south-east &#183; <span class="okline">up now</span></dd><dt>Tonight</dt><dd>above 30&deg; 20:30 to 03:30</dd><dt>Moon</dt><dd>95&deg; away, 95 % lit</dd></dl>' + add)
    if tab == 'frame':
        return ('<div class="row sel"><span class="num n2">2</span><div class="nm"><b>M 42 Orion Nebula</b><span>Refractor 400 mm &#183; 1.9&deg; x 1.3&deg; &#183; 1.62&Prime;/px</span></div></div>'
                '<div class="field">Angle<div class="btnrow"><button>&minus;</button><span class="inp" style="width:84px">&minus;14&deg;</span><button>+</button><button class="ghost">Along the object</button></div></div>'
                '<div class="field">Nudge<div class="btnrow"><button>&#9664;</button><button>&#9650;</button><button>&#9660;</button><button>&#9654;</button><span class="inp sel" style="width:80px">5&prime;</span></div></div>'
                '<div class="btnrow"><button class="pri">Use this framing for 2</button></div><div class="sep"></div><div class="btnrow"><button>Go there now</button></div>'
                '<div class="why">Mosaic: later.</div>')
    return ''

# ------------------------------------------------------------------ 03 Plan
def plan_toolbar(short=False):
    return ('<span class="inp sel" style="font-weight:700">Plan: Winter three</span>'
            '<span class="inp sel">Night: Mon 21 Dec</span>'
            '<button class="ghost" style="color:var(--warn)">&#9650; 1 warning</button>'
            '<span class="sp"></span>' + ('' if short else '<button class="ghost" disabled>Save</button><span class="quiet">saved on the box, revision 4</span>') + '<button class="ghost">Column</button>')

def p_plan():
    lap = device('laptop', 'plan', f'<div class="ws one"><div class="col">{map_component("plan", 1208, 604)}</div></div>', plan_toolbar())
    lap2 = device('laptop', 'plan', f'<div class="ws one"><div class="col">{map_component("target", 1208, 604, sel=(0.36, 0.30))}</div></div>', plan_toolbar())
    colcards = (card('Projects', '<div class="row"><span class="num n1">1</span><div class="nm"><b>M 31</b><span>4 h 10 of 6 h &#183; next good night Tue 22</span></div></div><div class="row"><span class="num n3">3</span><div class="nm"><b>NGC 2244</b><span>0 of 10 h &#183; tonight</span></div></div>')
                + card('Target planner', '<div class="why">Ranked for tonight. A row selects the object on the map.</div><div class="row"><div class="nm"><b>M 78</b><span>Reflection nebula &#183; 7 h dark</span></div><span class="badge">64&deg;</span></div><div class="row"><div class="nm"><b>M 1</b><span>Remnant &#183; 6 h dark</span></div><span class="badge">70&deg;</span></div>')
                + card('Saved targets and import', '', cls='strip'))
    lap3 = device('laptop', 'plan', f'<div class="ws" style="grid-template-columns:1fr 300px"><div class="col">{map_component("plan", 900, 604, sheet=False, rail_w=344)}</div><div class="col new">{colcards}</div></div>', plan_toolbar())
    ipp = device('ipadp', 'plan', f'<div class="ws one"><div class="col">{map_component("plan", 690, 830, sheet=True)}</div></div>', plan_toolbar(short=True), run='running')
    month = ('<div class="pop new" style="left:240px;top:96px;width:360px"><h4>The plan&#39;s night</h4><div class="btnrow"><button class="icon-btn">&#9664;</button><b style="flex:1;text-align:center">December 2026</b><button class="icon-btn">&#9654;</button></div>'
             '<div style="display:grid;grid-template-columns:repeat(7,1fr);gap:4px;font-size:12px;text-align:center">' + ''.join(f'<span style="padding:6px 0;border-radius:6px;{"background:var(--accent);color:#0e0c0b;font-weight:700" if d == 21 else "background:var(--raised)" if d > 14 and d < 29 else "color:var(--faint)"}">{d}</span>' for d in range(1, 32)) +
             '</div><div class="why">Brighter cells: more dark hours for this plan, with the Moon. Tue 22 is the best of the next 30 nights.</div></div>')
    lap4 = lap.replace('<div class="wsp">', '<div class="wsp" style="position:relative">' + month, 1)
    body = ('<div class="frames">' + fr('Laptop 1280 x 800, Plan tab. <span class="count">21 controls</span> (built: 59). One map component (ADR 0084): search on the map, rail with Target, Plan, Frame. The workspace column starts hidden (<i>Column</i>), so the rail docks.', lap)
            + fr('Target tab after a search: <i>Add to plan</i> primary, <i>Go there now</i> and <i>Live stack&#8230;</i> ask in place.', lap2)
            + fr('<i>Column</i> open: Projects, Target planner, Saved targets (300 px). The map panel stays at 900 px, so its rail stays docked.', lap3)
            + fr('The <i>Night</i> picker: Month is a calendar in a pop-over of the toolbar (built in L8a-2 as a toolbar button), not a third view.', lap4)
            + fr('iPad portrait 768 x 1024: the same component as a sheet inside the panel (ADR 0084 width rule).', ipp) + '</div>')
    notes = '''<h2>Plan: what changed from the built screen</h2><ul>
<li>Built: map + seven right-column panels (Plan, Target planner, Target card, Tonight timeline, Projects, Saved targets) + toolbar Dry run, Tonight, Month, Projects. The map component slices S2 and S3 move Target card and Plan into the map's rail; this set takes the same step for the toolbar: <b>Dry run</b> becomes the <i>1 warning</i> button (the Check pop-over, same in Sequence), <b>Tonight</b> is the night strip at the top of the Plan tab, <b>Month</b> is the night picker, <b>Projects</b> moves to the Column.</li>
<li>Rows: number in the target's colour, name, one line of when and what, a state badge. A warning is a line under its row, in amber with a triangle (never a red "2 warnings" pill on every row).</li>
<li>The plan rows show the exposures as a summary only ("LRGB 2 h 24"). Exposures are edited in Sequence (<i>Exposures in Sequence &#8594;</i>).</li></ul>'''
    write('03-plan.html', page('Plan', 'Plan: choose the targets on the map', '<p>Map page archetype: one map component (ADR 0084) fills the workspace; secondary cards live behind <i>Column</i>.</p>', '03-plan.html', body, notes))

# ------------------------------------------------------------------ 04 Frame
def p_frame():
    right = (card('Last solve', '<dl class="kv"><dt>Solved</dt><dd>23:12, 4 s</dd><dt>Off target</dt><dd>0.4&prime; (inside 1&prime;)</dd><dt>Angle</dt><dd>&minus;13.6&deg;</dd></dl><div class="btnrow"><button>Solve now</button><button>Sync the mount</button></div>', badge=('ok', 'Centred'))
             + card('Mount', '<dl class="kv"><dt>Points at</dt><dd>RA 5h 35m 17s &#183; Dec &minus;5&deg; 23&prime;</dd><dt>Side</dt><dd>east, flip at 23:58</dd></dl><div class="btnrow"><button>&#9664;</button><button>&#9650;</button><button>&#9660;</button><button>&#9654;</button><span class="inp sel">8x</span></div><div class="why">Hold to move. Greyed while a frame is exposing, with its reason.</div>', badge=('ok', 'Tracking')))
    lap = device('laptop', 'frame', f'<div class="ws" style="grid-template-columns:1fr 300px"><div class="col">{map_component("frame", 900, 604)}</div><div class="col">{right}</div></div>', plan_toolbar())
    body = '<div class="frames">' + fr('Laptop 1280 x 800. <span class="count">24 controls</span> (built: 37, two cards "Coming soon"). The Frame tab is the same component as Plan&#39;s; the column holds what is about the mount, not the map. No Rotator card without a rotator.', lap) + '</div>'
    notes = '''<h2>Frame</h2><ul><li>Built: the map shows a different part of the sky than in Plan (the map keeps a view per workspace without a target). Here the map opens <b>on the selected target with its frame</b> (the workspace selection, shell.md).</li>
<li>Field and mosaic and Last solve were two "Coming soon" cards: unbuilt panels do not take space (see the language sheet). Rotator was a strip saying "Not connected": the rotator rule of the solar screen (absent without one) holds in deep sky too.</li></ul>'''
    write('04-frame.html', page('Frame', 'Frame: aim, angle and centre', '<p>Map page archetype, the <code>frame</code> profile of the same component.</p>', '04-frame.html', body, notes))

# ------------------------------------------------------------------ Sequence (direction A)
def tgt_cards(sel=2, w3=True, state='running', show_add=True, compact=False):
    def blk(f, n, s, done, tot, ok=False):
        pct = done / tot * 100
        return f'<div class="blk"><span class="f">{f}</span><span class="prog{" ok" if ok else ""}"><i style="width:{pct:.0f}%"></i></span><span class="n">{n} x {s}</span><span class="n">{done} of {tot}</span></div>'
    st = {'running': [('ok', 'Done', '19:05 to 22:20'), ('run', 'Running', '22:30 to 00:40'), ('', 'Waiting', '00:45 to 05:30')],
          'idle': [('', 'Planned', '19:05 to 22:20'), ('', 'Planned', 'not before 22:30'), ('', 'Planned', '00:45 to 05:30')]}[state]
    d1 = 36 if state == 'running' else 0
    c1 = (f'<div class="tgt{" sel" if sel == 1 else ""}"><div class="hd"><span class="num n1">1</span><b>M 31</b><span class="why">Andromeda Galaxy</span><span class="when"><span class="badge {st[0][0]}">{st[0][1]}</span> {st[0][2]}</span></div>'
          + blk('L', 36, '120 s', d1, 36, True) + ('' if compact else blk('R', 12, '120 s', 12 if d1 else 0, 12, True) + blk('G', 12, '120 s', 12 if d1 else 0, 12, True) + blk('B', 12, '120 s', 12 if d1 else 0, 12, True)) + '</div>')
    c2 = (f'<div class="tgt{" sel" if sel == 2 else ""}"><div class="hd"><span class="num n2">2</span><b>M 42</b><span class="why">Orion Nebula</span><span class="when"><span class="badge {st[1][0]}">{st[1][1]}</span> {st[1][2]}</span></div>'
          + blk('L', 40, '60 s', 23 if state == 'running' else 0, 40) + '</div>')
    c3 = (f'<div class="tgt{" sel" if sel == 3 else ""}"><div class="hd"><span class="num n3">3</span><b>NGC 2244</b><span class="why">Rosette Nebula</span><span class="when"><span class="badge {st[2][0]}">{st[2][1]}</span> {st[2][2]}</span></div>'
          + blk('Ha', 30, '300 s', 0, 30) + blk('OIII', 30, '300 s', 0, 30)
          + ('<div class="warnline" style="padding-left:32px">Below 30&deg; from 04:50: 8 OIII frames will not fit. <button class="link">Fix&#8230;</button></div>' if w3 else '') + '</div>')
    add = '<button class="ghost new" style="justify-content:flex-start;border-style:dashed">+ Add target</button>' if show_add else ''
    return c1 + c2 + c3 + add

def night_doc(sel=2, state='running', strip=True, compact=False, show_add=True):
    start = '<div class="step"><b>Start</b>cooler to &minus;10 &deg;C &#183; unpark &#183; wait until the Sun is 18&deg; down (18:31)</div>'
    end = '<div class="step"><b>End</b>at dawn or when done &#183; warm the cooler &#183; park</div>'
    rules = '<div class="step"><b>All night</b>flip 5 min after the meridian &#183; autofocus every 60 min &#183; dither every 3 frames &#183; if a target fails: skip it</div>'
    s = night_strip() if strip else ''
    return (f'<section class="card grow new" aria-label="Night"><header><h3>Night</h3><span class="why">3 targets &#183; 7 h 10 min &#183; 214 frames</span><span class="menu">&#8943;</span></header>'
            f'<div class="bd scroll" style="gap:8px">{s}{start}{tgt_cards(sel, state=state, compact=compact, show_add=show_add)}{end}{rules}</div></section>')

def inspector(kind='target', adv_open=False, running=True, preset_pick=False):
    if kind == 'target':
        presets = '<div class="seg" style="flex-wrap:wrap">' + ''.join(f'<button class="{"on" if p == "L only" else ""}">{p}</button>' for p in ['LRGB', 'L only', 'SHO', 'Ha + OIII', 'Colour camera']) + '</div>'
        table = ('<table class="tbl"><tr><th>Filter</th><th>Seconds</th><th>Frames</th><th>Gain</th><th>Total</th><th></th></tr>'
                 '<tr><td><span class="inp sel">L</span></td><td><span class="inp">60</span></td><td><span class="inp">40</span></td><td><span class="inp">100</span></td><td>40 min</td><td>&#8943;</td></tr></table>'
                 '<button class="ghost" style="align-self:flex-start">+ Row</button>')
        when = ('<div class="btnrow" style="gap:12px"><div class="field" style="flex:1">Start<span class="inp sel">Not before 22:30</span></div><div class="field" style="flex:1">End<span class="inp sel">When done</span></div></div>')
        adv_sum = '<span>offset 50 &#183; bin 1 &#183; above 30&deg; &#183; centre at start &#183; files M42_L</span>'
        adv_body = ('<div class="btnrow" style="gap:10px"><div class="field" style="flex:1">Offset<span class="inp">50</span></div><div class="field" style="flex:1">Bin<span class="inp sel">1</span></div></div>'
                    '<div class="btnrow" style="gap:10px"><div class="field" style="flex:1">Lowest<span class="inp">30&deg;</span></div><div class="field" style="flex:1">Moon at least<span class="inp">30&deg;</span></div></div>'
                    '<div class="sw on"><span class="tr"></span>Centre at start (plate solve)</div><div class="btnrow" style="gap:10px"><div class="sw"><span class="tr"></span>Autofocus at start</div><div class="field" style="flex:1">and every<span class="inp sel">off (N frames)</span></div></div>'
                    '<div class="btnrow" style="gap:10px"><div class="field" style="flex:1">Order<span class="inp sel">Filter by filter</span></div><div class="field" style="flex:1">If it fails<span class="inp sel">Skip the target</span></div></div>'
                    '<div class="field">Files<span class="inp">M42_L</span></div>')
        adv = f'<details class="adv"{" open" if adv_open else ""}><summary>Advanced {adv_sum}</summary><div style="display:flex;flex-direction:column;gap:8px;margin-top:8px">{adv_body}</div></details>'
        head = ('<div class="btnrow"><span class="num n2">2</span><b style="font-size:16px">M 42</b><span class="why">Orion Nebula</span><span class="sp"></span><button class="link">Show in Plan</button></div>'
                + alt_curve(color='#5fd8ee', window=(0.38, 0.57)))
        warn = ''
        live = '<div class="why">Running: a change applies at once, with Undo.</div>' if running else ''
        b = head + warn + '<div class="field">Exposures</div>' + presets + table + when + adv + live
        return card('Inspector', b, cls='new', menu=True).replace('<div class="bd">', '<div class="bd scroll">')
    if kind == 'target3':
        b = ('<div class="btnrow"><span class="num n3">3</span><b style="font-size:16px">NGC 2244</b><span class="why">Rosette Nebula</span></div>'
             '<div class="warnline">Below 30&deg; from 04:50: 8 OIII frames will not fit.</div><div class="btnrow"><button>Take 22 OIII instead</button><button>Lower the limit to 25&deg;</button><button class="ghost">Ignore</button></div>'
             + alt_curve(color='#b48cff', now=0.62, window=(0.64, 0.97)) +
             '<div class="field">Exposures</div><table class="tbl"><tr><th>Filter</th><th>Seconds</th><th>Frames</th><th>Total</th></tr><tr><td>Ha</td><td>300</td><td>30</td><td>2 h 30</td></tr><tr><td>OIII</td><td>300</td><td>30</td><td>2 h 30</td></tr></table>')
        return card('Inspector', b, cls='new')
    if kind == 'start':
        b = ('<b style="font-size:16px">Start of the night</b><div class="sw on"><span class="tr"></span>Cool the camera to</div><span class="inp" style="width:100px">&minus;10 &deg;C</span>'
             '<div class="sw on"><span class="tr"></span>Unpark the mount (only if the box parked it)</div><div class="field">Wait until the Sun is<span class="inp sel">18&deg; below (astronomical dark)</span></div>'
             '<details class="adv"><summary>Advanced <span>autofocus at start: off</span></summary></details>')
        return card('Inspector', b, cls='new')

def seq_toolbar(short=False):
    return ('<span class="inp sel" style="font-weight:700">Plan: Winter three</span>' + ('' if short else '<button class="ghost" disabled>Save</button><span class="quiet">saved on the box, revision 4</span>') +
            '<button class="ghost">Undo</button><button class="ghost" disabled>Redo</button><button class="ghost" style="color:var(--warn)">&#9650; 1 warning</button><span class="sp"></span>')

def p_sequence():
    lap = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc()}</div><div class="col">{inspector()}</div></div>', seq_toolbar())
    ipad = device('ipad', 'sequence', f'<div class="ws" style="grid-template-columns:1fr 340px"><div class="col">{night_doc(compact=True)}</div><div class="col">{inspector()}</div></div>', seq_toolbar(short=True))
    sheet_ins = ('<div class="sheet" style="height:46%"><div class="grab"></div><div style="padding:6px 12px 12px;display:flex;flex-direction:column;gap:10px;overflow:hidden">'
                 + inspector().split('<div class="bd scroll">', 1)[1].rsplit('</div></section>', 1)[0] + '</div></div>')
    ipp_main = f'<div class="ws one"><div class="col" style="position:relative">{night_doc(compact=True)}{sheet_ins}</div></div>'
    ipp = device('ipadp', 'sequence', ipp_main, seq_toolbar(short=True))
    ph = phone('run', '<div style="font-weight:700">Tonight &#183; Winter three</div>' + night_strip(label=False) +
               ''.join(tgt_cards(sel=2, compact=True, show_add=False).replace('padding-left:32px', 'padding-left:0').replace('grid-template-columns:54px 1fr 70px 120px', '')) +
               '<div class="why">Read only on a phone. The night is edited on an iPad or a laptop.</div>', run='running')
    ph = re.sub(r'<span class="why">[A-Z][a-z]+ (Galaxy|Nebula)</span>', '', ph)
    ph = ph.replace('class="blk"', 'class="blk" style="grid-template-columns:34px 1fr 62px 50px;padding-left:0;font-size:12px"')
    body = ('<div class="frames">'
            + fr('Laptop 1280 x 800, running, M 42 chosen. <span class="count">Night: 4 + 1 per target &#183; Inspector: 16 visible</span> (built Target form: 69 controls and 729 words in a 120 px window above Run state).', lap)
            + fr('iPad landscape 1024 x 768: Night + a 340 px Inspector; one filter row per target in the cards.', ipad)
            + fr('iPad portrait 768 x 1024: Night full width; the Inspector is a sheet inside the panel (the same width rule as the map component).', ipp)
            + fr('Phone 390 x 844, the Run screen: read only, the same night strip and cards.', ph) + '</div>')
    notes = '''<h2>Sequence = build and run the night (direction A, recommended)</h2><ul>
<li><b>The night is THE document.</b> Main area: the Night panel (today's <code>ds.sequence_tree</code>, editable): the night strip, Start, the targets as cards with one row per filter and progress, End, All night. Exactly the 2026-12-19 mockup's Plan tab, given the main area.</li>
<li><b>One Inspector</b> (today's <code>ds.inspector</code>) for what is chosen: a target, a row, Start, End or All night. Simple by default: preset, the exposure table, Start and End. Everything else is one <i>Advanced</i> fold whose closed line says what it holds.</li>
<li><b>Presets</b> fill the table: LRGB, L only, SHO, Ha + OIII, Colour camera (matched to the wheel's filter names; an unmatched filter is greyed with its reason). No schema change.</li>
<li><b>Warnings sit on their step</b> (amber line with a fix), and the same count is the toolbar's <i>1 warning</i> button (the Check pop-over, shared with Plan). No Dry run tab.</li>
<li><b>No map.</b> The Inspector shows the target's curve for tonight and <i>Show in Plan</i>; <i>+ Add target</i> uses the map component's search (see <a href="06-sequence-flows.html">flows</a>).</li>
<li><b>Run controls in one place:</b> the run bar. No Start in the Inspector, no hand run (<i>Start N frames</i>), no Run state panel under the tabs.</li>
<li>Gone from this page (to where they belong): tracking card and profile card (Equipment check lines), Video/Still (a run sets the camera), Centre on, Solve, Sync (Frame), Find a target (Plan), Tonight panel (the strip), Meridian flip and Decision log strips (Monitor, Logs). Save stays greyed with "saved on the box, revision 4" (owner, 2026-12-21).</li></ul>'''
    write('05-sequence.html', page('Sequence A', 'Sequence: the night as one document (recommended, direction A)', '<p>Document page archetype: the document in the main area, one Inspector on the right, the run bar at the foot.</p>', '05-sequence.html', body, notes))

def p_sequence_flows():
    search_pop = ('<div class="pop new" style="left:150px;top:440px;width:430px"><div class="inp search" style="background:var(--bg)">&#128269;&nbsp; M 7</div>'
                  '<div class="btnrow" style="gap:6px"><span class="chip">Tonight&#39;s best</span><span class="chip">My lists</span></div>'
                  '<div class="row"><div class="nm"><b>M 78</b><span>Reflection nebula, Orion &#183; above 30&deg; 20:30 to 03:30</span></div><button>Add</button></div>'
                  '<div class="row"><div class="nm"><b>M 74</b><span>Galaxy, Pisces &#183; above 30&deg; until 22:10</span></div><button>Add</button></div>'
                  '<div class="row"><div class="nm"><b>M 76</b><span>Planetary nebula, Perseus &#183; all night</span></div><button>Add</button></div>'
                  '<div class="btnrow"><button class="ghost">Choose on the map&#8230;</button><span class="why">The search of the map component (S1), without the map.</span></div></div>')
    lap1 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc()}</div><div class="col">{inspector()}</div></div>', seq_toolbar()).replace('<div class="wsp">', '<div class="wsp" style="position:relative">' + search_pop, 1)
    preset_ins = card('Inspector', '<div class="btnrow"><span class="num" style="background:#ffd04d">4</span><b style="font-size:16px">M 78</b><span class="why">added, Undo in the status bar</span></div>'
                      + alt_curve(color='#ffd04d', window=(0.18, 0.78)) +
                      '<div class="field">How do you want to image it?</div><div style="display:grid;grid-template-columns:1fr 1fr;gap:8px"><button>LRGB<br></button><button class="pri">L only</button><button>SHO</button><button disabled>Ha + OIII</button><button>Colour camera</button><button>Custom</button></div>'
                      '<div class="why">Ha + OIII is greyed: the filter wheel has no OIII.</div><div class="why">Fills: L 60 x 120 s, after 3 &#183; NGC 2244 (02:00 to 04:00 fits).</div>', cls='new')
    lap2 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc(sel=0)}</div><div class="col">{preset_ins}</div></div>', seq_toolbar())
    pick_main = f'<div class="ws one" style="position:relative"><div class="col">{map_component("pick", 1208, 604, sel=(0.36, 0.30), pick=True, title="Choose a target for the night")}</div></div>'
    lap3 = device('laptop', 'sequence', pick_main, seq_toolbar())
    lap4 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc()}</div><div class="col">{inspector(adv_open=True)}</div></div>', seq_toolbar())
    lap5 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc(sel=3)}</div><div class="col">{inspector("target3")}</div></div>', seq_toolbar())
    lap6 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc(sel=0, state="idle")}</div><div class="col">{inspector("start")}</div></div>', seq_toolbar(), run='idle', running=False)
    body = ('<div class="frames">'
            + fr('1. <b>+ Add target</b>: the map component&#39;s search as a pop-over (one search in the app). <i>Choose on the map&#8230;</i> opens step 3.', lap1)
            + fr('2. After a pick: the target is added (Undo), the Inspector asks for a preset. One tap and it is done.', lap2)
            + fr('3. <i>Choose on the map&#8230;</i>: the SAME map component over the main area, profile <code>pick</code> (Target tab only, primary <i>Add to this night</i>). Closes back to the night.', lap3)
            + fr('4. The Advanced fold open: the rarely used fields, still one column, no scroll on a laptop.', lap4)
            + fr('5. A warning on its step: the Inspector leads with it and offers the fixes.', lap5)
            + fr('6. Before the night: Start chosen; the run bar says Ready, with <i>Start the night</i> and the warning count.', lap6) + '</div>')
    write('06-sequence-flows.html', page('Sequence flows', 'Sequence: adding a target, presets, Advanced, warnings', '<p>The flows of direction A.</p>', '06-sequence-flows.html', body, ''))

def p_sequence_alt():
    # B: target table
    left = ''.join(f'<div class="row{" sel" if i == 2 else ""}"><span class="num n{i}">{i}</span><div class="nm"><b>{n}</b><span>{t}</span></div></div>' for i, n, t in [(1, 'M 31', '19:05 to 22:20'), (2, 'M 42', 'not before 22:30'), (3, 'NGC 2244', '00:45 to 05:30')])
    left = card('Targets', left + '<button class="ghost" style="border-style:dashed">+ Add target</button><div class="sep"></div><div class="step"><b>Start</b>cool, wait for dark</div><div class="step"><b>End</b>warm, park</div>')
    tbl = card('M 42 Orion Nebula', '<div class="btnrow"><div class="field">Start<span class="inp sel">Not before 22:30</span></div><div class="field">End<span class="inp sel">When done</span></div><span class="sp"></span><button class="ghost">Steps view</button></div>'
               '<table class="tbl"><tr><th>On</th><th>Filter</th><th>Seconds</th><th>Frames</th><th>Gain</th><th>Bin</th><th>Done</th><th>Total</th></tr>'
               '<tr><td>&#10003;</td><td><span class="inp sel">L</span></td><td><span class="inp">60</span></td><td><span class="inp">40</span></td><td><span class="inp">100</span></td><td><span class="inp sel">1</span></td><td>23</td><td>40 min</td></tr>'
               '<tr><td colspan=8><button class="ghost">+ Row</button> <button class="ghost">Preset&#8230;</button></td></tr></table>' + alt_curve(color='#5fd8ee', window=(0.38, 0.57)), cls='grow')
    lapB = device('laptop', 'sequence', f'<div class="ws" style="grid-template-columns:320px 1fr"><div class="col">{left}</div><div class="col">{tbl}</div></div>', seq_toolbar())
    # C: timeline main
    big = night_strip().replace('height:58px', 'height:150px').replace('top:12px;height:16px', 'top:40px;height:46px').replace('height:16px;border-radius:4px', 'height:46px;border-radius:6px')
    tl = card('Night timeline', big + '<div class="why">Drag a bar to move a target; drag its end to change its frames (every drag has a number field in the Inspector).</div>', cls='grow')
    lapC = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{tl}</div><div class="col">{inspector()}</div></div>', seq_toolbar())
    # Layout A as decided on 2026-12-19 (map main, plan in a tabbed side panel), in the new language, for the owner's comparison
    mapc = (f'<section class="card grow" aria-label="Sky map"><header><h3>Sky map</h3><span class="why">the whole plan &#183; never moves the mount</span><span class="sp"></span><button class="ghost">Map only</button></header>'
            f'<div class="map" style="border-radius:0 0 9px 9px">{skymap(800, 560, frame_on=0)}</div></section>')
    side = ('<section class="card grow" aria-label="Plan"><div class="tabs"><a href="#" class="on">Night</a><a href="#">Inspector</a><a href="#">Check</a></div><div class="bd scroll" style="gap:8px">'
            + night_strip(label=False) + tgt_cards(sel=2, compact=True) + '</div></section>')
    lapA19 = device('laptop', 'sequence', f'<div class="ws" style="grid-template-columns:1fr 400px"><div class="col">{mapc}</div><div class="col">{side}</div></div>', seq_toolbar())
    body = ('<div class="frames">' + fr('<b>Layout A as the owner decided it on 2026-12-19</b> (<a href="../mockups-deepsky-sequence-monitor-2026-12-19/seq-A-laptop.html">seq-A-laptop</a>; sky-map.md Q3, Q4, Q10, Q12): the map of the whole plan in the main area, the plan in a tabbed side panel (Night first, Inspector, Check), Map only. Redrawn in the new language so it can be compared with direction A of this review on equal terms. Framing (<i>Use this framing</i>, <i>Rotate to match</i>) left it for Frame (Q6). <b>Owner question O1.</b>', lapA19)
            + fr('<b>B. Target table</b> (ASIAIR Plan, SGP): targets on the left, the chosen target&#39;s exposure table on the right, the steps behind <i>Steps view</i>. Familiar, but Start, End and All night become second-class, and a second view of the same thing comes back.', lapB)
            + fr('<b>C. Timeline first</b> (Ekos-like scheduling view): the night as big bars; the Inspector edits. Good to see time, poor at showing filters and progress; drags need number twins anyway.', lapC) + '</div>')
    notes = '<h2>Why A</h2><ul><li>A keeps ONE document (the tree the box runs) and shows exactly what will run, in order, with progress. B splits it into a list and a table; C hides the exposures.</li><li>A is the 2026-12-19 approved look (target cards with filter rows) given the main area, so nothing new to learn.</li></ul>'
    write('07-sequence-alternatives.html', page('Sequence B and C', 'Sequence: the two other directions', '<p>Drawn at laptop size only, to compare.</p>', '07-sequence-alternatives.html', body, notes))

# ------------------------------------------------------------------ 16 Sequence: the earlier designs kept
def p_sequence_more():
    CAN = '<a href="https://claude.ai/artifact/5LWxh2ZTXasRSdvwARJuMH">canvas</a>'
    def ins(title, b):
        return card('Inspector', f'<b style="font-size:16px">{title}</b>' + b, cls='new').replace('<div class="bd">', '<div class="bd scroll">')
    def trow(n, name, val, on=True):
        return f'<div class="row" style="min-height:40px"><span class="num" style="background:var(--raised);color:var(--fg)">{n}</span><div class="nm"><b>{name}</b><span>{val}</span></div><div class="sw{" on" if on else ""}" style="flex:none"><span class="tr"></span></div></div>'
    # 1 All night: triggers in the fixed order + If it fails
    allnight = ins('All night', '<div class="why">When two are due, in this order (SQ-End, fixed):</div>'
        + trow(1, 'Unsafe', 'park, wait up to 120 min, then skip to End') + trow(2, 'Meridian flip', '5 to 20 min after; then centre, focus, guide')
        + trow(3, 'Recentre', 'drift over 2&prime;') + trow(4, 'Autofocus', 'every 1.0 &deg;C &#183; HFR up 10 % over 8 &#183; filter change') + trow(5, 'Dither', 'every 3 frames, 5 px, settle 1.5 px for 10 s')
        + '<div class="why">Flip guard: nothing starts that would straddle the flip.</div><div class="sep"></div>'
        '<div class="field">If a step fails (default for every step)</div><div class="btnrow" style="gap:10px"><div class="field" style="flex:1">Tries<span class="inp">2</span></div><div class="field" style="flex:1">Wait between<span class="inp">30 s</span></div><div class="field" style="flex:1.6">Then<span class="inp sel">Skip the target</span></div></div>'
        '<div class="why">Then: carry on &#183; skip the target &#183; skip to End &#183; stop the night. A target or a step can override it (its Advanced fold).</div>'
        '<details class="adv"><summary>Advanced <span>guide stars lost: keep exposing &#183; when a condition ends during a frame: finish it</span></summary></details>'
        '<button class="ghost" style="align-self:flex-start">+ Add a trigger&#8230;</button>')
    lap1 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc(sel=0)}</div><div class="col">{allnight}</div></div>', seq_toolbar())
    # 2 End and On unsafe
    def srow(name, sub):
        return f'<div class="row" style="min-height:40px"><span style="width:14px;color:var(--faint)">&#8942;</span><div class="nm"><b>{name}</b><span>{sub}</span></div><span class="menu" style="color:var(--faint)">&#8943;</span></div>'
    end = ins('End of the night', '<div class="why">Always runs, also after <i>Skip to End</i> or a stop of the night.</div><div class="field">Ends at<span class="inp sel">Dawn (Sun 12&deg; down, 05:47) or when every target is done</span></div>'
        + srow('Stop guiding', '') + srow('Park', 'or Send home; a mount with no park of its own goes to the position the box keeps') + srow('Warm the camera', 'cooler off at once') + srow('Notify', 'night done, with the summary')
        + '<button class="ghost" style="align-self:flex-start">+ Add a step&#8230;</button>'
        '<div class="sep"></div><div class="field">If it becomes unsafe</div>' + srow('Park', 'the frame is aborted and taken again later') + srow('Wait until safe', 'safe for 10 min; gives up after 120 min, then End') + srow('Unpark and recover', 'cool, centre, focus, guide (on by default, 2026-12-21)')
        + '<div class="why">No roof or dome control in this release.</div>')
    pal = ('<div class="pop new" style="right:20px;top:120px;width:600px"><h4>Add a step</h4><input class="inp search" placeholder="Search steps" style="width:100%">'
           '<div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:4px 14px;font-size:13px">'
           + ''.join(f'<div><div class="field">{g}</div>' + ''.join(f'<div style="padding:3px 0">{i}</div>' for i in items) + '</div>' for g, items in [
               ('Camera', ['Expose', 'Switch filter', 'Cool camera', 'Warm camera']), ('Mount and solve', ['Slew and centre', 'Solve and sync', 'Park', 'Unpark', 'Send home']),
               ('Focus and guiding', ['Autofocus', 'Move focuser', 'Start guiding', 'Stop guiding', 'Dither']), ('Wait', ['Until a time', 'Until an altitude', 'Until Moon or Sun', 'Until safe']), ('Flats, darks and other', ['Darks and bias', 'Flats (auto exposure)', 'Notify', 'Annotation', 'Save checkpoint'])]) +
           '</div><div class="why">SP-Palette, first-release kinds only. Kinds that are not built are not listed (they stay in the design).</div></div>')
    lap2 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc(sel=0)}</div><div class="col">{end}</div></div>', seq_toolbar()).replace('<div class="wsp">', '<div class="wsp" style="position:relative">' + pal, 1)
    # 3 Every step: the tree view of the same document
    def tr(d, t, sub='', badge='', sel=False):
        b = f'<span class="badge {badge[0]}">{badge[1]}</span>' if badge else ''
        return f'<div class="row{" sel" if sel else ""}" style="min-height:34px;padding-left:{10 + d * 22}px"><div class="nm"><b style="font-weight:{700 if d < 2 else 500}">{t}</b><span>{sub}</span></div>{b}</div>'
    tree = ('<section class="card grow new" aria-label="Night"><header><h3>Night</h3><div class="seg" style="margin-left:8px"><button>Targets</button><button class="on">Every step</button></div><span class="menu">&#8943;</span></header><div class="bd scroll" style="gap:2px">'
            + tr(0, 'Start', '', ('ok', 'Done')) + tr(1, 'Wait until the Sun is 18&deg; down', '', ('ok', 'Done')) + tr(1, 'In parallel: cool to &minus;10 &deg;C &#183; unpark', '', ('ok', 'Done'))
            + tr(0, 'Targets') + tr(1, '1 &#183; M 31', 'LRGB', ('ok', 'Done')) + tr(1, '2 &#183; M 42', 'until 00:40 or done', ('run', 'Running')) + tr(2, 'Slew, solve and centre within 1&prime;', '', ('ok', 'Done')) + tr(2, 'Start guiding', '', ('ok', 'Done'))
            + tr(2, 'Expose L 60 s', '24 of 40', ('run', 'Running'), sel=True) + tr(1, 'If the Moon is down', 'a condition block') + tr(2, '3 &#183; NGC 2244', 'Ha, OIII', ('', 'Waiting'))
            + tr(0, 'End') + tr(1, 'Stop guiding &#183; Park &#183; Warm the camera &#183; Notify') + tr(0, 'All night', 'unsafe &#183; flip &#183; recentre &#183; autofocus &#183; dither')
            + '<button class="ghost" style="justify-content:flex-start;border-style:dashed">+ Add a step&#8230;</button></div></section>')
    stepins = ins('Expose L 60 s', '<div class="why">Running: this step is locked. Later steps can be edited; a change applies at once, with Undo.</div>'
        '<dl class="kv"><dt>Filter</dt><dd>L</dd><dt>Exposure</dt><dd>60 s, gain 100</dd><dt>Done</dt><dd>24 of 40</dd></dl>'
        '<div class="field">If it fails</div><div class="btnrow" style="gap:10px"><div class="field" style="flex:1">Tries<span class="inp">1</span></div><div class="field" style="flex:1">Timeout<span class="inp">120 s</span></div><div class="field" style="flex:1.4">Then<span class="inp sel">Default (skip target)</span></div></div>'
        '<div class="btnrow"><div class="sw on"><span class="tr"></span>Enabled</div><span class="sp"></span><button class="ghost">Save as template&#8230;</button></div>')
    lap3 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{tree}</div><div class="col">{stepins}</div></div>', seq_toolbar())
    # 4 Start sheet (opens upward from the run bar)
    startsheet = ('<div class="pop new" style="left:auto;right:20px;bottom:6px;width:520px;top:auto"><h4>Start the night</h4>'
        '<dl class="kv"><dt>Night</dt><dd>Winter three &#183; 3 targets &#183; 18:31 to 05:47</dd><dt>Expected</dt><dd>214 frames, 7 h 02 min; ends 05:30, dawn 05:47</dd></dl>'
        '<div class="warnline">1 warning: 3 &#183; NGC 2244 below 30&deg; from 04:50, 8 OIII frames will not fit.</div><div class="sw on"><span class="tr"></span>I have read the warnings (logged)</div>'
        '<div class="field">If the night is interrupted and nobody answers</div><div class="seg"><button class="on">Wait for me</button><button>Go back to the plan</button></div>'
        '<div class="why">Wait for me: nothing moves the mount until you answer; deadlines fall back to imaging without a move, then the safe End. <button class="link">Details</button></div>'
        '<div class="sw on"><span class="tr"></span>Unpark after an unsafe period (the box parked it)</div>'
        '<div class="why">Start moves the telescope: check the cables.</div><div class="btnrow"><span class="sp"></span><button class="ghost">Cancel</button><button class="pri">Start the night</button></div></div>')
    lap4 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc(sel=0, state="idle")}</div><div class="col">{inspector("start")}</div></div>', seq_toolbar(), run='idle', running=False).replace('<div class="wsp">', '<div class="wsp" style="position:relative">' + startsheet, 1)
    # 5 Check pop-over = the dry run on a model night
    check = ('<div class="pop new" style="left:330px;top:46px;width:560px"><h4>Check: the night on a model sky</h4><div class="okline">&#10003; 0 errors &#183; <span style="color:var(--warn)">&#9650; 1 warning</span></div>'
             + night_strip(label=True) +
             '<div class="row"><span class="badge warn">Warning</span><div class="nm"><b>3 &#183; NGC 2244 below 30&deg; from 04:50</b><span>8 OIII frames will not fit &#183; <button class="link">Go to the target</button></span></div></div>'
             '<div class="row"><span class="badge">Skipped</span><div class="nm"><b>Dither at 23:55</b><span>the flip is due in 3 min (flip guard)</span></div></div>'
             '<div class="row"><span class="badge">Note</span><div class="nm"><b>No master dark for OIII 300 s at &minus;10 &deg;C</b><span>Darks and flats in Equipment</span></div></div>'
             '<details class="adv"><summary>If the power is cut at 02:00 <span>Wait for me: the night would end at 05:47 with 0 more frames</span></summary></details>'
             '<div class="why">Expected: L 148, R 12, G 12, B 12, Ha 30, OIII 22 of 30. A blocking error refuses Start (no start anyway); warnings are read and logged.</div></div>')
    lap5 = device('laptop', 'sequence', f'<div class="ws wide-right"><div class="col">{night_doc(sel=3, state="idle")}</div><div class="col">{inspector("target3")}</div></div>', seq_toolbar(), run='idle', running=False).replace('<div class="wsp">', '<div class="wsp" style="position:relative">' + check, 1)
    # 6 Run states not drawn elsewhere: refused, unsafe, unguided, pause until
    def rb(badge, b, sub, btns, color=''):
        st = f' style="border-top:2px solid var({color})"' if color else ''
        return f'<div class="runbar new"{st}><span class="badge {badge[0]}">{badge[1]}</span><div class="what"><b>{b}</b><span>{sub}</span></div><span class="sp"></span>{btns}</div>'
    states = (rb(('bad', 'Cannot start'), '1 error: 3 &#183; NGC 2244 uses OIII, the filter wheel has no OIII', 'Fix it to start. There is no start anyway.', '<button>Go to the step</button><button class="pri" disabled>Start the night</button><button class="stopm">Stop motion</button>', '--bad')
              + rb(('warn', 'Unsafe'), 'Unsafe: cloud. Parked at 01:12, waiting until safe', 'The frame was aborted and will be taken again. Safe for 10 min before going on; gives up at 03:12.', '<button class="icon-btn">&#8943;</button><button class="stopm">Stop motion</button>', '--warn')
              + rb(('warn', 'Unguided'), '2 &#183; M 42, L 25 of 40, exposing unguided', 'All guide stars lost 2 min ago. Exposing goes on; frames are marked unguided.', '<button>Pause</button><button class="icon-btn">&#8943;</button><button class="stopm">Stop motion</button>')
              + rb(('warn', 'Paused'), 'Paused until 00:30 by you', 'Frame 24 finished and saved. Tracking and guiding kept. Resumes by itself at 00:30.', '<button class="pri">Resume now</button><button class="icon-btn">&#8943;</button><button class="stopm">Stop motion</button>')
              + rb(('warn', 'Needs you'), 'Interrupted: the box restarted at 01:12 during 3 &#183; NGC 2244 Ha 23 of 30', 'The mount must move, so the run waits for you. The half frame is not counted.', '<button class="pri">Resume&#8230;</button><button>Discard the run&#8230;</button><button class="stopm">Stop motion</button>', '--warn'))
    statesbox = f'<div class="dev laptop" style="height:auto;display:flex;flex-direction:column;gap:10px;padding:14px;background:var(--bg)">{states}<div class="why">Resume&#8230; opens the recovery sheet (<a href="11-run.html">11-run</a>): what happened, what it will redo (cool, unpark, centre, focus, guide, then Ha 24), and what moves.</div></div>'
    body = ('<p class="cap" style="max-width:1280px">The detailed sequencer design (the ' + CAN + '&#39;s SQ-Form, SQ-Run, SQ-Edit, SQ-Dry, SQ-End, SQ-States, SP-Palette, SP-Pickers; <code>deep-sky/sequencer.md</code>; <code>unattended-nights.md</code>; <code>error-handling.md</code>) placed in direction A. Content as designed; only the place changes (listed in the review, section 11).</p><div class="frames">'
            + fr('1. <b>All night</b> chosen: the triggers in the fixed order (SQ-End) and the default <i>If it fails</i> (L2-7 #930, decision of 2026-12-21). <i>+ Add a trigger&#8230;</i> is SP-Pickers.', lap1)
            + fr('2. <b>End</b> chosen: the End area and <i>If it becomes unsafe</i> (SQ-End), with <i>+ Add a step&#8230;</i> (SP-Palette, first-release kinds only).', lap2)
            + fr('3. <b>Every step</b>: the same Night document shown as the tree (SQ-Run, SQ-Edit): containers, conditions, per-step <i>If it fails</i>, Enabled (disable a step), templates. The Targets view is the default; this is one switch away.', lap3)
            + fr('4. <b>Start the night</b> (run bar): warnings read, <i>Wait for me / Go back to the plan</i>, <i>Unpark after an unsafe period</i> (unattended-nights.md), the cables line (SQ-Dry).', lap4)
            + fr('5. <b>Check</b> (the toolbar&#39;s warning count): the dry run on a model night (SQ-Dry), with the power-cut walk of unattended-nights.md.', lap5)
            + fr('6. Run states from SQ-States in the run bar: Cannot start, Unsafe, Unguided, Paused until, Needs you (Interrupted).', statesbox) + '</div>')
    write('16-sequence-detail.html', page('Sequence detail', 'Sequence: the earlier detailed design, placed in direction A', '<p>Triggers, End, the step tree, the Start sheet, the Check, the run states.</p>', '16-sequence-detail.html', body, ''))

# ------------------------------------------------------------------ 08 Equipment
def p_equipment():
    def dev_row(name, sub, badge, sel=False, act=''):
        return f'<div class="row{" sel" if sel else ""}"><div class="nm"><b>{name}</b><span>{sub}</span></div>{act}<span class="badge {badge[0]}">{badge[1]}</span></div>'
    lst = ('<div class="field">Optics</div>' + dev_row('Refractor 400 mm f/5', 'with reducer &#183; 1.62&Prime;/px &#183; field 1.9&deg; x 1.3&deg;', ('', 'In use')) +
           '<div class="field">Devices</div>' +
           dev_row('Main camera', 'Simulated &#183; cooler &minus;10.0 &deg;C, 38 %', ('ok', 'Connected'), True) +
           dev_row('Guide camera', 'Simulated guide camera', ('ok', 'Connected')) +
           dev_row('Mount', 'Simulated &#183; tracking, east of the pier', ('ok', 'Connected')) +
           dev_row('Focuser', 'Simulated &#183; 12 400 steps, 4.1 &deg;C', ('ok', 'Connected')) +
           dev_row('Filter wheel', 'Simulated &#183; L R G B Ha OIII SII', ('ok', 'Connected')) +
           dev_row('Flat cover', 'not found', ('', 'Off'), act='<button>Connect</button>') +
           '<div class="why">No rotator found. Roof, power box and weather: later.</div>' +
           '<div class="field">Tasks</div>' +
           dev_row('Polar alignment', 'not measured on this setup', ('warn', 'To do'), act='<button>Start</button>') +
           dev_row('Autofocus', 'last 22:10, HFR 2.0 px at 12 400', ('ok', 'Done')) +
           dev_row('Darks and flats', 'darks for 60 s and 300 s; no flat for L', ('warn', '1 missing'), act='<button>Take&#8230;</button>'))
    ins = card('Main camera', '<dl class="kv"><dt>Model</dt><dd>Simulated camera, 3008 x 3008, 3.76 &micro;m</dd><dt>Connected</dt><dd>USB 3, port 2</dd></dl>'
               '<div class="sw on"><span class="tr"></span>Cooler</div><div class="btnrow"><div class="field">Target<span class="inp" style="width:110px">&minus;10 &deg;C</span></div><div class="field">Now<span class="inp" style="width:150px">&minus;10.0 &deg;C &#183; 38 %</span></div></div>'
               + hfr_strip(seed=12).replace('#62e38f', '#5fd8ee') + '<div class="why">Sensor temperature, last hour.</div>'
               '<details class="adv"><summary>Advanced <span>gain 100, offset 50 by default &#183; fan, anti-dew</span></summary></details>'
               '<div class="btnrow"><button class="ghost">Disconnect</button></div>', badge=('ok', 'Connected'), cls='new')
    eq = card("Equipment", lst, cls="grow new").replace('<div class="bd">', '<div class="bd scroll" style="gap:6px">')
    lap = device('laptop', 'equipment', f'<div class="ws wide-right"><div class="col">{eq}</div><div class="col">{ins}</div></div>', '', pips=('equipment',))
    ph = phone('more', '<div style="font-weight:700">Equipment</div>' + lst.replace('<button>Connect</button>', '').replace('<button>Start</button>', '').replace('<button>Take&#8230;</button>', '') + '<div class="why">Read only on a phone.</div>', run='running')
    body = '<div class="frames">' + fr('Laptop 1280 x 800. <span class="count">13 controls</span> (built: 63 over 14 panels, 9 of them strips, 7 "Coming soon"). One list (optics, devices, tasks), one Inspector.', lap) + fr('Phone: the same list, read only.', ph) + '</div>'
    notes = '''<h2>Equipment: what changed</h2><ul>
<li>Built: a grid of device cards whose buttons are the device&#39;s driver name ("Connect Simulated focuser [simulator]"), and 13 more panels, most collapsed or "Coming soon". The owner: "controls in odd places".</li>
<li>Now: a list with three groups (Optics, Devices, Tasks) and ONE Inspector for the chosen row: the camera&#39;s cooler, the mount&#39;s position and park, the focuser&#39;s position and Focus, the wheel&#39;s names, the optics. A row says its state in a word and a badge.</li>
<li>Tasks (polar alignment, autofocus, darks and flats, later the readiness check) open a <b>task sheet</b> (480 px) over Monitor&#39;s right side, beside the live picture (shell.md, multi-step flow): see <a href="09-tasks.html">Tasks</a>.</li>
<li>Storage and transfer is box-level: Settings &gt; Storage (ADR 0056), not a card here or in Review. Topology, Safety, Roof, Switches, Connect equipment, Ready: not on screen until built.</li></ul>'''
    write('08-equipment.html', page('Equipment', 'Equipment: one list, one Inspector, tasks', '<p>Document page archetype again: Sequence, Equipment, Logs share it.</p>', '08-equipment.html', body, notes))

# ------------------------------------------------------------------ 09 Tasks
def p_tasks():
    CAN = 'the approved canvas frames (<a href="https://claude.ai/artifact/5LWxh2ZTXasRSdvwARJuMH">deep-sky UI canvas</a>, PA-Start, PA-Solving, PA-Adjust, PA-Far, PA-Done, PA-Failures, PA-Phone; deep-sky/polar-alignment.md)'
    def sheet(step, badge, body, foot):
        steps = ''.join(f'<i class="{"done" if i < step else "on" if i == step else ""}"></i>' for i in range(1, 5))
        return (f'<div class="task"><header><h3>Polar alignment</h3><span class="why">Step {step} of 4</span><span class="badge {badge[0]}">{badge[1]}</span><button class="ghost">Close</button></header><div class="steps">{steps}</div>'
                f'<div style="padding:10px 12px;display:flex;flex-direction:column;gap:9px;overflow:hidden;flex:1">{body}</div>'
                f'<div class="btnrow" style="padding:10px 12px;border-top:1px solid var(--line-soft)">{foot}</div></div>')
    def chk(ok, a, b):
        return f'<div class="row" style="min-height:38px;padding:4px 10px"><span style="width:16px;color:{"var(--ok)" if ok else "var(--warn)"}">{"&#10003;" if ok else "!"}</span><div class="nm"><b style="font-weight:600">{a}</b><span>{b}</span></div></div>'
    start = sheet(1, ('', 'Before'),
        '<div class="field">Before it can start</div>' + chk(1, 'Camera open, stars in the picture', 'Still, 2 s, bin 2. 41 stars found') + chk(1, 'Plate solving ready', 'Index files cover a 67&prime; high picture') + chk(1, 'Site and clock set', 'Latitude error goes straight into the altitude error') +
        chk(1, 'Mount connected, equatorial mode, not parked', '') + chk(1, 'Nothing else moving or running', 'No recording, run, guiding, Go to or flip') + chk(0, 'Focus not checked', 'A soft picture may still solve') +
        '<div class="row" style="min-height:38px"><div class="nm"><b style="font-weight:600">Saved for setup Refractor 400 mm</b><span>30&deg;, 2 s, tolerance 2&prime;; last 1&prime; 24&Prime;, 12 Dec</span></div><button class="ghost">Restore settings</button></div>'
        '<div class="btnrow"><div class="field" style="flex:1">Start position<span class="inp sel">Near the pole, counterweight down</span></div></div>'
        '<div class="btnrow"><div class="field">Turn<div class="seg"><button class="on">Towards west</button><button>Towards east</button></div></div><div class="field">Step<span class="inp sel">30&deg; (total 60&deg;)</span></div><div class="field">Exposure<span class="inp sel">2 s, bin 2</span></div></div>'
        '<div class="field">Who turns<div class="seg"><button class="on">The box</button><button>I turn it by hand</button></div></div><div class="warnline" style="color:var(--muted)">The mount will move: RA axis only, up to 60&deg;, about 1&deg;/s. Watch the cables.</div>',
        '<button class="stopm">Stop motion</button><span class="sp"></span><button class="pri">Move and solve</button>')
    solving = sheet(2, ('run', 'Solving'),
        '<div class="row"><span class="badge ok">Solved</span><div class="nm"><b>Point 1</b><span>34 stars, Dec 88.6&deg;, 2.3 s to solve</span></div></div><div class="row sel"><span class="badge run">Try 2 of 3</span><div class="nm"><b>Point 2</b><span>plate solving, 8 s of 60 s</span></div></div><div class="row"><span class="badge">Waiting</span><div class="nm"><b>Point 3</b></div></div>'
        '<div class="prog"><i style="width:14%"></i></div><div class="why">The mount turned 30.2&deg; west and has stopped. Looking near point 1 first, then the whole sky.</div>'
        '<div class="warnline">Try 1 did not solve: 5 stars found, at least 6 to 10 are wanted. Now using 4 s instead of 2 s.</div><div class="btnrow"><button>Retry now</button><button>Change exposure</button></div>'
        '<div class="why">Closing this sheet does not stop the routine. It stays in the status bar.</div>',
        '<button class="stopm">Stop motion</button><span class="sp"></span><button>Cancel</button>')
    def adjust(far=False):
        b = bullseye(x=-0.98, y=0.55, rings=('2.5&deg;', '5&deg;'), good=0.04) if far else bullseye()
        nums = (('2&deg; 20&prime;', '3&deg; 05&prime;', '3&deg; 52&prime; (rings: 5&deg;)', 'Far off: move the tripod if a screw reaches its end. Get the dot near the centre, then Measure again.') if far else
                ('6&prime; 40&Prime;', '12&prime; 10&Prime;', '13&prime; 52&Prime; (was 34&prime; at the start)', 'Loosen one screw before tightening its opposite. Turn a little, wait for the next update; if the number grows, turn the other way.'))
        return sheet(3, ('run', 'Adjust'),
            '<div style="font-weight:600">Move the dot to the centre with the mount&#39;s screws only.</div>'
            f'<div style="display:flex;gap:12px;align-items:center">{b}<div style="display:flex;flex-direction:column;gap:8px;min-width:0">'
            f'<div><span class="why">Altitude</span><div class="big"><b>&#8593; {nums[0]}</b></div><span class="why">Too low: raise it &#183; altitude screw</span></div>'
            f'<div><span class="why">Azimuth</span><div class="big"><b>&#8592; {nums[1]}</b></div><span class="why">East: move north end west &#183; azimuth screws</span></div>'
            '<span class="okline">&#10003; 3 s ago</span></div></div>'
            f'<dl class="kv"><dt>Total error</dt><dd><b>{nums[2]}</b></dd><dt>Good enough</dt><dd>2&prime; (dashed)</dd><dt>Updates</dt><dd>every 4 to 8 s (expose and solve)</dd><dt>Fit</dt><dd>3 points, 60&deg; of turn, check 0.4&prime;</dd></dl>'
            f'<div class="why">{nums[3]}</div><div class="btnrow"><button>Pause updates</button><button>Measure again</button></div>',
            '<button class="stopm">Stop motion</button><span class="sp"></span><button class="pri">Done</button>')
    done = sheet(4, ('ok', 'Done'),
        '<div class="big"><b>&#10003; 1&prime; 24&Prime;</b><span>last live value, 21:09, not re-measured</span></div><div class="why">Altitude 0&prime; 50&Prime; low, azimuth 1&prime; 08&Prime; east.</div>'
        '<div class="warnline" style="color:var(--muted)">Tighten the screws, then repeat: tightening often shifts the axis. Repeat takes three new solves with the same settings, turning back along the same arc.</div>'
        '<dl class="kv"><dt>Previous</dt><dd>34&prime; 05&Prime; (first measurement)</dd><dt>New</dt><dd>1&prime; 24&Prime; (live, not re-measured)</dd></dl><div class="btnrow"><button>Repeat&#8230;</button><button>Save to the Refractor setup</button><button class="ghost">Restore settings</button></div>'
        '<div class="why">Restoring loads settings only. It cannot turn the screws back.</div><div class="sep"></div><div class="field">Now redo</div><div class="btnrow"><button>Solve and sync</button><span class="why">and a new guiding calibration &#183; tracking back to off, as before</span></div>',
        '<span class="sp"></span><button class="pri">Finish</button>')
    def lv(overlay):
        return card('Live view', f'<div class="pic" style="margin:0 -12px -12px">{galaxy_pic(760, 560, seed=11).replace("url(#neb11)", "none").replace("url(#neb211)", "none")}{overlay}</div>', cls='grow').replace('<div class="bd">', '<div class="bd" style="flex:1;padding-bottom:12px">')
    cross = ('<svg style="position:absolute;inset:0;width:100%;height:100%;z-index:3" viewBox="0 0 760 560"><circle cx="300" cy="300" r="16" fill="none" stroke="#5fd8ee" stroke-width="2.5"/>'
             '<line x1="300" y1="300" x2="430" y2="210" stroke="#F2652A" stroke-dasharray="6 5" stroke-width="2"/><circle cx="430" cy="210" r="16" fill="none" stroke="#F2652A" stroke-width="2.5" stroke-dasharray="5 4"/>'
             '<path d="M406 210h48M430 186v48" stroke="#F2652A" stroke-width="2"/><text x="452" y="196" fill="#fff" font-size="14" font-family="system-ui">put this star here</text></svg>'
             '<div class="ov" style="left:10px;top:10px"><span class="chip">Updating</span><span class="chip ok">&#10003; Solved 2.1 s</span><span class="chip">Total 13&prime; 52&Prime;</span></div>')
    edge = ('<svg style="position:absolute;inset:0;width:100%;height:100%;z-index:3" viewBox="0 0 760 560"><circle cx="420" cy="320" r="16" fill="none" stroke="#5fd8ee" stroke-width="2.5"/>'
            '<line x1="420" y1="320" x2="750" y2="120" stroke="#F2652A" stroke-dasharray="6 5" stroke-width="2.5"/><path d="M750 120l-22 2 10 14z" fill="#F2652A"/></svg>'
            '<div class="ov" style="right:40px;top:150px"><span class="chip acc">target is outside: 3&deg; 40&prime; this way</span></div><div class="ov" style="left:10px;top:10px"><span class="chip ok">&#10003; Solved 2.6 s</span><span class="chip">Total 3&deg; 52&prime;</span></div>')
    plain = '<div class="ov" style="left:10px;top:10px"><span class="chip">Still 2 s</span><span class="chip">41 stars</span><span class="chip">Near the pole</span></div>'
    def dev(overlay, sh):
        main = f'<div class="ws one" style="grid-template-columns:1fr 480px"><div class="col">{lv(overlay)}</div><div></div></div>'
        return device('laptop', 'equipment', main, run=None, running=False).replace('<div class="wsp">', '<div class="wsp" style="position:relative">' + sh, 1).replace('<span>Nothing running.', '<span>Polar alignment in progress &#183; nothing else running.', 1)
    phone_pa = phone('glance', '<section class="card"><header><h3>Polar alignment</h3><span class="badge run">Adjust</span></header><div class="bd"><div class="big"><b>13&prime; 52&Prime; off</b></div><div class="why">Altitude &#8593; raise 6&prime; 40&Prime; &#183; azimuth &#8592; north end west 12&prime; 10&Prime;</div><span class="okline">&#10003; 3 s ago. Controls are on the tablet.</span><button class="stopm">Stop motion</button></div></section>')
    af = ('<div class="task new"><header><h3>Autofocus</h3><span class="badge ok">Done</span><button class="icon-btn">&#10005;</button></header><div class="steps"><i class="done"></i><i class="done"></i><i class="done"></i></div>'
          '<div style="padding:12px;display:flex;flex-direction:column;gap:12px"><div class="big"><b>12 400</b><span>best position &#183; HFR 2.0 px</span></div>'
          '<div class="curve" style="height:150px"><svg viewBox="0 0 300 150" preserveAspectRatio="none"><polyline points="10,20 50,55 90,85 130,108 150,112 170,107 210,84 250,52 290,18" fill="none" stroke="#62e38f" stroke-width="2.4"/>'
          + ''.join(f'<circle cx="{x}" cy="{y}" r="4" fill="#fff"/>' for x, y in [(10, 20), (50, 55), (90, 85), (130, 108), (150, 112), (170, 107), (210, 84), (250, 52), (290, 18)]) +
          '<line x1="150" x2="150" y1="0" y2="150" stroke="#F2652A" stroke-dasharray="4 3"/></svg></div>'
          '<div class="why">9 positions, 100 steps apart, 3 s each with L (hyperbola fit, outliers left out: #896).</div><div class="btnrow"><button class="pri">Keep 12 400</button><button>Run again</button></div></div></div>')
    main = f'<div class="ws"><div class="col">{live_view("idle", 820, 560)}</div><div class="col">{card("Run", "<div>Nothing running.</div>", badge=("", "Idle"))}</div></div>'
    lap_af = device('laptop', 'monitor', main, run='idle', running=False).replace('<div class="wsp">', '<div class="wsp" style="position:relative">' + af, 1)
    body = ('<p class="cap" style="max-width:1280px">Polar alignment is <b>not redrawn</b>: these frames place ' + CAN + ' in the shared chrome, content unchanged (text, order, bullseye, the picture&#39;s cross-hair overlay, the edge arrow, the footer with Stop motion). Only the frame around them follows the language: the task sheet (480 px) beside the live view, and the run bar hidden while the sheet owns the mount.</p>'
            '<div class="frames">' + fr('PA-Start: before it can start, saved settings per setup, start position, turn, step, exposure, who turns.', dev(plain, start))
            + fr('PA-Solving: three points, tries, what the solver does.', dev(plain, solving))
            + fr('PA-Adjust: the bullseye (primary) and, on the picture, the cross-hair: a ring on a bright star and <i>put this star here</i> (secondary).', dev(cross, adjust()))
            + fr('PA-Far: several degrees off; the target is outside the picture, an arrow reaches the edge with the distance.', dev(edge, adjust(far=True)))
            + fr('PA-Done: last live value, previous and new, Repeat, save and restore per setup, what to redo.', dev(plain, done))
            + fr('PA-Phone: one status line and Stop motion.', phone_pa)
            + fr('Autofocus result, the same task-sheet frame (designed in less detail: SP-Homes Focus card; maths built in #896).', lap_af) + '</div>')
    notes = '''<h2>Polar alignment: designed, built, here</h2><p>See the table in the review (section 10). Built today (#894, #899, #911, simulators only): the bullseye, who turns, the live loop, <code>/api/polar/check</code>, inside the Equipment panel (not yet a task sheet), on the older four-position routes; not built: the engine operation (timed RA move, ADR 0068 window), the picture overlay, Repeat with previous and new, saving per setup, the PA-Start checklist as drawn, the phone line.</p>'''
    write('09-tasks.html', page('Tasks', 'Tasks: polar alignment (the approved PA-* screens), autofocus', '<p>The task sheet pattern, with the approved polar alignment content kept as designed.</p>', '09-tasks.html', body, notes))

# ------------------------------------------------------------------ 10 Review
def p_review():
    lst = ('<div class="inp search" style="background:var(--bg)">&#128269;&nbsp; <span style="color:var(--faint)">Search names and tags</span></div>'
           '<div class="field">Mon 21 Dec</div>'
           '<div class="row"><span class="num n1">1</span><div class="nm"><b>M 31</b><span>72 frames &#183; L R G B &#183; 2 h 24</span></div></div>'
           '<div class="row sel"><span class="num n2">2</span><div class="nm"><b>M 42</b><span>23 frames &#183; L &#183; running</span></div></div>'
           '<div class="field">Sun 20 Dec</div><div class="row"><div class="nm"><b>Flats</b><span>L, R, G, B masters</span></div></div><div class="row"><div class="nm"><b>Snapshot M 42 live stack</b><span>PNG and FITS</span></div></div>')
    ov = '<div class="ov" style="left:10px;top:10px"><span class="chip acc"><b>M 42</b> L &#183; frame 23 &#183; 60 s</span><span class="chip">HFR 2.1 &#183; 412 stars</span></div><div class="ov" style="right:10px;top:10px"><button class="chip">Download</button><button class="chip">Stretch</button></div>'
    viewer = card('Viewer', f'<div class="pic" style="margin:0 -12px -12px">{galaxy_pic(820, 560, seed=6)}{ov}</div>', cls='grow').replace('<div class="bd">', '<div class="bd" style="flex:1;padding-bottom:12px">')
    tb = '<div class="seg"><button class="on">Recordings</button><button>Image history</button></div><span class="sp"></span><span class="quiet">Drive 1.62 TB free &#183; <a href="#">Storage settings</a></span><button class="ghost">Manage files</button>'
    lap = device('laptop', 'review', f'<div class="ws"><div class="col">{viewer}</div><div class="col">{card("Library", lst, cls="grow")}</div></div>', tb)
    hist = card('Image history', '<table class="tbl"><tr><th>#</th><th>Time</th><th>Filter</th><th>HFR</th><th>Stars</th><th>Guiding</th><th></th></tr>' +
                ''.join(f'<tr><td>{i}</td><td>23:{10+i:02d}</td><td>L</td><td>{2.0 + (i % 3)*0.1:.1f}</td><td>{400 + i*3}</td><td>0.6&Prime;</td><td>{"<span class=badge warn>Left out</span>" if i == 19 else ""}</td></tr>' for i in range(14, 24)) + '</table>' + hfr_strip(w=760, h=80), cls='grow')
    tb2 = tb.replace('<button class="on">Recordings</button><button>Image history</button>', '<button>Recordings</button><button class="on">Image history</button>')
    lap2 = device('laptop', 'review', f'<div class="ws"><div class="col">{hist}</div><div class="col">{viewer.replace("820", "360")}</div></div>', tb2)
    body = '<div class="frames">' + fr('Laptop 1280 x 800: the picture is the main area (as in Monitor), the Library on the right. <span class="count">14 controls</span> (built: 36, three cards "Coming soon", a 340-word Storage card).', lap) + fr('Image history as the second view of the same workspace: one row per frame, the HFR line, a row opens the frame.', lap2) + '</div>'
    write('10-review.html', page('Review', 'Review: what the night made', '<p>Picture page archetype, like Monitor.</p>', '10-review.html', body, '<h2>Review</h2><ul><li>Session report and Uploads: not on screen until built. Storage: a quiet line with a link to Settings &gt; Storage.</li></ul>'))

# ------------------------------------------------------------------ 11 Run states
def p_run():
    rows = ''
    for st, cap in [('idle', 'Ready: before the night. The warning count opens the Check pop-over.'), ('waiting', 'Waiting for dark (or for a target&#39;s start).'), ('running', 'Running.'),
                    ('paused', 'Paused by you: Resume is primary.'), ('recover', 'Needs you: after a power cut or a restart (persistent-run.md). The bar turns amber and opens the sheet.'), ('ended', 'Ended.')]:
        rows += f'<p class="cap">{cap}</p><div style="width:1208px;border:1px solid var(--line-soft);border-radius:8px;overflow:hidden">{runbar(st)}</div>'
    sheet = ('<div class="dev laptop" style="height:520px;grid-template-rows:1fr auto 30px"><div style="position:relative">'
             '<div class="sheet new" style="height:380px;left:72px"><div class="grab"></div><div style="padding:6px 16px 16px;display:grid;grid-template-columns:1fr 1fr;gap:16px">'
             '<div style="display:flex;flex-direction:column;gap:8px"><h3 style="margin:0">What happened</h3><dl class="kv"><dt>01:12</dt><dd>The box restarted (power). The run was on 3 &#183; NGC 2244, Ha frame 13.</dd><dt>Kept</dt><dd>12 Ha frames, all read back.</dd><dt>Lost</dt><dd>frame 13 (half written, set aside).</dd><dt>Now</dt><dd>mount tracking, 0.2&deg; from NGC 2244; cooler back at &minus;10 &deg;C.</dd></dl></div>'
             '<div style="display:flex;flex-direction:column;gap:8px"><h3 style="margin:0">What carries on</h3><div>Re-centre on NGC 2244, then Ha frame 13 of 30. Ends 05:30 as planned.</div><div class="btnrow"><button class="pri">Carry on the night</button><button>End the night: park</button><button class="ghost">Keep it held</button></div><div class="why">Nothing moves until you choose. After 10 minutes the box carries on by itself (Settings &gt; Sequencer).</div></div></div></div></div>'
             f'{runbar("recover")}{status(False)}</div>')
    body = rows + '<div class="frames">' + fr('The recovery sheet, opened from the run bar.', sheet) + '</div>'
    notes = '''<h2>One run bar</h2><ul><li>48 px, at the foot of every workspace on a tablet or laptop, always in the same place: state badge, one sentence (what and what next), at most three buttons and a menu, Stop motion always last and never greyed. On a phone the Glance card holds the same (Stop motion first).</li>
<li>It replaces: Run state&#39;s button grid (Monitor and Sequence), Sequence&#39;s map-only foot bar, the hand run, Plan&#39;s Start. The menu holds Park, Abort, End the night now (each asks, shell.md rescue set). Nothing "Coming soon" is drawn.</li>
<li>The status bar keeps the one-line run sentence for the screens without the bar (Settings over a workspace).</li></ul>'''
    write('11-run.html', page('Run states', 'Run states and recovery: the run bar', '<p>Every state of a night in the one place.</p>', '11-run.html', body, notes))

# ------------------------------------------------------------------ 12 Guiding
def p_guiding():
    cards = ''.join(f'<div style="width:372px">{guide_card(s)}</div>' for s in ['locked', 'calib', 'lost', 'none'])
    ins = card('Guide camera', '<div class="field">Guide with</div><div class="seg"><button class="on">Guide camera</button><button>Main camera</button></div>'
               '<div class="btnrow"><div class="field">Exposure<span class="inp sel" style="width:100px">2 s</span></div><div class="field">Stars<span class="inp sel" style="width:100px">Up to 6</span></div></div>'
               '<div class="field">Aggressiveness<span class="inp sel">Normal</span></div><dl class="kv"><dt>Calibration</dt><dd>learnt 21:02, east of the pier</dd></dl><div class="btnrow"><button>Learn again</button></div>'
               '<details class="adv"><summary>Advanced <span>dither 3 px every 3 frames, settle 1.0&Prime; for 10 s</span></summary></details>', badge=('ok', 'Connected'))
    body = f'<p class="cap">The Guiding card in Monitor, four states. Same card size, one badge, one sentence, at most two buttons.</p><div class="frames">{cards}</div><p class="cap" style="margin-top:20px">The guide camera in Equipment&#39;s Inspector (settings live here, not in Monitor).</p><div style="width:400px">{ins}</div>'
    write('12-guiding.html', page('Guiding', 'Guiding', '<p>Built: "Coming soon" with three dashed boxes for what it will show.</p>', '12-guiding.html', body, ''))

# ------------------------------------------------------------------ 13 Logs
def p_logs():
    ev = [('23:40', 'Frame 23 of 40 saved', 'run', ''), ('23:38', 'Dither 3 px, settled in 8 s', 'guide', ''), ('23:31', 'Frame 21 left out: HFR 4.1 (cloud?)', 'run', 'warn'),
          ('23:12', 'Solved: 0.4&prime; off M 42, angle &minus;13.6&deg;', 'mount', ''), ('22:30', 'Started 2 &#183; M 42', 'run', ''), ('22:20', 'Done 1 &#183; M 31: 72 frames', 'run', 'ok'), ('22:10', 'Autofocus: 12 400, HFR 2.0', 'focus', '')]
    lst = '<div class="seg"><button class="on">All</button><button>Warnings</button><button>Run</button><button>Mount</button><button>Guiding</button><button>Security</button></div>' + ''.join(
        f'<div class="row{" sel" if i == 2 else ""}"><span class="why" style="width:40px">{t}</span><div class="nm"><b style="font-weight:500">{m}</b></div>{"<span class=badge " + c + ">" + c + "</span>" if c else ""}</div>' for i, (t, m, k, c) in enumerate(ev))
    ins = card('Event', '<b>Frame 21 left out</b><dl class="kv"><dt>When</dt><dd>23:31:04</dd><dt>Why</dt><dd>HFR 4.1 px, twice the last 10 (2.0)</dd><dt>File</dt><dd>kept, marked <code>rejected</code></dd></dl><div class="btnrow"><button>Open in Review</button></div>')
    tb = '<span class="sp"></span><button>Make a diagnostic file&#8230;</button>'
    lap = device('laptop', 'logs', f'<div class="ws"><div class="col">{card("Journal", lst, cls="grow")}</div><div class="col">{ins}</div></div>', tb)
    write('13-logs.html', page('Logs', 'Logs: one list, filters, one Inspector', '<p>Document page archetype. Mount commands, guide log and the audit log are filters of the one list (built: five panels).</p>', '13-logs.html', '<div class="frames">' + fr('Laptop 1280 x 800.', lap) + '</div>', ''))

# ------------------------------------------------------------------ 14 Settings
def p_settings():
    def modal(sec, body):
        rows = [('Box and access', None), ('Box', 'skybox &#183; Deep sky'), ('Security', 'password set'), ('Wi-Fi', 'Home network, 5 GHz'), ('Remote access', 'Tailscale, on'), ('Alerts', 'to one phone (ntfy)'), ('Language', 'English'),
                ('Place and computer', None), ('Site and clock', '40.0&deg;, &minus;105.0&deg;'), ('Sky', 'map, layers, slow mode Automatic'), ('Storage', '1.62 TB free'), ('Advanced', ''),
                ('Deep sky', None), ('Display', 'night, touch'), ('Layouts', 'this iPad'), ('Sequencer', 'carry on after 10 min'), ('Help', '')]
        lst = ''.join(f'<div style="font-size:11.5px;font-weight:700;color:var(--faint);letter-spacing:.06em;text-transform:uppercase;margin:10px 0 4px">{a}</div>' if b is None else
                      f'<div class="row{" sel" if a == sec else ""}" style="min-height:40px;border:0;background:{"var(--raised)" if a == sec else "transparent"}"><div class="nm"><b>{a}</b><span>{b}</span></div></div>' for a, b in rows)
        return (f'<div style="position:absolute;inset:16px 120px;background:var(--surface);border:1px solid var(--line);border-radius:12px;box-shadow:var(--shadow);display:grid;grid-template-columns:250px 1fr;grid-template-rows:52px 1fr;z-index:8;overflow:hidden">'
                f'<div style="grid-column:1/-1;display:flex;align-items:center;padding:0 16px;border-bottom:1px solid var(--line-soft)"><b style="font-size:18px;flex:1">Settings</b><button>&#10005;</button></div>'
                f'<div style="overflow:hidden;padding:4px 8px;border-right:1px solid var(--line-soft)">{lst}</div><div style="padding:14px 18px;display:flex;flex-direction:column;gap:12px;overflow:hidden">{body}</div></div>')
    al = ('<h3 style="margin:0">Alerts</h3><div class="why" style="font-size:13px">The box tells your phone when the night needs you: one alert, and one repeat after 10 minutes.</div>'
          '<div class="sw on"><span class="tr"></span>Alerts on</div><div class="field">Send to<span class="inp">ntfy topic &#183; skybox-a7f3</span></div><div class="btnrow"><button>Send a test</button></div>'
          '<div class="field">When</div><div class="sw on"><span class="tr"></span>The run stops or needs you</div><div class="sw on"><span class="tr"></span>Guiding lost for 5 minutes</div><div class="sw"><span class="tr"></span>Every target done</div>')
    wifi = ('<h3 style="margin:0">Wi-Fi</h3><div class="row sel"><div class="nm"><b>Home network</b><span>5 GHz, strong &#183; connected</span></div><span class="badge ok">In use</span></div><div class="row"><div class="nm"><b>Box hotspot</b><span>when no known network is near</span></div><span class="badge">Ready</span></div><div class="btnrow"><button>Join another network&#8230;</button></div>')
    remote = ('<h3 style="margin:0">Remote access</h3><div class="sw on"><span class="tr"></span>Reach this box from anywhere (Tailscale)</div><dl class="kv"><dt>Address</dt><dd>https://skybox.tail-net.ts.net</dd><dt>Since</dt><dd>20 Dec</dd></dl><div class="btnrow"><button class="ghost">Sign out of Tailscale</button></div>')
    sky = ('<h3 style="margin:0">Sky</h3><div class="field">Slow mode (Safari on plain http)<div class="seg"><button class="on">Automatic</button><button>Always</button><button>Never</button></div></div><div class="field">Star density<div class="seg"><button>Fewer</button><button class="on">Standard</button><button>More</button></div></div><div class="sw on"><span class="tr"></span>Constellation lines</div><div class="btnrow"><button class="link">Data credits</button></div>')
    out = ''
    for sec, b in [('Alerts', al), ('Wi-Fi', wifi), ('Remote access', remote), ('Sky', sky)]:
        d = device('laptop', 'plan', f'<div class="ws one"><div class="col">{map_component("plan", 1208, 604)}</div></div>', plan_toolbar())
        d = d.replace('<div class="app">', '<div class="app" style="position:relative">' + modal(sec, b), 1)
        out += fr(f'Settings &gt; {sec}', d)
    notes = '''<h2>Settings</h2><ul><li>Built correctly as a modal (ADR 0056); the fixes are small: the Box row says the mode the box is in (built: "Solar and planetary" while the box is Deep sky), the deep-sky group drops "Notifications" (Alerts is the one place) and "Scopes" until the fleet exists, "Safety policy" joins Sequencer.</li><li>Every section page uses the same parts as the workspaces: switches, fields, rows with a badge, one primary at most.</li></ul>'''
    write('14-settings.html', page('Settings', 'Settings sections that matter for deep sky', '<p>Alerts, Wi-Fi, Remote access, Sky.</p>', '14-settings.html', '<div class="frames">' + out + '</div>', notes))

# ------------------------------------------------------------------ 15 Phone
def p_phone():
    glance = ('<section class="card"><header><h3>Run</h3><span class="badge run">Running</span></header><div class="bd"><div class="big"><b>M 42</b><span>L 24 of 40 &#183; ends 00:40</span></div>' + night_strip(label=False) +
              '<div class="btnrow fill"><button class="stopm">Stop motion</button><button>Pause</button></div></div></section>' + guide_card().replace('<div class="btnrow"><button>Pause guiding</button><button>Dither now</button></div>', '') +
              '<section class="card"><header><h3>Last frame</h3></header><div class="bd"><div class="pic" style="height:120px;flex:none;border-radius:8px">' + galaxy_pic(360, 120) + '</div></div></section>')
    live = '<div class="pic" style="flex:1;border-radius:10px">' + galaxy_pic(380, 600) + '<div class="ov" style="left:8px;top:8px"><span class="chip acc"><b>M 42</b> 23 &#183; L</span></div><div class="ov" style="right:8px;top:8px"><span class="chip">HFR 2.1</span></div></div>'
    alerts = ''.join(f'<div class="row"><div class="nm"><b>{a}</b><span>{b}</span></div><span class="badge {c}">{d}</span></div>' for a, b, c, d in [('Frame 21 left out', '23:31 &#183; cloud?', 'warn', 'Seen'), ('Guiding lost 2 min', '22:58 &#183; back by itself', 'warn', 'Seen'), ('M 31 done', '22:20 &#183; 72 frames', 'ok', 'Info')])
    more = ''.join(f'<div class="row"><span style="width:22px;color:var(--muted)">{icon(k)}</span><div class="nm"><b>{t}</b><span>{s}</span></div></div>' for k, t, s in [('plan', 'Plan', 'read only'), ('frame', 'Frame', 'read only'), ('sequence', 'Sequence', 'the night, read only'), ('review', 'Review', 'pictures and history'), ('equipment', 'Equipment', 'read only'), ('logs', 'Logs', 'journal')]) + '<div class="row"><span style="width:22px;color:var(--muted)">' + icon('gear') + '</span><div class="nm"><b>Settings</b><span>the gear</span></div></div>'
    body = ('<div class="frames">' + fr('Glance', phone('glance', glance)) + fr('Live', phone('live', live)) + fr('Run: see Sequence', phone('run', night_strip(label=False) + tgt_cards(compact=True, show_add=False))) + fr('Alerts', phone('alerts', alerts)) + fr('More: the workspaces, not a list of panels', phone('more', more)) + '</div>')
    body = re.sub(r'<span class="why">[A-Z][a-z]+ (Galaxy|Nebula)</span>', '', body)
    body = body.replace('class="blk"', 'class="blk" style="grid-template-columns:34px 1fr 62px 50px;padding-left:0;font-size:12px"')
    notes = '<h2>Phone</h2><ul><li>The phone shows status (owner, 2026-12-17). Built: More lists 17 panel titles in groups, with duplicates ("Sky map and framing" twice); here it lists the workspaces, each read only.</li><li>Glance: Stop motion first, Pause second (shell.md). No run bar on Glance (its card has the buttons); the other screens show the compact run bar.</li></ul>'
    write('15-phone.html', page('Phone', 'Phone: status, read only', '<p>390 x 844.</p>', '15-phone.html', body, notes))

# ------------------------------------------------------------------ 00 Language
def p_language():
    sw = lambda n, v: f'<span class="sw8"><i style="background:{v}"></i><code>--{n}</code> {v}</span>'
    toks = ''.join(sw(n, v) for n, v in [('bg', '#0E0C0B'), ('surface', '#181513'), ('raised', '#242020'), ('line', '#473f3b'), ('line-soft', '#2b2624'), ('fg', '#ffffff'), ('muted', '#cdc5c0'), ('faint', '#a39a95'), ('accent', '#F2652A'), ('ok', '#62e38f'), ('warn', '#ffd04d'), ('bad', '#ff7466'), ('info', '#5fd8ee'), ('control-line', '#6b7380')])
    specs = [
        ('Tokens (web/src/styles.css, shell/shell.css)', f'<div style="display:grid;grid-template-columns:1fr 1fr;gap:6px">{toks}</div><p>Density fine: 32 drawn; touch: 36 drawn / 44 hit (ADR 0073 density B). Radius 9 for cards, 8 for controls, 99 for chips and badges. Type: 13 body, 13.5 card title (semibold), 12 secondary, 11 uppercase badges, 24 for the one big number.</p>'),
        ('Target colours', '<div class="btnrow"><span class="num n1">1</span>first<span class="num n2">2</span>second<span class="num n3">3</span>third</div><p>A target always has its number, and its colour in every view: map marker, night strip bar, card, row. Colour is never alone (rule 4 of shell.md): the number carries it in red night.</p>'),
        ('Buttons', '<div class="btnrow"><button class="pri">Start the night</button><button>Pause</button><button class="ghost">Column</button><button class="stopm">Stop motion</button></div><div class="btnrow"><button disabled>Go there now</button><span class="why">Greyed: a frame is exposing (00:36 left).</span></div><p>One primary per region. Greyed = dashed, with the reason under or beside it, once. Nothing "Coming soon" is drawn as a button.</p>'),
        ('Badges (state in a word)', '<div class="btnrow"><span class="badge run">Running</span><span class="badge ok">Done</span><span class="badge ok">Locked</span><span class="badge warn">Needs you</span><span class="badge">Waiting</span><span class="badge bad">Failed</span></div><p>Every card and row that has a state shows it as one badge at the right of its header. Same words everywhere (see the run language below).</p>'),
        ('Chips (over the picture and the map)', '<div class="pic" style="height:90px;flex:none;border-radius:8px"><div class="ov" style="left:8px;top:8px"><span class="chip acc"><b>M 42</b> Orion Nebula</span><span class="chip">HFR 2.1 px</span><span class="chip warn">3 left out</span></div></div><p>What comes and goes is a chip (ADR 0022). Chips never move the controls.</p>'),
        ('Card', card('Guiding', '<div class="big"><b>0.62&Prime;</b><span>RMS</span></div><div class="btnrow"><button>Pause guiding</button></div>', badge=('ok', 'Locked')) + '<p>Header 36 px: title, badge, one menu. No collapse chevron on the default layout; a column holds at most three cards; a card that has nothing to show is not drawn.</p>'),
        ('Row', '<div class="row sel"><span class="num n2">2</span><div class="nm"><b>M 42 Orion Nebula</b><span>not before 22:30 &#183; L 40 min</span></div><span class="badge run">Now</span></div><div class="warnline" style="padding-left:34px">Below 30&deg; from 04:50</div><p>44 px; number or icon, name, ONE line of detail, badge or action, menu. A warning is an amber line under its row.</p>'),
        ('Night strip (one component)', night_strip() + '<p>Dark to dawn, targets as numbered bars, flip mark, now. Plan tab, Sequence, Monitor Run card, phone Glance and Run.</p>'),
        ('Inspector with an Advanced fold', '<details class="adv"><summary>Advanced <span>gain 100 &#183; bin 1 &#183; above 30&deg;</span></summary></details><p>Simple first; the fold&#39;s closed line says what is inside, so nothing is hidden.</p>'),
        ('Run bar', f'<div style="border:1px solid var(--line-soft);border-radius:8px;overflow:hidden">{runbar("running", compact=True)}</div><p>The one place for Start, Pause, Skip, Stop motion. See <a href="11-run.html">Run states</a>.</p>'),
        ('Help', '<div class="btnrow"><span>Aggressiveness</span><span class="info">i</span></div><p>Explanations are behind an (i) pop-over or in the guide, never paragraphs under each control (built Target form: 729 words).</p>'),
        ('Empty, greyed, warning, error', '<div>Nothing running. <button class="ghost">Open Sequence</button></div><div class="warnline">The guide star faded 2 frames ago.</div><p>Empty: one sentence and one action. Greyed: dashed with its reason. Warning: amber line where it applies, and its count in the toolbar. Error of an action: under the control. Background trouble: status-bar message.</p>'),
    ]
    sheet = '<div class="sheetgrid">' + ''.join(f'<div class="spec"><h2>{a}</h2>{b}</div>' for a, b in specs) + '</div>'
    arche = '''<h2>Three page archetypes (every workspace is one of them)</h2><ul>
<li><b>Picture page</b>: Monitor, Review (and EAA, the guest page): the picture in the main area, chips on it, at most three cards on the right.</li>
<li><b>Map page</b>: Plan, Frame: the ONE map component (ADR 0084) fills the main area with its search and its rail (Target, Plan, Frame); the workspace&#39;s own column only where it is about something else (Frame: Last solve, Mount; Plan: behind <i>Column</i>).</li>
<li><b>Document page</b>: Sequence, Equipment, Logs: a list or document in the main area, ONE Inspector on the right.</li>
<li>Plus: the run bar at the foot of all of them; task sheets for multi-step jobs; Settings as the modal.</li></ul>
<h2>Run language (the same words in the run bar, cards, rows, status bar, phone, alerts)</h2><ul><li>States: Ready, Waiting, Running, Paused, Needs you, Ended (and per target: Planned, Now, Done, Skipped, Failed).</li><li>Actions: Start the night, Pause, Resume, Skip target, Park, Abort, End the night now, Stop motion.</li><li>Never: "Ready to record", "Start N frames", "Coming soon" buttons.</li></ul>'''
    write('00-language.html', page('Language', 'One design language for deep sky', '<p>Extracted from the best of what exists (the EAA mockups first, then the 2026-12-19 Monitor C and Sequence A mockups and the map component, layout A), mapped to the app&#39;s real tokens.</p>', '00-language.html', sheet, arche))

# ------------------------------------------------------------------ index
def p_index():
    pm = '''<svg viewBox="0 0 1200 430" style="width:1200px;max-width:100%;background:var(--bg);border:1px solid var(--line-soft);border-radius:12px" font-family="system-ui" font-size="13">
<defs><marker id="ar" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" fill="#a39a95"/></marker></defs>
<g fill="#181513" stroke="#473f3b">
<rect x="20" y="30" width="160" height="70" rx="10"/><rect x="200" y="30" width="160" height="70" rx="10"/><rect x="420" y="30" width="180" height="70" rx="10" stroke="#F2652A"/><rect x="660" y="30" width="160" height="70" rx="10"/><rect x="840" y="30" width="160" height="70" rx="10"/><rect x="1020" y="30" width="160" height="70" rx="10"/>
<rect x="660" y="170" width="160" height="60" rx="10"/><rect x="20" y="170" width="340" height="60" rx="10"/><rect x="420" y="170" width="180" height="60" rx="10"/><rect x="840" y="170" width="340" height="60" rx="10"/>
<rect x="20" y="330" width="1160" height="40" rx="10" stroke="#F2652A"/><rect x="20" y="385" width="1160" height="30" rx="8"/></g>
<g fill="#fff" font-weight="700"><text x="34" y="58">Plan</text><text x="214" y="58">Frame</text><text x="434" y="58">Sequence</text><text x="674" y="58">Monitor</text><text x="854" y="58">Review</text><text x="1034" y="58">Equipment</text>
<text x="674" y="196">Task sheets</text><text x="34" y="196">ONE map component (ADR 0084)</text><text x="434" y="196">Night + Inspector</text><text x="854" y="196">Settings (gear, modal)</text>
<text x="34" y="355">Run bar: Start the night, Pause, Skip, (Park, Abort, End), Stop motion. Every workspace.</text><text x="34" y="405" font-weight="400" fill="#cdc5c0">Status bar: the run sentence, free space, clock, box, version</text></g>
<g fill="#a39a95" font-size="12"><text x="34" y="78">map: Target, Plan, Frame</text><text x="214" y="78">map: Frame tab</text><text x="434" y="78">the night document</text><text x="674" y="78">picture + 3 cards</text><text x="854" y="78">picture + Library</text><text x="1034" y="78">list + Inspector</text>
<text x="34" y="92">map page</text><text x="214" y="92">map page</text><text x="434" y="92">document page</text><text x="674" y="92">picture page</text><text x="854" y="92">picture page</text><text x="1034" y="92">document page</text>
<text x="674" y="216">polar, autofocus, flats</text><text x="34" y="216">search, select, plan, frame; Sequence uses its search</text><text x="434" y="216">+ Add target, presets, warnings</text><text x="854" y="216">Alerts, Wi-Fi, Remote, Sky, Storage</text></g>
<g stroke="#a39a95" fill="none" marker-end="url(#ar)"><path d="M180 50h20"/><path d="M360 50h60"/><path d="M420 80h-60"/><path d="M600 50h60"/><path d="M1100 100v40H740v30"/><path d="M110 100v70"/><path d="M290 100v70"/><path d="M510 100v70"/><path d="M510 170C480 140 260 140 220 170"/></g>
<g fill="#cdc5c0" font-size="11.5"><text x="365" y="44">Exposures in Sequence</text><text x="364" y="96">Show in Plan</text><text x="605" y="44">the run is watched</text><text x="905" y="130">Tasks open beside the live picture</text><text x="300" y="138">+ Add target: the map&#39;s search</text></g>
<text x="20" y="300" fill="#a39a95" font-size="12">Phone (390): Glance, Live, Run (the night, read only), Alerts, Scopes, More (the workspaces, read only). Rail order unchanged: Plan, Frame, Sequence, Monitor, Review, Equipment, Logs.</text>
</svg>'''
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{t}</b><span>{d}</span></a>' for f, t, d in [
        ('00-language.html', 'Design language', 'tokens, components, patterns, the three page archetypes, the run language'),
        ('01-monitor.html', 'Monitor', 'running (laptop), idle with a test exposure (iPad)'),
        ('02-eaa.html', 'EAA', 'live stack in Monitor (Outreach layout), the guest page #show'),
        ('03-plan.html', 'Plan', 'map component: Plan tab, Target tab, Column, night picker, iPad portrait sheet'),
        ('04-frame.html', 'Frame', 'Frame tab, Last solve, Mount'),
        ('05-sequence.html', 'Sequence (recommended A)', 'the night document + Inspector at 1280, 1024, 768 portrait, phone'),
        ('06-sequence-flows.html', 'Sequence flows', '+ Add target, presets, Choose on the map, Advanced, warnings, before the night'),
        ('07-sequence-alternatives.html', 'Sequence: layout A of 2026-12-19, B and C', 'the decided map-main layout redrawn for comparison; target table; timeline first'),
        ('16-sequence-detail.html', 'Sequence detail (the earlier design kept)', 'All night triggers and If it fails, End and unsafe, Every step (the tree), the Start sheet, Check (dry run), run states'),
        ('08-equipment.html', 'Equipment', 'list (optics, devices, tasks) + Inspector; phone'),
        ('09-tasks.html', 'Tasks', 'polar alignment as approved (PA-Start to PA-Phone: bullseye, cross-hair overlay, edge arrow), autofocus'),
        ('10-review.html', 'Review', 'viewer + library; image history'),
        ('11-run.html', 'Run states', 'the run bar in every state; the recovery sheet'),
        ('12-guiding.html', 'Guiding', 'four card states; guide camera settings'),
        ('13-logs.html', 'Logs', 'journal with filters + Inspector'),
        ('14-settings.html', 'Settings', 'Alerts, Wi-Fi, Remote access, Sky'),
        ('15-phone.html', 'Phone', 'Glance, Live, Run, Alerts, More'),
        ('shots/', 'Approved screens (PNG)', 'the key mockups at 1180 x 820; the screenshots of the built app (a411f6cc) are not kept in the repository')])
    body = f'<h2 style="font-size:16px">Page map</h2>{pm}<h2 style="font-size:16px;margin-top:22px">Pages</h2><div class="map-index">{cards}</div>'
    write('index.html', page('Deep sky: cohesive mockups', 'Deep sky: the whole UI in one language', '<p>Review: <code>docs/project/deep-sky-cohesion-review-2026-12-21.md</code>. One sample night (plan <i>Winter three</i>: 1 M 31, 2 M 42, 3 NGC 2244) runs through every page.</p>', 'index.html', body, ''))

for f in [p_index, p_language, p_monitor, p_eaa, p_plan, p_frame, p_sequence, p_sequence_flows, p_sequence_alt, p_sequence_more, p_equipment, p_tasks, p_review, p_run, p_guiding, p_logs, p_settings, p_phone]:
    f()
print('ok')
