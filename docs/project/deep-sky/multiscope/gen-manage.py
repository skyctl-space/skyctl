# Several telescopes, part 2 (2026-12-23): one model for "manage two scopes from one page" (use case 1) and "N heads on one mount"
# (use case 2). Static mockups, not product code. Pages 10 to 16 of this folder; the design is one-ui-and-heads-design.md.
# Reuses, without changing them: this folder's gen.py (fleet cards, rig parts, joined pieces), and on main docs/project/deep-sky/
# visual/lib.py, sequencer/gen.py and planning/gen.py (Targets, Night). Run: python3 gen-manage.py  (SKYCTL_DS=<path to deep-sky/> if
# this folder is not beside it).
import os, re, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__))
DS = os.environ.get('SKYCTL_DS') or os.path.join(HERE, '..', 'deep-sky')
if not os.path.exists(os.path.join(DS, 'planning', 'gen.py')):
    sys.exit('Set SKYCTL_DS to a checkout of docs/project/deep-sky (main): planning/, sequencer/ and visual/ are needed.')
os.environ['SKYCTL_VISUAL'] = os.path.join(DS, 'visual')

def load(path, stop=None, fake_dir=None):
    src = open(path).read()
    if stop: src = src.split(stop)[0]
    g = {'__file__': os.path.join(fake_dir, 'gen.py') if fake_dir else path, '__name__': 'm'}
    exec(compile(src, path, 'exec'), g)
    return g

# part 1 (this folder) writes its pages into a throw-away folder: here only its helpers are used
M = load(os.path.join(HERE, 'gen.py'), fake_dir=tempfile.mkdtemp())
P = load(os.path.join(DS, 'planning', 'gen.py'), stop='for fn in (')
lib = M['lib']
ic, badge, num, fl, picture, walk, series = lib.ic, lib.badge, lib.num, lib.fl, lib.picture, lib.walk, lib.series
bx, card, thumb, strip_m, NOW, CLOCK = M['bx'], M['card'], M['thumb'], M['strip'], M['NOW'], M['CLOCK']
X = P['X']

lib.EXT_CSS += r"""
/* ---- 2026-12-23 one page, N heads: layouts of existing parts only ---- */
.lane2 .sc{background:none;border:0;padding:0;display:block;overflow:visible;border-radius:0;gap:0;min-height:0}
.rail a.dis{opacity:.5;outline:1px dashed var(--line);outline-offset:-4px;border-radius:8px}
.scopechip{display:inline-flex;align-items:center;gap:6px;border:1px solid var(--accent);border-radius:99px;padding:0 10px;min-height:28px;font-size:12.5px;white-space:nowrap}
body.red .scopechip{border-color:var(--fg)}
.pane{display:flex;flex-direction:column;min-height:0;min-width:0}
.pane.focus>.card{border-color:var(--accent)}
body.red .pane.focus>.card{border-color:var(--fg);border-width:2px}
.runline{display:flex;align-items:center;gap:6px;padding:6px 8px;border-top:1px solid var(--line-soft);font-size:12.5px;white-space:nowrap;min-width:0}
.runline .what{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis}
.runline button{min-height:34px;padding:0 10px;font-size:12.5px}
.opt{border:1px solid var(--line-soft);border-radius:10px;background:var(--surface);padding:10px 12px;display:flex;flex-direction:column;gap:6px}
.opt.rec{border-color:var(--accent)}
body.red .opt.rec{border-color:var(--fg);border-width:2px}
.opt h2{margin:0;font-size:14.5px;display:flex;gap:8px;align-items:center}
.opt ul{margin:0;padding-left:16px;font-size:12.5px;color:var(--muted)}
.opt li{margin:2px 0}
.dg{display:block;width:100%;height:132px}
.dg rect{fill:var(--bg);stroke:var(--line)}.dg rect.pg{stroke:var(--info)}.dg rect.k{stroke:var(--accent)}
.dg text{fill:var(--fg);font-size:11.5px;font-family:system-ui}.dg text.f{fill:var(--faint);font-size:10.5px}
.dg line,.dg path{stroke:var(--muted);stroke-width:1.6;fill:none}.dg .ctl{stroke:var(--accent)}.dg .rd{stroke:var(--info);stroke-dasharray:4 3}
body.red .dg rect.pg,body.red .dg rect.k,body.red .dg .ctl,body.red .dg .rd{stroke:var(--fg)}
.radio{display:grid;grid-template-columns:22px 1fr;gap:2px 8px;align-items:start;border:1px solid var(--line-soft);border-radius:8px;padding:8px 10px;background:var(--bg)}
.radio.on{border-color:var(--accent)}
body.red .radio.on{border-color:var(--fg);border-width:2px}
.radio i{width:16px;height:16px;border-radius:50%;border:2px solid var(--control-line);margin-top:1px}
.radio.on i{border:5px solid var(--accent)}
body.red .radio.on i{border-color:var(--fg)}
.radio b{font-size:13.5px}.radio span{grid-column:2;font-size:12px;color:var(--faint)}
.sw2{display:flex;flex-direction:column;gap:2px}
.scoperow{display:grid;grid-template-columns:10px 1fr 92px;gap:10px;align-items:center;min-height:50px;padding:0 10px;border-bottom:1px solid var(--line-soft)}
.scoperow .nm b{display:block;font-size:13.5px}.scoperow .nm span{font-size:12px;color:var(--faint);display:flex;gap:4px;align-items:center;flex-wrap:wrap}
.scoperow.sel{outline:1px solid var(--accent);outline-offset:-1px;border-radius:8px}
.scoperow .dot{width:9px;height:9px;border-radius:50%}
.model{display:grid;grid-template-columns:repeat(3,1fr);gap:14px}
.scopebox{border:2px solid var(--accent);border-radius:12px;padding:8px 10px 10px;display:flex;flex-direction:column;gap:8px;background:var(--surface)}
body.red .scopebox{border-color:var(--fg)}
.scopebox>h3{margin:0;font-size:14px;display:flex;gap:8px;align-items:center}
.scopebox>h3 small{color:var(--faint);font-weight:400;font-size:11.5px}
.boxr{border:1px solid var(--line);border-radius:9px;padding:6px 8px;background:var(--bg);display:flex;flex-direction:column;gap:5px}
.boxr .bh{display:flex;gap:6px;align-items:center;font-size:12.5px}.boxr .bh b{font-size:12.5px}.boxr .bh span{color:var(--faint);font-size:11.5px}
.headr{display:flex;gap:6px;align-items:center;font-size:12px;border:1px dashed var(--line);border-radius:7px;padding:3px 7px;color:var(--muted)}
.headr.mnt{border-style:solid;border-color:var(--accent);color:var(--fg)}
body.red .headr.mnt{border-color:var(--fg)}
.keys{font-size:11.5px;color:var(--faint)}
.grid3{display:grid;grid-template-columns:1fr 1fr 1fr;gap:var(--gap);min-height:0}
.lanes .lt i.af{background:repeating-linear-gradient(135deg,var(--surface) 0 5px,rgba(95,216,238,.35) 5px 8px);border:1px dashed var(--info);color:var(--fg);font-weight:600}
body.red .lanes .lt i.af{background:repeating-linear-gradient(135deg,transparent 0 5px,rgba(255,0,0,.35) 5px 8px);border-color:var(--fg)}
"""

NAV = [('index.html', 'Index'), ('10-manage-options.html', 'Managing another box: four ways'), ('11-manage-pairing.html', 'Manage: pairing and the selector'),
       ('12-one-targets.html', 'One page: Targets for two scopes'), ('13-one-night.html', 'One page: Night'), ('14-one-monitor.html', 'One page: Monitor side by side'),
       ('15-model.html', 'The model: scope, box, head, night'), ('16-three-heads.html', 'Three heads on one mount')]

def nav(cur):
    return '<div class="nav">' + ' '.join(f'<b>{n}</b>' if f == cur else f'<a href="{f}">{n}</a>' for f, n in NAV) + '</div>'

def write(name, title, body, notes):
    below = f'<section class="below"><h1>{title}</h1>{nav(name)}<p class="why">Design: <a href="one-ui-and-heads-design.md">one-ui-and-heads-design.md</a>. Proposed, not approved. All names, rigs and times are invented.</p>{notes}</section>'
    html = lib.page(title, body, below).replace('<body>', '<body class="shownew">', 1)
    html = html.replace('<button class="toggle-red"', '<button class="toggle-new" onclick="document.body.classList.toggle(\'shownew\')">Mark what is new</button><button class="toggle-red"', 1)
    open(os.path.join(HERE, name), 'w').write(html)

def frames(*devs):
    return ''.join(f'<div style="margin:0 0 22px"><p class="cap" style="margin:10px 22px 6px">{c}</p>{d}</div>' for c, d in devs)

def rail2(on, dis=()):
    out = ''
    for k, w in lib.RAIL:
        cls = ('on' if k == on else '') + (' dis' if k in dis else '')
        why = '<small style="font-size:9.5px;color:var(--faint);line-height:1.1">on dome-nuc</small>' if k in dis else ''
        out += f'<a class="{cls}">{ic(k)}<span>{w}</span>{why}</a>'
    return '<nav class="rail">' + out + '</nav>'

def stat(msg='Nothing needs you.', cls='ok', right='this page is served by garden-pi'):
    return f'<div class="stat"><span class="{cls}">{msg}</span><span style="flex:1"></span><span>{right}</span><span>v0.34.0</span></div>'

def dev(top, railhtml, main, run, st, kind='ipadl', toolbar=None):
    tb = f'<div class="wsbar">{toolbar}</div>' if toolbar else ''
    rows = 'auto 1fr' if toolbar else '1fr'
    return f'<div class="dev {kind} touch">{top}<div class="app">{railhtml}<div class="wsp" style="grid-template-rows:{rows};position:relative">{tb}{main}</div></div>{run}{st}</div>'

ON_C11 = f'<span class="scopechip new">{ic("link","s")}on dome-nuc &#183; Manage</span>'
def top_c11(now='17:40', now_h=17.67, extra=''):
    return lib.topbar(now, now_h, rig='C11', sub='ASI2600MC &#183; CEM70 &#183; dome-nuc', rig_multi=True, clock_note='Dark 18:52 &#8211; 06:31 &#183; Moon 31 %', right_extra=ON_C11 + extra)
def top_askar(now='17:40', now_h=17.67, extra=''):
    return lib.topbar(now, now_h, rig='Askar V80', sub='ASI2600MM &#183; AM5 &#183; garden-pi', rig_multi=True, clock_note='Dark 18:52 &#8211; 06:31 &#183; Moon 31 %', right_extra=extra)

OPEN_NOTE = ('<div class="why new" style="padding:4px 10px">Equipment and Logs of C11 are on dome-nuc&#39;s own page. '
             '<button class="link">Open on dome-nuc</button></div>')

# ================================================================ 10: four ways, honestly compared (board)
def dg(kind):
    pg = '<rect class="pg" x="6" y="8" width="118" height="44" rx="7"/><text x="65" y="27" text-anchor="middle">page from garden-pi</text><text class="f" x="65" y="42" text-anchor="middle">on the iPad</text>'
    A = '<rect x="6" y="86" width="118" height="38" rx="7"/><text x="65" y="103" text-anchor="middle">A &#183; garden-pi</text><text class="f" x="65" y="117" text-anchor="middle">Askar V80</text>'
    B = '<rect x="186" y="86" width="118" height="38" rx="7"/><text x="245" y="103" text-anchor="middle">B &#183; dome-nuc</text><text class="f" x="245" y="117" text-anchor="middle">C11</text>'
    if kind == 'm1':
        s = (pg + A + B + '<line class="ctl" x1="65" y1="52" x2="65" y2="86"/><text class="f" x="70" y="72">signed in</text>'
             '<path class="ctl" d="M124 40 L245 86"/><text class="f" x="196" y="52">key: manage</text><text class="f" x="196" y="64">nights only</text>')
    elif kind == 'm2':
        s = ('<rect class="pg" x="6" y="8" width="298" height="54" rx="7"/><text x="16" y="24">page from garden-pi</text>'
             '<rect class="k" x="160" y="16" width="136" height="38" rx="5"/><text x="228" y="33" text-anchor="middle">dome-nuc&#39;s own page</text><text class="f" x="228" y="47" text-anchor="middle">in a frame</text>'
             + A + B + '<line class="ctl" x1="65" y1="62" x2="65" y2="86"/><line class="ctl" x1="245" y1="54" x2="245" y2="86"/><text class="f" x="250" y="74">its own sign-in</text>')
    elif kind == 'm3':
        s = (pg + A + B + '<line class="ctl" x1="65" y1="52" x2="65" y2="86"/><path class="rd" d="M124 30 L186 30"/>'
             '<rect class="pg" x="186" y="8" width="118" height="44" rx="7"/><text x="245" y="27" text-anchor="middle">dome-nuc&#39;s page</text><text class="f" x="245" y="42" text-anchor="middle">after Open</text>'
             '<line class="ctl" x1="245" y1="52" x2="245" y2="86"/>')
    else:
        s = (pg + A + B + '<line class="ctl" x1="65" y1="52" x2="65" y2="86"/><line class="ctl" x1="124" y1="105" x2="186" y2="105"/><text class="f" x="155" y="76" text-anchor="middle">A keeps B&#39;s key</text>')
    return f'<svg class="dg" viewBox="0 0 310 132">{s}</svg>'

def p10():
    opts = [
        ('m1', 'M1. A Manage right on the key', True, ['B&#39;s admin ticks <b>Watch and run its nights</b> when making the code.', 'The one page&#39;s Targets, Frame, Night, Monitor, Review talk to B with that key.',
         'Never by hand: moves, settings, security, files stay on B&#39;s own page (<i>Open on dome-nuc</i>).']),
        ('m2', 'M2. Embed the other box&#39;s page', False, ['B&#39;s whole page in a frame, beside or instead of A&#39;s.', 'B&#39;s sign-in inside a frame needs a key in Safari&#39;s partitioned storage (cookies do not cross sites on plain HTTP).', 'Two copies of the app on an iPad over HTTP.']),
        ('m3', 'M3. Switch pages (built: Open)', False, ['Open goes to B&#39;s page; add the way back and the same switcher there.', 'One scope at a time; the app loads again at each switch.', 'Nothing new on the server.']),
        ('m4', 'M4. The home box forwards', False, ['A&#39;s server keeps B&#39;s key and forwards calls.', 'A is in the path of every call to B (against ADR 0093 rule 1).', 'Box A compromised = B controlled.']),
    ]
    cards = ''.join(f'<div class="opt{" rec new" if rec else ""}"><h2>{t}{badge("Recommended", "ok") if rec else ""}</h2>{dg(k)}<ul>{"".join(f"<li>{x}</li>" for x in li)}</ul></div>' for k, t, rec, li in opts)
    rows = [('One UI: one Targets list for both nights, one time axis', 'yes', 'no: two apps side by side', 'no: one at a time', 'yes'),
            ('A compromised home page (an XSS, or another device at A&#39;s address)', 'can run B&#39;s nights (start, skip, end, edit); B moves only to catalogue targets within its own guards; no moves by hand, no site, no settings, no files',
             'cannot script B&#39;s frame; can overlay it to trick a tap', 'nothing new', 'as M1, and a compromised box A holds B&#39;s key'),
            ('Limits on the server', 'right ticked on B; a list in api-routes.json; Start shown and logged on B; revocable; 30 days unused', 'B lets only paired origins frame it', '-', 'A&#39;s list'),
            ('Effort', 'server M, web M + M (one box-aware client)', 'server S-M, web M, a real-iPad check first', 'S', 'server L, web S'),
            ('Fits N heads (a master reads its heads)', 'yes: the same client', 'no', 'no', 'partly'),
            ('Every new screen', 'is box-aware once the client is (rule: through useBox())', 'works with no work', 'works with no work', 'through the forwarder')]
    tbl = '<table class="maptbl"><tr><th></th><th>M1 Manage right</th><th>M2 Embed</th><th>M3 Switch</th><th>M4 Forward</th></tr>' + ''.join(
        '<tr>' + ''.join(f'<td>{c}</td>' for c in r) + '</tr>' for r in rows) + '</table>'
    board = (f'<div class="boardw"><h2 style="margin:0">Managing another box from one page: four ways</h2>'
             f'<div style="display:grid;grid-template-columns:repeat(4,1fr);gap:12px">{cards}</div>{tbl}'
             '<p class="why">Recommended: <b>M1</b>, and M3 (<i>Open on dome-nuc</i>, with the way back) for what M1 does not cover. Blue frames: a page; ember lines: what controls a box.</p></div>')
    notes = """<h2>Why M1</h2><ul><li>It is the only option with one Targets list and one time axis for two nights: the reason to manage from one page.</li>
<li>Its client is the one use case 2 needs anyway: a master's Monitor reads its heads' pictures from their boxes.</li>
<li>Its risk is bounded on the server, not by the page being careful (review S1): the right is ticked on B, only routes marked <code>manage</code> answer, a remote Start is logged and shown on B, the key ends after 30 days unused and is revoked on B.</li>
<li>M2 is the safest against a compromised home page, but it fails on plain HTTP sign-in and on iPad speed, and gives no cross-scope view. Kept as a fallback if M1&#39;s risk is judged too high.</li></ul>"""
    write('10-manage-options.html', 'Managing another box from one page: four ways compared', board, notes)

# ================================================================ 11: the right chosen on B at pairing; the selector lists scopes
def p11():
    sheet = ('<div class="pop new" style="left:50%;top:50%;transform:translate(-50%,-50%);width:560px;display:flex;flex-direction:column;gap:10px">'
             '<h4 style="margin:0">Add a device</h4>'
             '<div class="why">For a phone or a laptop that signs in here, or for <b>another box&#39;s page</b> (garden-pi shows several scopes on one page).</div>'
             '<div class="seg"><button>This device</button><button class="on">Another box&#39;s page</button></div>'
             '<div class="field" style="font-weight:600">What may that page do on dome-nuc?</div>'
             '<div class="radio"><i></i><b>Watch</b><span>its state, the last picture of each camera, tonight&#39;s strip and alerts</span></div>'
             '<div class="radio on"><i></i><b>Watch and run its nights</b><span>also: plans, the sky as seen from here, Start, Pause, Skip, End, live edits and Stop motion. '
             'Never by hand: no moves, cooler, focuser, settings, security or files. Every Start from it is shown here.</span></div>'
             '<div style="display:flex;align-items:center;gap:14px"><div class="code6"><span class="c">4</span><span>8</span><span>1</span><span>9</span><span>0</span><span>6</span></div>'
             '<div class="why">Type this code on the other page within 5 minutes. You can revoke it here at any time.</div></div>'
             '<div class="btnrow"><span style="flex:1"></span><button>Done</button></div></div>')
    top = lib.topbar('17:40', 17.67, rig='C11', sub='ASI2600MC &#183; CEM70 &#183; dome-nuc', clock_note='Dark 18:52 &#8211; 06:31 &#183; Moon 31 %')
    body = M['monitor_body'](f'<span class="chip">{num(1)}<b>Crab Nebula</b> &#183; not started</span>', 'stars', 11).replace('California', 'Crab').replace('Jellyfish Nebula', 'Owl Nebula').replace('Jellyfish', 'Owl').replace('0.0 &deg;C &#183; 83 %', '&minus;10.0 &deg;C')
    d1 = (f'<div class="dev ipadl touch">{top}<div class="app">{lib.rail("monitor")}<div class="wsp" style="grid-template-rows:1fr;position:relative">{body}'
          f'<div style="position:absolute;inset:0;background:rgba(0,0,0,.6)"></div>{sheet}</div></div>'
          + lib.runbar('Ready', 'ok', 'Ready: 2 targets, 19:10 to 05:30', '1 Crab Nebula, then 2 Owl Nebula', '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')
          + '<div class="stat"><span class="ok">Nothing needs you.</span><span style="flex:1"></span><span>dome-nuc</span><span>v0.34.0</span></div></div>')

    def row(col, name, sub, kind, sel=False):
        return (f'<div class="scoperow{" sel" if sel else ""}"><span class="dot" style="background:{col}"></span><div class="nm"><b>{name}</b><span>{sub}</span></div>'
                f'<span style="width:88px;height:36px;position:relative">{thumb(kind, 88, 36)}</span></div>')
    pop = ('<div class="pop2 new" style="left:84px;top:46px;width:470px;padding:4px">'
           f'<div class="scoperow"><span>{ic("scopes","s")}</span><div class="nm"><b>All scopes</b><span>4 scopes &#183; 6 boxes</span></div><span></span></div>'
           + row('var(--accent)', 'Askar V80', 'Ready &#183; this box, garden-pi', 'refractor', True)
           + row('var(--faint)', 'C11', f'Ready &#183; dome-nuc &#183; {badge("Manage", "ok")}', 'sct')
           + row('var(--accent)', 'Triple Askar', f'Running &#183; {bx("A", True)} garden-pi-4 {bx("B")} garden-pi-5 {bx("C")} garden-pi-6 &#183; {badge("Manage", "ok")}', 'dual')
           + row('var(--faint)', 'Newton 200', f'Offline &#183; club-roof &#183; {badge("Watch")} opens on its page', 'newton')
           + f'<div class="scoperow" style="border-bottom:0"><span>{ic("plus","s")}</span><div class="nm"><b>Add a scope</b><span>a box on this network, an address, or a QR</span></div><span></span></div></div>')
    body2 = M['monitor_body'](f'<span class="chip acc">{num(1)}<b>California Nebula</b></span>')
    d2 = (f'<div class="dev ipadl touch">{top_askar()}<div class="app">{lib.rail("monitor")}<div class="wsp" style="grid-template-rows:1fr;position:relative">{body2}</div></div>'
          + lib.runbar('Ready', 'ok', 'Askar V80 &#183; Ready: 2 targets, 18:55 to 04:40', '1 California Nebula, then 2 Rosette Nebula', '<button class="pri">Start Askar V80&#39;s night</button><button class="stopm">Stop motion</button>')
          + f'{stat()}{pop}</div>')
    notes = """<h2>Rules</h2><ul><li>The right is chosen <b>on the box that gives it</b> (dome-nuc), by its admin; the page that pairs cannot raise it. Default: Watch. To change it, pair again.</li>
<li>The switcher lists <b>scopes</b>, not boxes: Triple Askar is one row with its three boxes (A, the master, in ember). A scope's right is the right on its master.</li>
<li>Choosing a <b>Manage</b> scope keeps you on this page (the next pages). Choosing a <b>Watch</b> scope offers <i>Open on club-roof</i>, as built.</li></ul>"""
    write('11-manage-pairing.html', 'Manage: the right chosen at pairing, and the selector by scope', frames(
        ('On dome-nuc (C11): Settings, Security, Add a device, for another box&#39;s page: the right is chosen here.', d1),
        ('On garden-pi&#39;s page: the rig name lists scopes with their right; Triple Askar is one scope of three boxes.', d2)), notes)

# ================================================================ 12: Targets for the selected scope, with both scopes' nights as lanes
P_ = P['P']
def p12():
    nightC = (f'<b class="t" style="left:{P_(19.2):.1f}%;width:{P_(23.4)-P_(19.2):.1f}%;background:var(--c1)">1 Crab</b>'
              f'<b class="t" style="left:{P_(23.5):.1f}%;width:{P_(3.2)-P_(23.5):.1f}%;background:var(--c2)">2 Owl</b>'
              f'<span class="free new" style="left:{P_(3.2):.1f}%;width:{P_(5.6)-P_(3.2):.1f}%">2 h 25 free</span>')
    nightA = (f'<b class="t" style="left:{P_(18.92):.1f}%;width:{P_(23.5)-P_(18.92):.1f}%;background:var(--c1)">1 California</b>'
              f'<b class="t" style="left:{P_(23.67):.1f}%;width:{P_(4.67)-P_(23.67):.1f}%;background:var(--c2)">2 Rosette</b>'
              f'<span class="free" style="left:{P_(4.67):.1f}%;width:{P_(5.92)-P_(4.67):.1f}%">free</span>')
    rows = (f'<div class="lane2 head new" style="outline:1px solid var(--accent);outline-offset:-1px;border-radius:8px"><div class="nm"><b>C11&#39;s night</b><span>dome-nuc &#183; Crab and Owl</span></div>'
            f'<div class="tr">{nightC}</div><div class="sc">2 h 25 free</div></div>'
            f'<div class="lane2 head new"><div class="nm"><b>Askar V80&#39;s night</b><span>this box &#183; California and Rosette</span></div>'
            f'<div class="tr">{nightA}</div><div class="sc">1 h 15 free</div></div>'
            f'<div class="lane2 head"><div class="nm"><b>Moon</b><span>31 % lit, sets 23:10</span></div><div class="tr"><i style="left:0;width:{P_(23.17):.1f}%;background:#ece6e0;opacity:.35;top:9px;height:4px"></i></div><div class="sc">until 23:10</div></div>')
    cands = [('Cat&#39;s Eye Nebula', 'NGC 6543 &#183; planetary &#183; 20&Prime;', (18.0, 6.3), None, 'fits 2 h 25', 'ok'),
             ('Eskimo Nebula', 'NGC 2392 &#183; planetary &#183; 48&Prime;', (20.2, 6.0), None, 'fits 2 h 25', 'ok'),
             ('Bode&#39;s Galaxy', 'M 81 &#183; galaxy &#183; 27&prime;', (18.0, 6.5), None, 'fits 2 h 25', 'ok'),
             ('Leo Triplet', 'M 65, M 66 &#183; galaxies &#183; 40&prime;', (0.5, 6.3), None, 'too big', ''),
             ('Sombrero Galaxy', 'M 104 &#183; galaxy &#183; 9&prime;', (4.2, 6.3), None, 'low at dawn', ''),
             ('Jupiter', 'planet &#183; 44&Prime;', (18.0, 4.0), (18.0, 23.1), 'not deep sky', '')]
    for i, (nm, sub, win, moon, v, c) in enumerate(cands):
        rows += (f'<div class="lane2{" sel" if i == 0 else ""}"><div class="nm"><b>{nm}</b><span>{sub}</span></div>'
                 f'<div class="tr">{P["lane_track"](win, moon)}</div><div class="sc {c}">{v}</div></div>')
    lst = f'<div class="tn">{P["axis"]()}<div class="listsc">{rows}</div></div>'
    main = card('Tonight &#183; for C11', P['SEARCH'] + lst, extra='<span class="why new">ranked from dome-nuc&#39;s site and C11&#39;s field (0.9&deg; &#215; 0.6&deg;)</span>' + P['seg_ls']('List'), cls='grow')
    t = lib.picture(340, 150, 'stars', seed=12, uid='ce', zoom=1.4)
    ob = (f'<div class="ihead"><b>Cat&#39;s Eye Nebula</b><span class="why">NGC 6543 &#183; C 6</span></div>'
          f'<div class="thumb">{t}<div class="fr" style="left:120px;top:48px;width:96px;height:64px"></div><span class="cap2">C11&#39;s field 0.9&deg; &#215; 0.6&deg;</span></div>'
          + P['alt_curve']('var(--c3)', (0.0, 1.0), h=52)
          + '<dl class="kv"><dt>Tonight</dt><dd>above 30&deg; all night (from dome-nuc)</dd><dt>Fits</dt><dd>C11 after 2 Owl: 03:15 to 05:35</dd></dl>'
          + '<div class="btnrow new"><button>Add to C11&#39;s night</button><button>Frame it</button><span style="flex:1"></span><button class="ghost" style="width:36px;padding:0">&#8943;</button></div>'
          + '<div class="why new">&#8943; has <i>Add to Askar V80&#39;s night</i> (ranked there from garden-pi). Nothing moves.</div>')
    obj = card('Object', ob, cls='grow insp')
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{main}</div><div class="col">{obj}</div></div>'
    tb = ('<span class="inp sel" style="font-weight:700">Plan: Crab and Owl &#183; C11</span><span class="inp sel">Tonight, Wed 23 Dec</span>'
          '<span style="flex:1"></span><span class="quiet">2 targets &#183; 2 h 25 free before dawn</span>')
    rb = lib.runbar('Ready', 'ok', 'C11 &#183; Ready: 2 targets, 19:10 to 03:15', 'on dome-nuc &#183; 1 Crab Nebula, then 2 Owl Nebula &#183; ends with Park',
                    '<button class="pri">Start C11&#39;s night</button><button class="stopm">Stop motion</button>')
    d = dev(top_c11(), rail2('plan', ('equipment', 'logs')), ws, rb, stat(), toolbar=tb)
    notes = """<h2>Rules</h2><ul><li><b>Your nights</b> lists every scope this page may manage, each as its night with its free time; the selected scope's lane is outlined. A Watch scope is not listed (its night is not readable).</li>
<li>The candidates are ranked by the <b>selected scope's box</b> (its site, its field, its Moon): <code>/api/sky/tonight</code> on dome-nuc with the manage key. For two scopes on one site the ranking only differs by field.</li>
<li>Every button names the scope: <i>Add to C11&#39;s night</i>. The other scope is one tap away in &#8943;, never the default.</li>
<li>Equipment and Logs are greyed with their reason (they are not in the Manage right) and open on dome-nuc&#39;s own page.</li></ul>"""
    write('12-one-targets.html', 'One page: Targets for the selected scope, both nights in view', frames(('iPad, afternoon: C11 (on dome-nuc) selected from garden-pi&#39;s page; C11 has 2 h 25 free at the end of its night.', d)), notes)

# ================================================================ 13: Night of a managed scope; laptop: both nights side by side
REPL = [('California Nebula', 'Crab Nebula'), ('NGC 1499', 'M 1'), ('Rosette Nebula', 'Owl Nebula'), ('NGC 2244', 'M 97'), ('1 California', '1 Crab'), ('2 Rosette', '2 Owl'),
        ('Plan: California and Rosette', 'Plan: Crab and Owl &#183; C11'), ('saved on the box, revision 7', 'saved on dome-nuc, revision 4')]
def c11ify(h):
    for a, b in REPL: h = h.replace(a, b)
    return h.replace(' new"', '"')  # the planning pages' own marks are not what is new here

def p13():
    nd = c11ify(P['night_doc']('ros', selblk='S')).replace('<h3>Night</h3>', '<h3>Night &#183; C11</h3>', 1)
    ins = c11ify(P['insp_card'](P['insp_target']('ros', 'S', curve_h=56)))
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{nd}</div><div class="col">{ins}</div></div>'
    rb = lib.runbar('Ready', 'ok', 'C11 &#183; Ready: 2 targets, 19:10 to 03:15', 'on dome-nuc &#183; 1 Crab Nebula, then 2 Owl Nebula &#183; ends with Park',
                    '<button class="pri">Start C11&#39;s night</button><button class="stopm">Stop motion</button>')
    d1 = dev(top_c11(), rail2('sequence', ('equipment', 'logs')), ws, rb, stat(), toolbar=c11ify(P['seq_toolbar']()))
    # laptop: both nights side by side
    ndA = P['night_doc']('cal').replace('<h3>Night</h3>', f'<h3>Night &#183; Askar V80</h3><span class="why">this box</span>', 1)
    ndC = c11ify(P['night_doc']('ros', warn=False)).replace('<h3>Night</h3>', f'<h3>Night &#183; C11</h3><span class="why">dome-nuc</span>', 1)
    ws2 = f'<div class="ws" style="grid-template-columns:1fr 1fr"><div class="col pane focus">{ndC}</div><div class="col pane">{ndA}</div></div>'
    tb2 = ('<span class="seg small new"><button>One</button><button class="on">Side by side</button></span><span class="quiet">the Inspector opens over the pane you tap</span>'
           '<span style="flex:1"></span><span class="quiet">C11: saved on dome-nuc, revision 4 &#183; Askar V80: revision 7</span>')
    d2 = dev(top_c11(), rail2('sequence', ('equipment', 'logs')), ws2, rb, stat(), kind='laptop2', toolbar=tb2)
    notes = """<h2>Rules</h2><ul><li>Night is the approved Night page (one editor). For a managed scope it reads and saves <b>that scope&#39;s plan on its master</b> (<code>GET/PUT /api/plans/:id</code> on dome-nuc); revisions and Undo are the box&#39;s own, so a change made on dome-nuc&#39;s own page meanwhile is seen, not overwritten.</li>
<li>The run bar names the scope and its box; <i>Start C11&#39;s night</i> runs dome-nuc&#39;s own checks and shows "Started from garden-pi&#39;s page" on dome-nuc. There is no "Start all".</li>
<li>On a laptop, <b>Side by side</b> shows both nights; the outlined pane is the one the run bar and the Inspector follow.</li>
<li>The rows are (block, head) with one head: a joined scope adds head rows here (page 16), the editor is not reshaped.</li></ul>"""
    write('13-one-night.html', 'One page: the night of a managed scope', frames(
        ('iPad: C11&#39;s night, read and saved on dome-nuc, edited from garden-pi&#39;s page.', d1),
        ('Laptop 1280 x 800: both nights side by side; C11&#39;s pane outlined (the run bar follows it).', d2)), notes)

# ================================================================ 14: Monitor side by side
def pane(name, box, chips_tl, kind, seed, st, line, buttons, focus=False, need=False, picw=420, pich=330):
    pic = picture(picw, pich, kind, seed=seed, uid='pn' + name[:2])
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    ov = (f'<div class="ov" style="left:8px;top:8px">{chips_tl}</div>'
          f'<div class="ov" style="left:8px;bottom:8px">{chip(ic("thermo","s")+("&minus;10.0 &deg;C" if name=="C11" else "0.0 &deg;C"))}{chip(ic("guide","s")+("lost" if need else "0.62&Prime;"), "warn" if need else "")}</div>')
    rl = f'<div class="runline new">{badge(*st)}<span class="what">{line}</span>{buttons}<button class="stopm">Stop motion</button></div>'
    return (f'<div class="pane{" focus" if focus else ""}" style="min-height:0"><section class="card grow"><header><h3>{name}</h3><span class="why">{box}</span><span class="menu">&#8943;</span></header>'
            f'<div class="pic">{pic}{ov}</div>{rl}</section></div>')

def p14():
    c = pane('C11', 'dome-nuc &#183; Manage', f'<span class="chip acc">{num(1)}<b>Crab Nebula</b></span><span class="chip warn">{ic("alert","s")}Guiding lost 22:09</span>', 'stars', 11,
             ('Needs you', 'need'), 'waiting for the guide star, 4 of 15 min', '<button>Pause</button><button>Skip</button><button>More</button>', focus=True, need=True)
    a = pane('Askar V80', 'this box', f'<span class="chip acc">{num(1)}<b>California Nebula</b></span><span class="chip">{fl("Ha")} 85 of 120</span>', 'california', 3,
             ('Running', 'run'), 'flip 22:41, then 2 Rosette at 23:40', '<button>Pause</button><button>Skip</button><button>More</button>')
    tl = card('Tonight, every scope', M['lanes_all']().replace('Twin Askar', 'Triple Askar'), menu=False)
    ws = f'<div class="ws" style="grid-template-columns:1fr 1fr;grid-template-rows:1fr auto">{c}{a}<div style="grid-column:1 / span 2">{tl}</div></div>'
    tb = '<span class="seg small new"><button>One</button><button class="on">Side by side</button></span><span class="quiet">C11 and Askar V80 &#183; tap a pane to make it the run bar&#39;s</span>'
    rb = lib.runbar('Needs you', 'need', 'C11 &#183; 1 Crab Nebula &#183; waiting for the guide star', 'on dome-nuc &#183; skips to 2 Owl Nebula at 22:24 if no star comes back',
                    '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', 13)
    top = top_c11('22:31', NOW)
    d = dev(top, rail2('monitor', ('equipment', 'logs')), ws, rb, stat('C11: guiding lost 22:09', 'warn'), toolbar=tb)
    d = d.replace('<div class="lanes">', '<div class="lanes" style="max-height:150px;overflow:hidden">', 1)
    notes = """<h2>Rules</h2><ul><li><b>One</b> is today&#39;s Monitor for the selected scope. <b>Side by side</b> shows two managed scopes, each pane with its picture, its chips and its own run line; <b>each pane&#39;s Stop motion acts on that pane&#39;s scope</b> and never asks (as built).</li>
<li>The run bar follows the outlined pane (the last one tapped), so the bar&#39;s buttons are never about the other scope.</li>
<li>The picture of the other box comes through the manage key&#39;s status stream (<code>/api/ws?view=remote</code>, nothing private) and its last-frame route; the time line under them is All scopes&#39; lanes (page 03).</li>
<li>Three or more managed scopes: Side by side takes the two you choose; All scopes stays the overview. The phone keeps the Scopes tab and a Glance per scope (page 09).</li></ul>"""
    write('14-one-monitor.html', 'One page: Monitor, two scopes side by side', frames(('iPad, 22:31: C11 needs you (its pane outlined, the run bar follows it), Askar V80 runs.', d)), notes)

# ================================================================ 15: the model
def p15():
    def head(letter, cam, role, master=False):
        return f'<div class="headr">{ic("camera","s")}{bx(letter, master) if letter else ""}<span>{cam} &#183; <code>{role}</code></span></div>'
    def mnt(t):
        return f'<div class="headr mnt">{ic("mount","s")}<span>{t}</span></div>'
    def boxr(name, sub, inner):
        return f'<div class="boxr"><div class="bh">{ic("box","s")}<b>{name}</b><span>{sub}</span></div>{inner}</div>'
    uc1 = (f'<div style="display:flex;flex-direction:column;gap:10px">'
           f'<div class="scopebox"><h3>C11 <small>scope s_8q&#8230; &#183; master dome-nuc</small></h3>{boxr("dome-nuc", "master", mnt("CEM70, guider, the night") + head("", "ASI2600MC", "main"))}</div>'
           f'<div class="scopebox"><h3>Askar V80 <small>scope s_3k&#8230; &#183; master garden-pi</small></h3>{boxr("garden-pi", "master &#183; serves the page", mnt("AM5, guider, the night") + head("", "ASI2600MM", "main"))}</div>'
           '<div class="keys">The page holds: a <b>manage</b> key for dome-nuc. Control of C11 goes to dome-nuc.</div></div>')
    j1 = (f'<div class="scopebox"><h3>Twin Askar <small>one box, two cameras (J1)</small></h3>{boxr("garden-pi", "master", mnt("AM5, guider, the night") + head("A", "ASI2600MM", "main", True) + head("B", "ASI2600MM", "main2"))}'
          '<div class="keys">No key: one box. The plan has a row per head.</div></div>')
    uc2 = (f'<div class="scopebox"><h3>Triple Askar <small>one scope, three boxes</small></h3>'
           f'{boxr("garden-pi-4", "master (A)", mnt("AM5, guider, the night, dither, flip, clock") + head("A", "ASI2600MM &#183; Ha", "main", True))}'
           f'{boxr("garden-pi-5", "head (B)", head("B", "ASI2600MM &#183; OIII", "main"))}{boxr("garden-pi-6", "head (C)", head("C", "ASI2600MM &#183; SII", "main"))}'
           '<div class="keys">Master to heads: the <b>link</b> (server to server). The page: <b>manage</b> on A, <b>watch</b> on B and C for their pictures. Control only through A.</div></div>')
    words = [('Box', 'one SkyCtl server', '<code>box_id</code> b_&#8230; (built)'), ('Head', 'one imaging camera and its train; never moves a mount', '<code>&lt;box_id&gt;/&lt;camera role&gt;</code>: main, main2'),
             ('Scope', 'one mount and all on it: 1 to N heads, one guider, one night', '<code>scope_id</code> s_&#8230;, made by its master, kept for good'),
             ('Master', 'the box with the mount: mount, guider, night, dither, flip, clock', 'a role in a scope, fixed when joining'),
             ('Night', 'a plan and its run; belongs to a scope', 'stored and run on the master')]
    rights = [('watch', 'glance, last picture of each head, a run&#39;s frames and thumbnails', 'All scopes; heads&#39; pictures in a joined Monitor'),
              ('manage', 'watch + its own scope&#39;s night: plans, sky as seen from it, Start, Pause, Skip, End, edits, Stop motion, the status without anything private', 'Targets, Frame, Night, Monitor, Review on one page'),
              ('link', 'the link socket only', 'master to head, server to server'),
              ('signed in', 'everything, on the box&#39;s own page', '<i>Open on &lt;box&gt;</i>')]
    t1 = '<table class="maptbl"><tr><th>Word</th><th>What</th><th>Identity, home</th></tr>' + ''.join(f'<tr><td>{a}</td><td>{b}</td><td>{c}</td></tr>' for a, b, c in words) + '</table>'
    t2 = '<table class="maptbl"><tr><th>Right</th><th>Reaches</th><th>Used by</th></tr>' + ''.join(f'<tr><td><code>{a}</code></td><td>{b}</td><td>{c}</td></tr>' for a, b, c in rights) + '</table>'
    rules = ('<ol style="margin:0;padding-left:18px;font-size:13px;color:var(--muted)"><li><b>The page reads from every box; it controls a scope only through its master.</b></li>'
             '<li><b>A box grants rights only for itself</b> (written on the key; each route says which right reaches it in api-routes.json).</li>'
             '<li><b>Nothing moves by hand from another box&#39;s page.</b> A key may at most run a night, which moves only as the box&#39;s server decides.</li></ol>')
    board = (f'<div class="boardw"><h2 style="margin:0">One model for both use cases</h2>{rules}'
             f'<div class="model">{uc1}{j1}{uc2}</div><div style="display:grid;grid-template-columns:1fr 1fr;gap:14px">{t1}{t2}</div>'
             '<p class="why">Left: use case 1 (two scopes, each its own master). Middle: J1 (two heads on one box). Right: use case 2 (three heads, three boxes). The same five words and three rights in each; the UI lists scopes, and inside a scope, heads.</p></div>')
    notes = """<h2>What has to change before the fleet pull requests merge</h2><ul>
<li>#1126: the glance gets <code>scope</code> and <code>heads[]</code> and renames its journal field <code>head</code> to <code>events.seq</code>; hello gets <code>fleet</code> and <code>scope</code>; a standalone box makes its <code>scope_id</code>; tokens get <code>rights</code> and routes a <code>remote</code> field (S1, watch only for now); the home box&#39;s list keeps <code>box_id</code>, <code>name</code>, <code>scope_id</code> with each origin.</li>
<li>#1128: <code>Peer</code> gets <code>rights</code> and <code>scope_id</code>; the store groups boxes into scopes; cards and the switcher are per scope; <code>client.ts</code> becomes the <code>BoxClient</code> the main screens will use.</li>
<li>ADR 0093: an addendum with the words, the rules and the rights.</li></ul>
<p>Fine as they are: the plan document (schema 1 keeps unknown fields; per-head rows are an optional addition), the mosaic (a panel is a pointing of the whole scope), the run engine.</p>"""
    write('15-model.html', 'The model: box, head, scope, master, night, and the rights on a key', board, notes)

# ================================================================ 16: three heads on one mount
class Off(M['Off']): pass
def rig_triple():
    d = lib.Draw()
    for k, (dy, suf) in enumerate(((0, ''), (-200, 'B'), (-400, 'C'))):
        d.L(-30, dy, 760, dy, cls='axis')
        M['ota'](Off(d, dy, suf))
    for y0 in (-128, -328):
        for x in (206, 334): d.R(x, y0, x + 18, y0 + 56, rx=2, part='optics')
    lib.guidescope(d, 168, -472, 232, 330)
    by, bx_ = lib.mount(d, 271, 72)
    for i, (nm, L) in enumerate((('box', 'A'), ('boxB', 'B'), ('boxC', 'C'))):
        x0 = bx_ + 100 + i * 86
        d.R(x0, by + 48, x0 + 66, by + 80, rx=3, part=nm); d.A(nm, x0 + 33, by + 48)
    return d

def rig3_panel(W=700, H=560):
    d = rig_triple()
    ox, oy, s = d.fit(W, H, 18)
    svg = d.svg(ox, oy, s, None)
    tags = ''
    for part, lab, master in (('box', 'A', True), ('boxB', 'B', False), ('boxC', 'C', False), ('focuser', 'A', True), ('focuserB', 'B', False), ('focuserC', 'C', False)):
        if part in d.anch:
            ax, ay = d.anch[part]
            tags += f'<span style="position:absolute;left:{ox+ax*s-9:.0f}px;top:{oy+ay*s-24:.0f}px">{bx(lab, master)}</span>'
    return f'<div class="rigwrap" style="width:{W}px;height:{H}px;flex:none"><svg viewBox="0 0 {W} {H}">{svg}</svg>{tags}</div>'

HEADS = [('A', 'Ha', 'garden-pi-4', True), ('B', 'O', 'garden-pi-5', False), ('C', 'S', 'garden-pi-6', False)]
def heads_card(lost=None):
    rows = ''
    for L, f, box, m in HEADS:
        if L == lost:
            rows += f'<div class="row" style="min-height:40px">{bx(L)}<div class="nm"><b>Head {L} &#183; {box}</b><span style="color:var(--bad)">not answering since 22:33 &#183; kept frame 34</span></div>{badge("Lost", "bad")}</div>'
        else:
            rows += f'<div class="row" style="min-height:40px">{bx(L, m)}<div class="nm"><b>Head {L} &#183; {box}</b><span>{fl(f)} &#8722;10.0 &deg;C &#183; {"212" if L == "A" else ("186" if L == "B" else "240")} GB free &#183; clock {"master" if m else ("+0.4 ms" if L == "B" else "&#8722;0.2 ms")}</span></div>{badge("In step", "ok")}</div>'
    extra = ''
    if lost:
        extra = ('<div class="warnline">Head C not answering. The night goes on with A and B.</div>'
                 '<div class="btnrow fill"><button>Wait for C</button><button class="pri">Go on without C</button></div>'
                 '<div class="why">Going on is what happens by itself after 5 min. C keeps its open frame and joins at the next group when it is back.</div>')
    return card('Heads', rows + extra, ('Needs you', 'need') if lost else ('3 heads', 'ok'), cls='new')

T0, T1 = 21.92, 22.62
def tx(t): return (t - T0) / (T1 - T0) * 100
def together3(lost=False):
    now = 22.6 if lost else NOW
    exp = 300 / 3600; dither = 40 / 3600; gap = 6 / 3600
    rows = {'A': '', 'B': '', 'C': ''}; qw = ''; mk = ''
    t = 21.93; g = 28; k = 0
    cols = {'Ha': 'var(--fHa)', 'O': 'var(--fO)', 'S': 'var(--fS)'}
    while t < T1:
        for L, f, _, _ in HEADS:
            if t >= now: continue
            end = min(t + exp, now)
            if not lost and L == 'C' and g == 31:  # C sits out one group for its autofocus, the others go on
                rows[L] += f'<i class="af" style="left:{tx(t):.2f}%;width:{tx(t + exp)-tx(t)-.4:.2f}%">AF</i>'
                continue
            if lost and L == 'C' and t > 22.5:
                rows[L] += f'<i class="miss" style="left:{tx(t):.1f}%;width:{tx(T1)-tx(t):.1f}%">{g} and on: not taken, box C not answering since 22:33</i>'
                continue
            rows[L] += f'<i style="left:{tx(t):.2f}%;width:{tx(end)-tx(t)-.4:.2f}%;background:{cols[f]}">{g if end - t > .02 else ""}</i>'
        t += exp + gap; g += 1; k += 1
        if k % 3 == 0 and t < T1:
            qw += f'<div class="qw" style="left:calc(86px + (100% - 86px) * {tx(t)/100:.4f});width:calc((100% - 86px) * {(tx(t + dither) - tx(t))/100:.4f})"></div>'
            qw += f'<span class="qlab" style="left:calc(86px + (100% - 86px) * {tx(t + dither/2)/100:.4f})">dither {9 + k//3}</span>'
            mk += f'<b class="mk" style="left:{tx(t + 0.002):.1f}%;color:var(--info)">&#9670;</b>'
            t += dither
    gv = [abs(v) * .6 + .25 for v in walk(140, 9, .18, .75)]
    gsvg = '<svg viewBox="0 0 1000 28" preserveAspectRatio="none">' + series(gv[:int(140 * tx(now) / 100)], 1000 * tx(now) / 100, 28, 0, 1.6, 'stroke="var(--info)" stroke-width="1.4" vector-effect="non-scaling-stroke"') + '</svg>'
    ax = ''.join(f'<b style="left:{tx(h + m/60):.1f}%">{h:02d}:{m:02d}</b>' for h, m in ((22, 0), (22, 10), (22, 20), (22, 30)))
    lane = lambda name, inner: f'<div class="lane"><span>{name}</span><div class="lt">{inner}</div></div>'
    body = ''.join(lane(f'{bx(L, m)} {lib.FNAME[f]}' + (' <span style="color:var(--bad)">&#10005;</span>' if lost and L == 'C' else ''), rows[L]) for L, f, _, m in HEADS)
    body += lane('Guiding', gsvg) + lane('Mount', mk) + f'<div class="tax"><span></span><div class="lt">{ax}</div></div>{qw}'
    body += f'<div class="nowl" style="left:calc(86px + (100% - 86px) * {tx(now)/100:.4f})"></div>'
    return f'<div class="lanes">{body}</div>'

def top3(now='22:31', now_h=NOW, extra=''):
    return lib.topbar(now, now_h, rig='Triple Askar', sub='ASI2600MM x 3 &#183; AM5 &#183; boxes A, B, C', rig_multi=True, clock_note=CLOCK, right_extra=extra)
RB3 = lib.runbar('Running', 'run', 'Triple Askar &#183; 1 Rosette Nebula &#183; group 34 &#183; A Ha, B OIII, C SII 34 of 60', 'Ends 02:55 &#183; dither every 3, all heads wait &#183; flip 01:12',
                 '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', 57)

def p16():
    # 1. Equipment: the rig drawing, three tubes, box letters; the Heads card
    rig = f'<section class="card grow"><header><h3>Rig</h3><span class="why">three tubes, one mount, three boxes</span><span class="menu">&#8943;</span></header>{rig3_panel()}</section>'
    topo = ('<svg class="topo" viewBox="0 0 330 96"><rect class="m" x="6" y="14" width="96" height="62" rx="8"/><rect x="118" y="14" width="96" height="62" rx="8"/><rect x="230" y="14" width="96" height="62" rx="8"/>'
            '<line x1="102" y1="45" x2="118" y2="45"/><path d="M54 76 V88 H278 V76" fill="none" stroke="var(--ok)" stroke-width="2"/>'
            '<text x="54" y="40" text-anchor="middle">A &#183; -4</text><text class="f" x="54" y="58" text-anchor="middle">master</text>'
            '<text x="166" y="40" text-anchor="middle">B &#183; -5</text><text class="f" x="166" y="58" text-anchor="middle">head</text>'
            '<text x="278" y="40" text-anchor="middle">C &#183; -6</text><text class="f" x="278" y="58" text-anchor="middle">head</text></svg>')
    js = card('Joined scope', topo + '<dl class="kv"><dt>Box A</dt><dd>mount, night, guiding, dithers, flip, clock</dd><dt>B, C</dt><dd>their camera, wheel, focuser</dd><dt>Frames</dt><dd>each box keeps its own</dd></dl>'
              '<div class="btnrow"><button>Add a head&#8230;</button><button>Split the scope&#8230;</button></div>', ('3 boxes', 'ok'))
    ws1 = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{rig}</div><div class="col">{js}{heads_card()}</div></div>'
    d1 = dev(top3(), lib.rail('equipment'), ws1, RB3, stat(right='this page is served by garden-pi-4'))
    # 2. Night: a block is one exposure length with a row per head
    def blk(L, f, d, n, s, goal, out=False):
        sty = ' style="grid-template-columns:62px 1fr 120px 74px;opacity:.55"' if out else ' style="grid-template-columns:62px 1fr 120px 74px"'
        return (f'<div class="blk"{sty}><span style="display:flex;gap:4px;align-items:center">{bx(L, L=="A")}{fl(f)}</span>'
                f'<span class="prog"><i style="width:{d/n*100 if n else 0:.0f}%"></i></span><span class="n">{d} of {n}{"" if not s else f" &#183; {s} s"}</span><span class="n" style="font-size:11.5px;color:var(--faint)">{goal}</span></div>')
    t1 = (f'<div class="tgt sel"><div class="hd">{num(1)}<b>Rosette Nebula</b><span class="why">NGC 2244</span><span class="when">{badge("Now", "run")} 19:12 to 02:55</span></div>'
          '<div class="why new" style="padding-left:32px">Block 1 &#183; 300 s, all heads together</div>'
          + blk('A', 'Ha', 34, 60, 300, 'goal 6 h') + blk('B', 'O', 34, 60, 300, 'goal 6 h') + blk('C', 'S', 33, 60, 300, 'goal 6 h')
          + '<div class="why" style="padding-left:32px">C is one behind: it sat out group 31 for its autofocus.</div></div>')
    t2 = (f'<div class="tgt"><div class="hd">{num(2)}<b>M 81 and M 82</b><span class="why">LRGB</span><span class="when">{badge("Planned")} 03:00 to 06:10</span></div>'
          '<div class="why new" style="padding-left:32px">Block 1 &#183; 120 s</div>' + blk('A', 'L', 0, 60, 120, 'no goal') + blk('B', 'R', 0, 30, 120, 'no goal') + blk('C', 'G', 0, 30, 120, 'no goal')
          + '<div class="why new" style="padding-left:32px">Block 2 &#183; 120 s</div>' + blk('A', 'L', 0, 30, 120, 'no goal') + blk('B', 'B', 0, 30, 120, 'no goal') + blk('C', 'L', 0, 0, 0, 'sits out', out=True) + '</div>')
    night = (f'<section class="card grow"><header><h3>Night</h3><span class="why">2 targets &#183; 3 heads</span><span class="menu">&#8943;</span></header>'
             f'<div class="bd scroll" style="gap:8px">{strip_m(M["SC"][1]["bars"], M["SC"][1]["flips"], h=58).replace("Ha + OIII", "3 heads")}'
             '<div class="step"><b>Start</b>cool all three cameras to &minus;10 &deg;C &#183; wait for dark</div>' + t1 + t2 +
             '<div class="step"><b>All night</b>guide on A &#183; dither every 3 groups, all heads wait &#183; autofocus: each head on its own, the others go on</div></div></section>')
    insp = card('Head C in block 1', f'<div style="display:flex;gap:8px;align-items:center">{bx("C")}{fl("S")}<b>SII</b><span class="why">on garden-pi-6</span></div>'
                '<div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:8px"><div class="field">Seconds<span class="inp lock" style="border-style:dashed;color:var(--disabled-fg)">300</span></div>'
                '<div class="field">Frames<span class="inp">60</span></div><div class="field">Gain<span class="inp">100</span></div></div>'
                '<div class="why">Seconds are the block&#39;s: all heads start and stop together. A head whose frames are done sits out the rest of the block.</div>'
                '<div class="r2"><div class="field">Autofocus<span class="inp sel">every 60 min and at 1 &deg;C</span></div><div class="field">Offset, bin<span class="inp">50 &#183; 1</span></div></div>', menu=False, cls='new')
    ws2 = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night}</div><div class="col">{insp}</div></div>'
    d2 = dev(top3(), lib.rail('sequence'), ws2, RB3, stat(right='this page is served by garden-pi-4'))
    # 3. Monitor: three pictures and the lanes; 4. head C lost
    def mon(lost=False):
        pics = ''
        for L, f, box, m in HEADS:
            p = M['head_pic'](L, f, 'rosette', 4 + 'ABC'.index(L), 250, 196, lost and L == 'C')
            p = p.replace(f'Head {L} &#183; OIII', f'Head {L} &#183; {lib.FNAME[f]}')
            p = re.sub(r'<div class="ov" style="right:8px;top:8px">.*?</div>', '', p, count=1)
            drive = {'A': 'garden-pi-4 &#183; 212', 'B': 'garden-pi-5 &#183; 186', 'C': 'garden-pi-6 &#183; 240'}[L]
            p = re.sub(r'garden-pi(-2)? &#183; \d+', drive, p, count=1)
            pics += p
        tl = card('Together', together3(lost) + ('<div class="why">C stopped answering at 22:33 after it saved frame 34; A and B go on.</div>' if lost else
                  '<div class="why">One start of all heads is a group; a dither waits for all three to close (hatched). C sat out group 31 to focus while A and B went on; no dither during it.</div>'), menu=False, cls='new')
        left = f'<div class="col"><div class="grid3 new" style="flex:1">{pics}</div>{tl}</div>'
        guide = card('Guiding', '<div class="big"><b>0.48&Prime;</b><span>RMS</span></div><div class="why">One guider on box A; each head&#39;s header gets the RMS over its frame.</div>', ('Guiding', 'run'))
        right = f'<div class="col">{heads_card("C" if lost else None)}{guide}</div>'
        ws = f'<div class="ws" style="grid-template-columns:1fr 330px">{left}{right}</div>'
        if lost:
            rb = lib.runbar('Needs you', 'need', 'Triple Askar &#183; 1 Rosette Nebula &#183; A, B 35 of 60 &#183; C not answering', 'Going on with A and B at 22:38 unless you choose',
                            '<button>Pause</button><button>Skip target</button><button>More</button><button class="stopm">Stop motion</button>', 57)
            return dev(top3('22:36', 22.6, f'<span class="trouble">{ic("link","s")}Box C not answering</span>'), lib.rail('monitor'), ws, rb, stat('Head C (garden-pi-6) not answering since 22:33', 'warn', 'this page is served by garden-pi-4'))
        return dev(top3(), lib.rail('monitor'), ws, RB3, stat(right='this page is served by garden-pi-4'))
    notes = """<h2>Rules (N heads)</h2><ul>
<li><b>A group</b> is one start of all live heads (<code>SYNCGRP</code>). The master gives each head a grant with its own deadline and moves nothing until every grant is closed; a silent head delays a move by one exposure plus 2 s at most.</li>
<li><b>A block is one exposure length with a row per head</b> (filter, frames, gain, offset, bin per head). A head that is done sits out the rest of the block; the block ends with its longest row. Old plans are one row (head A).</li>
<li><b>Dither, flip, centring</b>: once for the scope, between groups, drawn across every lane. <b>Autofocus</b>: a head that is due sits out the next group and focuses while the others go on; no dither or flip while any autofocus runs.</li>
<li><b>Drop of any head</b>: it keeps its open frame and takes nothing new; the scope goes on with the others after 5 min or at once; it joins at the next group. Drop of the master: every head finishes its frame and takes nothing (no free-run, decided).</li>
<li>The master&#39;s page reads each head&#39;s picture from that head&#39;s box with a <b>watch</b> key (rule 1); control goes only to the master. Review: one column per group with N thumbnails and a download per box (page 08, with three rows).</li></ul>"""
    write('16-three-heads.html', 'Three heads on one mount (use case 2, N = 3)', frames(
        ('Equipment: three tubes on one AM5, every device marked with its box letter (A, the master, in ember); Heads card.', d1),
        ('Night: block 1 is 300 s with a row per head; an LRGB target with two blocks, C sitting out block 2.', d2),
        ('Monitor, 22:31: three pictures and the Together lanes; C sat out group 31 for its autofocus while A and B went on.', mon()),
        ('Monitor, 22:36: head C stopped answering; A and B go on; Wait for C or Go on without C.', mon(True))), notes)

# ================================================================ index: add the new pages to this folder's index
def p_index():
    path = os.path.join(HERE, 'index.html')
    html = open(path).read()
    mark = '<!-- part2 -->'
    block = (mark + '<section class="below"><h2>Part 2: one page for two scopes, and N heads (2026-12-23)</h2><p>Design: <a href="one-ui-and-heads-design.md">one-ui-and-heads-design.md</a> (proposed). Pages written by <code>gen-manage.py</code>.</p><ul>'
             + ''.join(f'<li><a href="{f}">{n}</a></li>' for f, n in NAV[1:]) + '</ul></section>' + mark)
    if mark in html:
        a, _, rest = html.partition(mark); _, _, b = rest.partition(mark); html = a + block + b
    else:
        html = html.replace('<button class="toggle-red"', block + '<button class="toggle-red"', 1) if '<button class="toggle-red"' in html else html.replace('</body>', block + '</body>')
    open(path, 'w').write(html)

for fn in (p10, p11, p12, p13, p14, p15, p16, p_index):
    fn()
print('written 7 pages and the index')
