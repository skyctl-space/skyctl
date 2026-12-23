# Deep sky planning: Targets, Frame, Night (proposal of 2026-12-23). Static mockups, not product code.
# Reuses the approved language: ../visual/lib.py (CSS, icons, pictures) and the helpers of ../sequencer/gen.py
# (night strip, Inspector, Night document), executed up to its page section. Run: python3 gen.py
import os, sys, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
DS = os.environ.get('SKYCTL_DS') or os.path.join(HERE, '..')
SEQ = os.path.join(DS, 'sequencer', 'gen.py')
src = open(SEQ).read().split('# ================================================================ pages')[0]
S = {'__file__': SEQ, '__name__': 'seqlib'}
os.environ.setdefault('SKYCTL_VISUAL', os.path.join(DS, 'visual'))
exec(compile(src, SEQ, 'exec'), S)
lib = S['lib']
ic, badge, num, fl, picture = lib.ic, lib.badge, lib.num, lib.fl, lib.picture
strip, X, alt_curve, field, inp, sw = S['strip'], S['X'], S['alt_curve'], S['field'], S['inp'], S['sw']
insp_target, insp_card, night_doc, seq_toolbar, skymap, stat, runbar = (S['insp_target'], S['insp_card'], S['night_doc'], S['seq_toolbar'],
                                                                         S['skymap'], S['stat'], S['runbar'])
TOP = S['topbar']()

# the proposal's rail: one job per item (names are question 1 of the README)
lib.RAIL[:] = [('plan', 'Targets'), ('frame', 'Frame'), ('sequence', 'Night'), ('monitor', 'Monitor'), ('review', 'Review'),
               ('equipment', 'Equipment'), ('logs', 'Logs')]

lib.EXT_CSS += r"""
/* ---- 2026-12-23 planning proposal: layouts of existing parts only ---- */
.wsbar{display:flex;align-items:center;gap:8px;padding:6px 8px 0;min-width:0;white-space:nowrap}
.wsbar .quiet{color:var(--faint);font-size:12.5px}
.seg.small button{font-size:12.5px}
.tn{display:flex;flex-direction:column;min-height:0;flex:1}
.tn .axis2{position:relative;height:18px;margin-left:242px;margin-right:94px;font-size:10.5px;color:var(--faint)}
.tn .axis2 span{position:absolute;transform:translateX(-50%)}
.lane2{display:grid;grid-template-columns:222px 1fr 74px;gap:10px;align-items:center;min-height:44px;padding:0 10px;border-bottom:1px solid var(--line-soft);font-size:13px;cursor:pointer}
.lane2.head{min-height:38px;cursor:default}
.lane2.sel{outline:1px solid var(--accent);outline-offset:-1px;border-radius:8px;background:#211814}
body.red .lane2.sel{background:var(--raised)}
.lane2 .nm{min-width:0}.lane2 .nm b{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-size:13.5px}
.lane2 .nm>span{font-size:12px;color:var(--faint);white-space:nowrap}
.lane2 .nm b .num{margin-right:6px;vertical-align:-1px}
.lane2 .tr{position:relative;height:22px;border-radius:4px;background:linear-gradient(90deg,#2b2a3c 0,#0b0b17 7%,#05050c 50%,#0b0b17 93%,#2b2a3c 100%)}
.lane2 .tr i{position:absolute;top:5px;height:12px;border-radius:3px;background:var(--muted);opacity:.85}
.lane2 .tr i.low{opacity:.28}
.lane2 .tr i.moon{background:repeating-linear-gradient(135deg,transparent 0 3px,rgba(255,208,77,.55) 3px 6px);opacity:1}
.lane2 .tr b.t{position:absolute;top:3px;height:16px;border-radius:4px;font-size:11px;font-weight:800;color:#0e0c0b;padding-left:5px;line-height:16px;white-space:nowrap;overflow:hidden}
.lane2 .tr .free{position:absolute;top:3px;height:16px;border:1px dashed var(--muted);border-radius:4px;color:var(--muted);font-size:10.5px;line-height:14px;text-align:center;white-space:nowrap;overflow:hidden}
.lane2 .tr .nowl{position:absolute;top:-3px;bottom:-3px;width:2px;background:#fff}
.lane2 .sc{font-size:12px;color:var(--muted);text-align:right;white-space:nowrap}
.lane2 .sc.ok{color:var(--ok)}.lane2 .sc.warn{color:var(--warn)}
.listsc{overflow:hidden;display:flex;flex-direction:column;min-height:0}
.kv{display:grid;grid-template-columns:70px 1fr;gap:3px 8px;margin:0;font-size:13px}
.kv dt{color:var(--faint);font-size:12px}.kv dd{margin:0}
.thumb{position:relative;height:150px;border-radius:8px;overflow:hidden;border:1px solid var(--line-soft);background:#000;flex:none}
.thumb>svg{position:absolute;inset:0;width:100%;height:100%}
.thumb .fr{position:absolute;border:1.6px solid var(--accent);background:rgba(242,101,42,.06)}
.thumb .cap2{position:absolute;left:6px;bottom:5px;font-size:11px;color:var(--muted);background:var(--map-btn);border-radius:99px;padding:0 7px}
.sens{position:absolute;border:2px solid var(--accent);background:rgba(242,101,42,.05);z-index:3}
.sens .knob{position:absolute;left:50%;top:-34px;width:20px;height:20px;margin-left:-10px;border-radius:50%;background:var(--map-btn);border:2px solid var(--accent)}
.sens .stem{position:absolute;left:50%;top:-16px;height:16px;border-left:2px solid var(--accent)}
.sens .cx{position:absolute;left:50%;top:50%;width:22px;height:22px;margin:-11px 0 0 -11px}
.sens .cx::before,.sens .cx::after{content:"";position:absolute;background:var(--accent)}
.sens .cx::before{left:10px;top:0;width:2px;height:22px}.sens .cx::after{top:10px;left:0;height:2px;width:22px}
.sens.ghost{border:1.5px dashed var(--muted);background:transparent}
.compass{position:absolute;right:14px;bottom:14px;width:64px;height:64px;z-index:3;color:var(--muted);font-size:11px;font-weight:700}
.tchips{display:flex;gap:6px}
.tchip{display:flex;align-items:center;gap:7px;min-height:var(--ctl);padding:0 10px 0 6px;border:1px solid var(--line);border-radius:8px;font-size:13px;white-space:nowrap;background:var(--surface)}
.tchip.on{border-color:var(--accent);background:#211814}
body.red .tchip.on{background:var(--raised);border-width:2px}
.tchip span.lbl{color:var(--faint);font-size:12px}
.flow{display:grid;grid-template-columns:repeat(3,1fr);gap:14px;margin:6px 0}
.flow .st2{border:1px solid var(--line-soft);border-radius:10px;background:var(--surface);padding:12px 14px;display:flex;flex-direction:column;gap:6px;position:relative}
.flow .st2 h2{margin:0;font-size:15px;display:flex;gap:8px;align-items:center}
.flow .st2 .q{color:var(--accent);font-weight:700;font-size:13px}
.flow .st2 ul{margin:0;padding-left:16px;font-size:12.5px;color:var(--muted)}
.flow .st2 li{margin:2px 0}
.flow .st2 .pic3{height:120px;border-radius:7px;overflow:hidden;border:1px solid var(--line-soft);position:relative;background:#05060d}
.flow .st2 .pic3 svg{position:absolute;inset:0;width:100%;height:100%}
.arrow{position:absolute;right:-14px;top:50%;width:14px;text-align:center;color:var(--accent);font-weight:800}
.cmpt{border-collapse:collapse;width:100%;font-size:12.5px}
.cmpt td,.cmpt th{border-bottom:1px solid var(--line-soft);padding:5px 8px;text-align:left;vertical-align:top;color:var(--muted)}
.cmpt th{color:var(--faint);font-size:11.5px;text-transform:uppercase;letter-spacing:.03em}
.cmpt td:first-child{color:var(--fg);width:44%}.cmpt td:nth-child(2){width:34%}
.gone{color:var(--faint);text-decoration:line-through}
.backchip{display:inline-flex;align-items:center;gap:6px;border:1px solid var(--accent);border-radius:99px;padding:0 10px;min-height:30px;font-size:12.5px}
.cardlink{display:flex;flex-direction:column;gap:2px;border:1px solid var(--line-soft);border-radius:9px;padding:10px 12px;background:var(--surface);text-decoration:none;color:var(--fg)}
.cardlink span{color:var(--faint);font-size:12px}
.map-index{display:grid;grid-template-columns:repeat(3,1fr);gap:10px}
"""

NAV = [('index.html', 'Index'), ('01-flow.html', 'The flow and the diagnosis'), ('02-targets-list.html', 'Targets: tonight as a list'),
       ('03-targets-sky.html', 'Targets: the sky'), ('04-targets-added.html', 'Targets: added to the night'),
       ('05-frame.html', 'Frame: one target, its picture'), ('06-night.html', 'Night: the plan as a document'),
       ('07-alt-two-screens.html', 'Alternative: Frame inside Targets')]
shots = []

def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def write(name, title, body, notes, n_dev=1):
    below = f'<section class="below"><h1>{title}</h1>{nav(name)}{notes}</section>'
    html = S['_page'](title, body, below).replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what changes from the build</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, name), 'w').write(html)
    shots.append((name[:-5], n_dev))

def frames(*devs):
    return ''.join(f'<div style="margin:0 0 22px"><p class="cap" style="margin:10px 22px 6px">{c}</p>{d}</div>' for c, d in devs)

def device(railon, toolbar, main, run, st):
    tb = f'<div class="wsbar">{toolbar}</div>' if toolbar else ''
    rows = 'auto 1fr' if toolbar else '1fr'
    return (f'<div class="dev ipadl touch">{TOP}<div class="app">{lib.rail(railon)}<div class="wsp" style="grid-template-rows:{rows};position:relative">{tb}{main}</div></div>{run}{st}</div>')

def card(title, body, b=None, extra='', cls='', scroll=False):
    bb = badge(*b) if b else ''
    return (f'<section class="card {cls}"><header><h3>{title}</h3>{extra}{bb}<span class="menu">&#8943;</span></header>'
            f'<div class="bd{" scroll" if scroll else ""}">{body}</div></section>')

RB2 = runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 04:40', '1 California Nebula, then 2 Rosette Nebula &#183; ends with Park',
             '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')
RB3 = runbar('Ready', 'ok', 'Ready: 3 targets, 18:55 to 05:55', '1 California, 2 Rosette, 3 Flaming Star &#183; ends with Park',
             '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')

def plan_pick(extra=''):
    return f'<span class="inp sel" style="font-weight:700">Plan: California and Rosette</span><span class="inp sel">Tonight, Wed 23 Dec</span>{extra}'

# ---------------------------------------------------------------- Targets: the list of tonight on one time axis
def P(h):  # percent along 18:00..06:30
    return X(h)

CANDS = [  # name, id/kind/size, window above 30 (from,to), moon-near span or None, verdict, cls
    ('Flaming Star Nebula', 'IC 405 &#183; emission &#183; 30&prime;', (18.67, 5.67), None, 'fits 1 h 15', 'ok'),
    ('Jellyfish Nebula', 'IC 443 &#183; supernova remnant &#183; 50&prime;', (20.5, 5.9), None, 'fits 1 h 15', 'ok'),
    ('Heart Nebula', 'IC 1805 &#183; emission &#183; 2&deg;', (18.0, 4.0), None, 'too big', ''),
    ('Horsehead and Flame', 'IC 434 &#183; emission, dark &#183; 1&deg;', (21.2, 4.1), (23.0, 2.2), 'Moon 24&deg;', 'warn'),
    ('Cone Nebula', 'NGC 2264 &#183; emission &#183; 40&prime;', (21.9, 5.2), (22.5, 3.0), 'Moon 28&deg;', 'warn'),
    ('Soul Nebula', 'IC 1848 &#183; emission &#183; 1.5&deg;', (18.0, 4.5), None, 'ends 04:30', ''),
    ('Crab Nebula', 'M 1 &#183; supernova remnant &#183; 7&prime;', (20.3, 5.8), (21.0, 1.5), 'small, Moon', 'warn'),
    ('Pleiades', 'M 45 &#183; reflection &#183; 2&deg;', (18.0, 3.6), (18.0, 3.6), 'Moon 18&deg;', 'warn'),
]

def lane_track(win, moon=None, sel=False):
    a, b = win
    out = f'<i class="low" style="left:0;width:{P(a):.1f}%"></i>' if a > 18.05 or a < 12 else ''
    out += f'<i style="left:{P(a):.1f}%;width:{P(b)-P(a):.1f}%{";background:var(--c3)" if sel else ""}"></i>'
    if moon: out += f'<i class="moon" style="left:{P(moon[0]):.1f}%;width:{P(moon[1])-P(moon[0]):.1f}%"></i>'
    return out

def your_night(third=False):
    t = (f'<b class="t" style="left:{P(18.92):.1f}%;width:{P(23.5)-P(18.92):.1f}%;background:var(--c1)">1 California</b>'
         f'<b class="t" style="left:{P(23.67):.1f}%;width:{P(4.67)-P(23.67):.1f}%;background:var(--c2)">2 Rosette</b>')
    if third:
        t += f'<b class="t" style="left:{P(4.75):.1f}%;width:{P(5.92)-P(4.75):.1f}%;background:var(--c3)">3</b>'
    else:
        t += f'<span class="free new" style="left:{P(4.67):.1f}%;width:{P(5.92)-P(4.67):.1f}%">free</span>'
    return t

def axis():
    labs = [(18, '18:00'), (20, '20:00'), (22, '22:00'), (0, '00:00'), (2, '02:00'), (4, '04:00'), (6, '06:00')]
    return '<div class="axis2">' + ''.join(f'<span style="left:{P(h):.1f}%">{l}</span>' for h, l in labs) + '</div>'

def tonight_list(sel=0, added=False):
    rows = (f'<div class="lane2 head"><div class="nm"><b>Your night</b><span>California and Rosette</span></div>'
            f'<div class="tr">{your_night(added)}</div><div class="sc">{"full" if added else "1 h 15 free"}</div></div>')
    rows += (f'<div class="lane2 head"><div class="nm"><b>Moon</b><span>99 % lit, up 17:40 to 07:50</span></div>'
             f'<div class="tr"><i style="left:0;width:100%;background:#ece6e0;opacity:.35;top:9px;height:4px"></i></div><div class="sc">all night</div></div>')
    for i, (nm, sub, win, moon, v, c) in enumerate(CANDS):
        d = num(3) + ' ' if (added and i == 0) else ''
        rows += (f'<div class="lane2{" sel" if i == sel else ""}"><div class="nm"><b>{d}{nm}</b><span>{sub}</span></div>'
                 f'<div class="tr">{lane_track(win, moon, added and i == 0)}</div><div class="sc {c}">{"in the night" if (added and i == 0) else v}</div></div>')
    return f'<div class="tn">{axis()}<div class="listsc">{rows}</div></div>'

def search_row(view='List'):
    return SEARCH

def seg_ls(view):
    return f'<span class="seg small new"><button class="{"on" if view == "List" else ""}">List</button><button class="{"on" if view == "Sky" else ""}">Sky</button></span>'

SEARCH = (f'<div style="display:flex;gap:8px;align-items:center;padding:0 0 6px"><span class="inp search" style="width:210px;background:var(--bg)">{ic("search","s")}<span style="color:var(--faint)">Search the sky</span></span>'
            '<span class="chip acc">Tonight&#39;s best</span><span class="chip new">Fits the free time</span><span class="chip">Searched before</span><span class="chip">My lists</span>'
            '</div>')

def object_card(added=False):
    t = lib.picture(340, 150, 'california', seed=9, uid='fs', zoom=1.6)
    rot = 'transform:rotate(-14deg)'
    thumb = (f'<div class="thumb new">{t}<div class="fr" style="left:96px;top:34px;width:150px;height:100px;{rot}"></div>'
             '<span class="cap2">your field 1.9&deg; &#215; 1.3&deg; &#183; the nebula fills a third</span></div>')
    head = ('<div class="ihead">' + (num(3) if added else '') + '<b>Flaming Star Nebula</b><span class="why">IC 405 &#183; C 31</span></div>')
    curve = alt_curve('var(--c3)', (0.06, 0.93), h=52, moon=.62)
    if not added:
        kv = ('<dl class="kv"><dt>Tonight</dt><dd>above 30&deg; 18:40 to 05:40</dd><dt>Moon</dt><dd>31&deg; away at 02:00, 99 % lit: Ha is fine</dd>'
              '<dt>Fits</dt><dd>after 2 Rosette: 04:40 to 05:55</dd></dl>')
        btn = '<div class="btnrow"><button>Add to the night</button><button>Frame it</button><span style="flex:1"></span><button class="ghost" style="width:36px;padding:0">&#8943;</button></div>'
        why = '<div class="why">Add to the night puts it last with the preset Ha only (full Moon). Nothing moves. Go there now&#8230; and Add to a list are in &#8943;.</div>'
    else:
        kv = ('<dl class="kv"><dt>In the night</dt><dd>3rd, 04:40 to 05:55</dd><dt>Exposures</dt><dd>Ha 25 &#215; 180 s (preset Ha only)</dd>'
              '<dt>Framing</dt><dd>not framed yet: the camera&#39;s angle</dd></dl>')
        btn = '<div class="btnrow"><button>Frame 3</button><button>Open in Night</button><span style="flex:1"></span><button class="ghost" style="width:36px;padding:0">&#8943;</button></div>'
        why = '<div class="why">Exposures, start time and goal are changed in Night (one editor). Remove from the night is in &#8943;.</div>'
    return card('Object' if not added else 'Target 3', head + thumb + curve + kv + btn + why, b=('In the night', 'ok') if added else None, cls='grow insp')

def targets_ws(view='List', added=False):
    if view == 'List':
        main = card('Tonight &#183; Wed 23 Dec', search_row('List') + tonight_list(0, added), extra='<span class="why">ranked for a 99 % Moon: narrowband first</span>' + seg_ls('List'), cls='grow')
    else:
        m = skymap(720, 620, third=True, sel=0, picked=not added)
        ov = ('<div class="ov" style="left:10px;top:10px;flex-direction:column;align-items:flex-start;gap:6px">'
              f'<span class="inp search" style="width:300px">{ic("search","s")}<span style="color:var(--faint)">Search the sky</span></span>'
              '<div class="btnrow" style="gap:6px"><span class="chip acc">Tonight&#39;s best</span><span class="chip">Fits the free time</span><span class="chip">Searched before</span><span class="chip">My lists</span></div></div>'
              '<div class="ov" style="right:10px;top:10px"><span class="seg small"><button>List</button><button class="on">Sky</button></span></div>'
              '<div class="ov" style="right:10px;bottom:60px;flex-direction:column"><span class="mapbtn">+</span><span class="mapbtn">&minus;</span><span class="mapbtn">&#8982;</span></div>'
              '<div class="ov" style="left:10px;right:10px;bottom:10px"><span class="chip" style="flex:1;justify-content:space-between">Tonight 23:40 <span style="flex:1;height:4px;margin:0 10px;background:var(--track);border-radius:2px;position:relative"><i style="position:absolute;left:42%;top:-6px;width:16px;height:16px;border-radius:50%;background:#fff;border:3px solid var(--accent)"></i></span> Now</span></div>')
        main = f'<section class="card grow" style="overflow:hidden"><div class="map" style="border-radius:9px">{m}{ov}</div></section>'
    return f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{main}</div><div class="col">{object_card(added)}</div></div>'

def p02():
    d = device('plan', plan_pick('<span class="sp" style="flex:1"></span><span class="quiet">2 targets &#183; 1 h 15 free before dawn</span>'), targets_ws('List'), RB2, stat())
    notes = """<h2>The job: what can I shoot tonight?</h2><p>Targets answers one question and only that one. Its main area is <b>tonight on one time axis</b>, like Logs' timeline: the first lane is <b>your night</b> as it stands (1 California, 2 Rosette, and the <b>free time</b> as a dashed gap), then the Moon, then the candidates ranked for tonight, each drawn as the hours it is above your lowest altitude (faint below, hatched where the Moon is close). You see at a glance which one fills the gap. The right column is ONE object card: the object in your field (a picture with your sensor's rectangle), its curve, when it fits, <b>Add to the night</b>, <b>Frame it</b>.</p>
<ul><li><b>No rail tabs, no Column button, no third column.</b> The card is the Inspector of a document page (design/deepsky.md, the third archetype): list on the left, one editor on the right, like Equipment and Logs.</li>
<li>The search and its chips sit at the top of the list; <i>Fits the free time</i> is new (a filter on the same ranking). List / Sky switches the main area between this list and the map (page 03), the way Equipment switches Picture / List.</li>
<li>The plan's targets are NOT edited here: the card of a target in the night says where it is and opens Night. One editor (owner, 2026-12-22).</li></ul>
<p>What changes from the build: the Plan workspace's map panel with its 4-tab rail and the column (Projects and scheduler, Tonight, Saved targets) becomes this page. The ranking exists (<code>/api/sky/tonight</code>, Moon-aware since today's answer); the lanes reuse the night strip and the visibility route. Cost <b>M</b>.</p>"""
    write('02-targets-list.html', 'Targets: tonight as a list on one time axis (recommended default)', frames(
        ('1. Targets, List: the free hour and a quarter at the end of the night, and the candidates that fit it; Flaming Star Nebula selected.', d)), notes)

def p03():
    d = device('plan', plan_pick('<span class="sp" style="flex:1"></span><span class="quiet">2 targets &#183; 1 h 15 free before dawn</span>'), targets_ws('Sky'), RB2, stat())
    notes = """<h2>The same page, the sky as the picture</h2><p>Sky shows the same choice on the map: search on the map (<kbd>/</kbd>), the plan's targets as numbered markers in their colours, the selected object with your field, the time slider. The right column is the <b>same object card</b> as the list, not a rail with tabs. This is the <b>only</b> whole-sky map of the planning screens: Frame shows the sky around ONE target (page 05) and Night shows the night strip, not a map (decided 2026-12-21).</p>
<ul><li>The map component keeps everything it has (search, chips, layers, markers, Go there now asks, the server decides, ADR 0070). It loses its rail: the Target tab becomes the right column's card, the Plan tab becomes Night, the Inspector tab goes (Night has it), the Frame tab becomes the Frame page.</li>
<li>A person who likes maps keeps Sky on (kept per device, like Equipment's Picture / List).</li></ul>"""
    write('03-targets-sky.html', 'Targets: the same choice on the sky map', frames(
        ('1. Targets, Sky: the map fills the main area; the object card is the same as in List.', d)), notes)

def p04():
    st = stat('Added Flaming Star Nebula to the night as 3. <button class="link">Undo</button>', '')
    d = device('plan', plan_pick('<span class="sp" style="flex:1"></span><span class="quiet">3 targets &#183; the night is full</span>'), targets_ws('List', added=True), RB3, st)
    notes = """<h2>After Add to the night</h2><p>The candidate becomes <b>3</b> in its colour, its bar moves into <i>Your night</i> where the gap was, the run bar says 3 targets, and the status bar offers Undo (as built). The card now says what the night will do with it and offers the two next steps: <b>Frame 3</b> (page 05) and <b>Open in Night</b> (page 06, the target selected in the Inspector).</p>
<p>From "what can I shoot tonight" to a filled night: search or pick in the list, Add, next one. The map was not needed, and was never shown twice.</p>"""
    write('04-targets-added.html', 'Targets: the night filled', frames(('1. Flaming Star Nebula added as 3: the gap is filled.', d)), notes)

# ---------------------------------------------------------------- Frame: one target, a picture of its sky, the sensor on it
def frame_pic(w=706, h=560, ghost=False):
    pic = lib.picture(w, h, 'california', seed=9, uid='fr', zoom=2.4)
    sens = ('<div class="sens new" style="left:{l}px;top:{t}px;width:330px;height:220px;transform:rotate(-14deg)"><span class="stem"></span><span class="knob"></span><span class="cx"></span></div>'
            .format(l=w / 2 - 165 + 18, t=h / 2 - 110 - 6))
    g = (f'<div class="sens ghost" style="left:{w/2-165}px;top:{h/2-110}px;width:330px;height:220px"></div>' if ghost else '')
    comp = ('<div class="compass"><svg viewBox="0 0 64 64" style="width:64px;height:64px"><circle cx="32" cy="32" r="22" fill="none" stroke="currentColor" stroke-width="1"/>'
            '<path d="M32 10v12M32 42v12" stroke="currentColor"/><text x="32" y="8" text-anchor="middle" fill="currentColor" font-size="10">N</text>'
            '<text x="4" y="36" fill="currentColor" font-size="10">E</text></svg></div>')
    ov = ('<div class="ov" style="left:10px;top:10px"><span class="chip">3 Flaming Star Nebula &#183; the sky around it, 5&deg; wide</span></div>'
          '<div class="ov" style="left:10px;bottom:10px"><span class="chip">Drag the frame to move it &#183; turn the knob to rotate</span></div>'
          '<div class="ov" style="right:10px;top:10px;flex-direction:column"><span class="mapbtn">+</span><span class="mapbtn">&minus;</span></div>')
    return f'<div class="pic" style="border-radius:0 0 9px 9px">{pic}{g}{sens}{comp}{ov}</div>'

def frame_ws():
    pic = f'<section class="card grow" style="overflow:hidden"><header><h3>Framing 3 &#183; Flaming Star Nebula</h3><span class="why">Askar V80 + 0.8x &#183; ASI2600MM &#183; 1.9&deg; &#215; 1.3&deg; &#183; 2.02&Prime;/px</span><span class="menu">&#8943;</span></header>{frame_pic()}</section>'
    fr = ('<div class="r2" style="align-items:end"><div class="field">Sky angle<div class="btnrow" style="flex-wrap:nowrap"><button style="width:36px;padding:0">&minus;</button>'
          + inp('76&deg;', w='76px') + '<button style="width:36px;padding:0">+</button></div></div><button class="ghost">Along the object</button></div>'
          + '<div class="r2" style="align-items:end">' + field('Centre moved by', '6&prime; N, 3&prime; E', new=True) + '<button class="ghost">Back to the object</button></div>'
          + '<div class="why">Draft: the plan keeps the camera&#39;s angle until you press Use. The frame on the picture and these fields are the same thing.</div>'
          + '<div class="btnrow"><button>Use this framing for 3</button><button class="ghost">Go there now&#8230;</button></div>')
    framing = card('Framing', fr, b=('Draft', 'wait'))
    solve = card('Last solve', '<dl class="kv"><dt>Solved</dt><dd>18:22, 4 s</dd><dt>Off</dt><dd>0.4&prime; from target 1&#39;s centre</dd><dt>Angle</dt><dd>90.2&deg;</dd></dl>'
                 '<div class="btnrow"><button>Solve now</button><button>Sync the mount</button></div>', b=('Centred', 'ok'))
    rot = card('Rotator', '<div class="why" style="font-size:13px;color:var(--muted)">CAA at 159.1&deg;. Turns to 76&deg; at the start of 3; never during a frame.</div>')
    return f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{pic}</div><div class="col">{framing}{solve}{rot}</div></div>'

def frame_toolbar():
    t = ''.join(f'<span class="tchip{" on" if n == 3 else ""}">{num(n)}{nm}<span class="lbl">{s}</span></span>' for n, nm, s in
                [(1, 'California', '90&deg;'), (2, 'Rosette', 'camera'), (3, 'Flaming Star', 'draft')])
    return f'<span class="inp sel" style="font-weight:700">Plan: California and Rosette</span><span class="tchips new">{t}</span><span style="flex:1"></span><span class="quiet">2 of 3 framed</span>'

def p05():
    d = device('frame', frame_toolbar(), frame_ws(), RB3, stat())
    notes = """<h2>The job: put my camera on this target the way I want it</h2><p>Frame is <b>one target at a time</b>, drawn as what the camera will see: the sky picture around the target (the colour sky package, a few degrees wide, not the whole-sky map) with <b>your sensor's rectangle on it</b>. You move the rectangle with a finger and turn it by its knob (direct manipulation); the fields on the right are its twins. The targets of the night are chips in the toolbar (number, colour, how each is framed), so framing the whole night is: tap 1, frame, Use; tap 2, ... This is NINA's framing assistant and Telescopius' simulator, in our language.</p>
<ul><li><b>No search, no layers, no rail tabs.</b> A new object is chosen in Targets; Frame frames what is in the night (and an object passed by <i>Frame it</i> from Targets, as a draft target).</li>
<li>The right column is about the mount and the camera on this target, and nothing else: <b>Framing</b> (draft until <i>Use this framing for 3</i>, plain button; one primary per state stays the run bar's), <b>Last solve</b> (the only Solve and Sync, as decided), <b>Rotator</b> (absent without one).</li>
<li>During a run, the running target's chip carries the run's dot and the last solved frame is drawn over the picture (the real sky against the plan).</li>
<li><b>Needs a plan field:</b> the drag moves the centre, and the plan keeps only <code>angle_deg</code> today (S5 left the drag out for that). A <code>centre_offset</code> in the plan's framing (server, S) unblocks it. Mosaic stays later.</li></ul>
<p>Cost <b>M</b>: the picture exists (sky-colour package, skyview), the angle draft and Use are built (S5); new are the page layout, the drag and knob, the toolbar chips and the centre offset field.</p>"""
    write('05-frame.html', 'Frame: one target, the picture of its sky, your sensor on it', frames(('1. Frame, target 3 selected in the toolbar; a draft at 76 degrees, moved a little north.', d)), notes)

# ---------------------------------------------------------------- Night: the approved sequencer page, now the only editor
def p06():
    nd = night_doc('ros', selblk='S').replace('+ Add to the night', '+ Add to the night (opens Targets)')
    ins = insp_card(insp_target('ros', 'S', curve_h=56, warn='The Moon is closer than 40&deg; until 00:20: the target waits 40 min.'))
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{nd}</div><div class="col">{ins}</div></div>'
    d = device('sequence', seq_toolbar(), ws, RB2, stat())
    notes = """<h2>The job: what will the box do tonight, in what order, and with what settings?</h2><p>Night is the approved sequencer page (<code>deep-sky/sequencer/04-sequence-night</code>, approved today) under the rail name <b>Night</b>. It is now the <b>only</b> place a target's exposures, goal, start time, end and Advanced are edited, and the only place the order is changed (drag in the document). Start (Begin: when dark or at a time), End and All night are its step lines, as approved; waits between targets are gaps on its strip with their reason.</p>
<ul><li><b>+ Add to the night</b> opens Targets with a chip <i>Adding to Night &#183; Back</i> instead of the <code>pick</code> map over the Night (K6), so the map is not a second time on a second screen. <i>Choose on the map&#8230;</i> (replace a target's object) does the same.</li>
<li>The Plan rail's <b>Inspector</b> tab (<code>sequencer/02-plan-inspector</code>) and <b>Plan</b> tab (<code>03-plan-order</code>) are not built: their content is this page. Every setting of the settings map keeps exactly one place; only the words "Plan &gt; Plan tab" and "the rail's Inspector tab" in that map change to "Night".</li></ul>"""
    write('06-night.html', 'Night: the plan as one document, the only editor', frames(('1. Night before dark: 2 Rosette Nebula selected, SII chosen (the approved sequencer page).', d)), notes)

# ---------------------------------------------------------------- alternative: Frame folded into Targets
def p07():
    pic = f'<section class="card grow" style="overflow:hidden"><div class="pic" style="border-radius:9px">{lib.picture(706, 600, "california", seed=9, uid="fa", zoom=2.4)}' \
          '<div class="sens" style="left:205px;top:180px;width:330px;height:220px;transform:rotate(-14deg)"><span class="stem"></span><span class="knob"></span><span class="cx"></span></div>' \
          '<div class="ov" style="left:10px;top:10px"><span class="backchip">&#8592; Back to the sky</span><span class="chip">3 Flaming Star Nebula &#183; 5&deg; wide</span></div>' \
          '<div class="ov" style="right:10px;top:10px"><span class="seg small"><button>List</button><button class="on">Sky</button></span></div></div></section>'
    fr = ('<div class="ihead">' + num(3) + '<b>Flaming Star Nebula</b><span class="why">framing</span></div>'
          + '<div class="field">Sky angle<div class="btnrow" style="flex-wrap:nowrap"><button style="width:36px;padding:0">&minus;</button>' + inp('76&deg;', w='76px') + '<button style="width:36px;padding:0">+</button><button class="ghost">Along the object</button></div></div>'
          + field('Centre moved by', '6&prime; N, 3&prime; E') + '<div class="btnrow"><button>Use this framing for 3</button><button class="ghost">Go there now&#8230;</button></div>'
          + '<div class="why">Last solve, Solve now and Sync move to Monitor (the run&#39;s place) in this alternative.</div>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{pic}</div><div class="col">{card("Framing", fr, b=("Draft", "wait"), cls="grow")}</div></div>'
    lib.RAIL[:] = [('plan', 'Targets'), ('sequence', 'Night'), ('monitor', 'Monitor'), ('review', 'Review'), ('equipment', 'Equipment'), ('logs', 'Logs')]
    d = device('plan', plan_pick(), ws, RB3, stat())
    lib.RAIL[:] = [('plan', 'Targets'), ('frame', 'Frame'), ('sequence', 'Night'), ('monitor', 'Monitor'), ('review', 'Review'), ('equipment', 'Equipment'), ('logs', 'Logs')]
    notes = """<h2>Alternative B: two planning screens, Frame is a close-up inside Targets</h2><p><i>Frame it</i> zooms Targets' Sky view onto the object, the object card turns into the Framing card, and <i>Back to the sky</i> returns. The rail loses Frame (six items).</p>
<ul><li>For: one fewer screen; Stellarium and Telescopius work this way; nothing to choose between.</li>
<li>Against: framing the whole night (1, 2, 3 in turn) has no home; Last solve, Solve and Sync need a new place (Monitor); during a run there is no "sky against the plan" page; Targets gets two modes, which is the kind of hidden state that confused the owner today.</li>
<li>Cost <b>M</b>, about the same as A.</li></ul><p><b>Recommendation: A</b> (three screens, one job each). B is the fallback if three rail items for planning feel like too many after a night of use.</p>"""
    write('07-alt-two-screens.html', 'Alternative B: framing as a close-up inside Targets', frames(('1. Targets, Sky, after Frame it: the close-up and the Framing card. No Frame item in the rail.', d)), notes)

# ---------------------------------------------------------------- 01 the flow and the diagnosis (board)
def p01():
    def mini(kind):
        if kind == 'list':
            rows = ''.join(f'<rect x="10" y="{14+i*15}" width="60" height="7" rx="2" fill="#3a3331"/><rect x="{80+i*7}" y="{14+i*15}" width="{150-i*12}" height="7" rx="2" fill="#a39a95" opacity=".7"/>' for i in range(6))
            return f'<svg viewBox="0 0 300 120"><rect x="80" y="2" width="120" height="7" rx="2" fill="#e8894f"/><rect x="202" y="2" width="70" height="7" rx="2" fill="#5fd8ee"/><rect x="274" y="2" width="22" height="7" rx="2" fill="none" stroke="#cdc5c0" stroke-dasharray="2 2"/>{rows}</svg>'
        if kind == 'frame':
            return lib.picture(300, 120, 'california', seed=9, uid='m2', zoom=2) + '<div style="position:absolute;left:105px;top:30px;width:90px;height:60px;border:2px solid #F2652A;transform:rotate(-14deg)"></div>'
        return ('<svg viewBox="0 0 300 120"><rect x="8" y="6" width="284" height="18" rx="4" fill="#0b0b17"/><rect x="20" y="10" width="110" height="10" rx="2" fill="#e8894f"/><rect x="134" y="10" width="110" height="10" rx="2" fill="#5fd8ee"/><rect x="248" y="10" width="30" height="10" rx="2" fill="#b48cff"/>'
                + ''.join(f'<rect x="8" y="{30+i*18}" width="284" height="14" rx="4" fill="none" stroke="{c}"/>' for i, c in enumerate(['#473f3b', '#e8894f', '#5fd8ee', '#473f3b', '#473f3b'])) + '</svg>')
    steps = [('plan', 'Targets', 'What can I shoot tonight?', 'list', ['Tonight on one time axis: your night, its free time, the Moon, the candidates', 'or the same choice on the sky map (List / Sky)', 'one object card: your field on it, curve, Add to the night, Frame it']),
             ('frame', 'Frame', 'How does my camera sit on it?', 'frame', ['one target at a time, the targets as chips', 'the sky picture around it with your sensor on it: drag, turn', 'Framing, Last solve, Rotator: nothing else']),
             ('sequence', 'Night', 'What will the box do, in what order?', 'night', ['the approved night document: Start, targets, End, All night', 'the ONLY editor of exposures, goals, start times and waits', 'Start the night in the run bar'])]
    flow = '<div class="flow">' + ''.join(
        f'<div class="st2"><h2>{ic(k)} {n}</h2><span class="q">{q}</span><div class="pic3">{mini(kind)}</div><ul>{"".join(f"<li>{x}</li>" for x in li)}</ul>{"<span class=arrow>&#8594;</span>" if i < 2 else ""}</div>'
        for i, (k, n, q, kind, li) in enumerate(steps)) + '</div>'
    diag = """<table class="cmpt"><tr><th>Today (built and designed)</th><th>Why it confuses</th><th>Proposal</th></tr>
<tr><td>Plan and Frame are the same map component, same search, same Target/Plan/Frame tabs; Frame only opens on another tab</td><td>Two rail items, one screen. Both add to the plan, both show the big map. The owner's exact complaint. <b>A design fault</b> (ADR 0084, cohesion 03/04 drew it so), not a build fault.</td><td>Targets chooses, Frame frames one target, each with its own picture</td></tr>
<tr><td>A 344 px rail with 4 boxed tabs (Target, Plan, Inspector, Frame) inside a card titled "Sky map and framing", plus a Column of more cards</td><td>A window inside a window: tabs hide each other, the plan and the editor are never seen together, at 1440 a third column. The "old Windows app" feel.</td><td>No in-panel rail; one card on the right, as Equipment and Logs</td></tr>
<tr><td>A target is edited in Plan (rail Inspector tab) and in Sequence (Inspector); the order in Plan's tab and in Sequence's Night</td><td>Two editors for one thing, against "the Inspector is the only editor" (2026-12-22)</td><td>Night only</td></tr>
<tr><td>Sequence's Add target opens the map again as a picker (K6)</td><td>The map a third time</td><td>Opens Targets, with Back</td></tr>
<tr><td>Frame has no picture of what the camera will see at the target unless the optics are set, and no drag (no plan field)</td><td>The job of the page cannot be done by hand</td><td>Close-up picture, drag and knob; a centre offset field</td></tr></table>"""
    body = (f'<div class="boardw"><h1 style="font-size:20px;margin:0">From "what can I shoot tonight" to a filled night: three screens, one job each</h1>'
            '<p style="color:var(--muted);margin:0">Proposal of 2026-12-23 after the owner found Plan and Frame confusing. The whole-sky map appears in ONE place (Targets, Sky view). Same language, run bar, density and devices as the approved mockups; the phone keeps status only.</p>'
            f'{flow}<h2 style="font-size:15px;margin:6px 0 0">The diagnosis</h2>{diag}</div>')
    notes = '<p>The board is the summary; README.md has the principles, the changes, the costs and the questions.</p>'
    html = S['_page']('The planning flow', body, f'<section class="below"><h1>The flow and the diagnosis</h1>{nav("01-flow.html")}{notes}</section>')
    open(os.path.join(HERE, '01-flow.html'), 'w').write(html)
    shots.append(('01-flow', 0))

def p_index():
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in NAV[1:])
    body = ('<div class="boardw"><h1 style="font-size:20px;margin:0">Deep sky planning: Targets, Frame, Night (proposal, 2026-12-23)</h1>'
            '<p style="color:var(--muted);margin:0">iPad landscape 1180 x 820, the approved 2026-12-22 language and the 2026-12-23 sequencer pages. Tonight&#39;s rig and the California and Rosette night of the sequencer mockups; times are fictitious. Dashed ember outlines (button at the foot) mark what changes from the build. Built screens for comparison: <code>shots/built-*.png</code>.</p>'
            f'<div class="map-index">{cards}</div></div>')
    html = S['_page']('Deep sky planning proposal', body, '')
    open(os.path.join(HERE, 'index.html'), 'w').write(html)

for fn in (p01, p02, p03, p04, p05, p06, p07, p_index):
    fn()
print('written', len(shots) + 1, 'pages')
open(os.path.join(HERE, 'shots.txt'), 'w').write('\n'.join(f'{n} {k}' for n, k in shots))
