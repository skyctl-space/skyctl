# Shared pieces for the 2026-12-22 visual mockups: CSS (the approved 2026-12-21 language + extensions),
# icons, pictures (synthetic mono frames), meters and the telescope line drawings.
# Static mockups, not product code. Run gen.py from this folder.
import math, random, os, base64

HERE = os.path.dirname(os.path.abspath(__file__))
BASE_CSS = open(os.path.join(HERE, 'approved-ds.css')).read()

EXT_CSS = r"""
/* ---- 2026-12-22 extensions to the approved language ---- */
:root{--draw-line:#9a8f89;--draw-fill:#1c1816;--draw-detail:#5d5450;
  --fL:#ece6e0;--fR:#ff6b5e;--fG:#62e38f;--fB:#6aa2ff;--fHa:#ff5277;--fO:#3fd3c6;--fS:#ffab4a}
body.red{--draw-line:#c00000;--draw-fill:#0e0000;--draw-detail:#5c0000;
  --fL:#ff0000;--fR:#ff0000;--fG:#ff0000;--fB:#ff0000;--fHa:#ff0000;--fO:#e00000;--fS:#c00000}
body{padding:0;font-variant-numeric:tabular-nums}
::selection{background:var(--accent);color:var(--accent-ink)}
.dev.ipadl{width:1180px;height:820px;border-radius:0;border:0;box-shadow:none}
.below{padding:22px 28px 60px;max-width:1180px}
.below h1{font-size:20px;margin:0 0 6px}.below h2{font-size:15px;margin:18px 0 6px}
.below p,.below li{color:var(--muted);font-size:13.5px;max-width:980px}
.below .nav{margin:8px 0 10px}
.below table{border-collapse:collapse;font-size:13px;margin:6px 0}
.below td,.below th{border-bottom:1px solid var(--line-soft);padding:5px 10px;text-align:left;vertical-align:top;color:var(--muted)}
.below th{color:var(--fg)}
.ico svg{width:20px;height:20px}
svg.i{width:18px;height:18px;flex:none;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}
svg.i.s{width:15px;height:15px}svg.i.l{width:26px;height:26px}
.badge{display:inline-flex;align-items:center;gap:4px}
.badge svg.i{width:11px;height:11px;stroke-width:2.6}
.badge.need{border-color:#7a6220;color:var(--warn)}
.badge.off{border-style:dashed}

/* top bar, proposed: mark, rig, the night clock, then help, theme, gear (trouble only otherwise) */
.top2{display:flex;align-items:center;gap:10px;padding:0 10px;border-bottom:1px solid var(--line-soft);font-size:13px;min-width:0;height:44px;background:var(--bg)}
.rig{display:flex;flex-direction:column;line-height:1.15;padding:3px 10px;border-radius:8px;border:1px solid transparent}
.rig b{font-size:13.5px}.rig span{font-size:11px;color:var(--faint)}
.rig.multi{border-color:var(--line)}
.top2{position:relative}.top2 .grow{flex:1}
.clock{position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);display:flex;align-items:center;gap:10px;font-size:12px;color:var(--muted);white-space:nowrap}
.clock b{font-size:15px;color:var(--fg);letter-spacing:.01em}
.nb{position:relative;width:150px;height:12px;border-radius:6px;overflow:hidden;border:1px solid var(--line-soft)}
.nb .sky{position:absolute;inset:0}
.nb .now{position:absolute;top:-1px;bottom:-1px;width:2px;background:var(--fg)}
.trouble{display:inline-flex;align-items:center;gap:6px;min-height:30px;padding:0 10px;border-radius:99px;border:1px solid #7a2a24;color:var(--bad);font-size:12.5px;white-space:nowrap}
.trouble.w{border-color:#7a6220;color:var(--warn)}
.trouble.q{border-color:var(--line);color:var(--muted)}

/* the rig drawing with callouts */
.rigwrap{position:relative;flex:1;min-height:0}
.rigwrap>svg{position:absolute;inset:0;width:100%;height:100%}
.dl{fill:var(--draw-fill);stroke:var(--draw-line);stroke-width:1.15;vector-effect:non-scaling-stroke}
.dd{fill:none;stroke:var(--draw-detail);stroke-width:1;vector-effect:non-scaling-stroke}
.dl.sel{stroke:var(--accent);stroke-width:1.8}
.dl.ghost{fill:none;stroke-dasharray:4 3;stroke:var(--faint)}
.dl.glass{fill:#141b22}
body.red .dl.glass{fill:var(--draw-fill)}
.cl{fill:none;stroke:#6f6661;stroke-width:1;vector-effect:non-scaling-stroke}
.cl.sel{stroke:var(--accent)}
.ca{fill:var(--bg);stroke:#8a807a;stroke-width:1.2}
.ca.sel{stroke:var(--accent);fill:var(--accent)}
.axis{stroke:var(--draw-detail);stroke-width:.8;stroke-dasharray:10 4 2 4;fill:none;vector-effect:non-scaling-stroke}
.co{position:absolute;width:168px;height:66px;overflow:hidden;background:var(--surface);border:1px solid var(--line);border-radius:9px;padding:6px 9px 7px;font-size:12px;display:flex;flex-direction:column;gap:3px;cursor:pointer}
.co.sel{border-color:var(--accent);background:#211814}
body.red .co.sel{background:var(--raised)}
.co.ghost{border-style:dashed;background:transparent}
.co .t{display:flex;align-items:center;gap:6px;font-weight:700;font-size:12.5px;white-space:nowrap}
.co .m{white-space:nowrap;overflow:hidden}
.co .t .badge{margin-left:auto;font-size:9.5px;padding:0 6px}
.co .s{color:var(--muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.co .m{display:flex;align-items:center;gap:7px;color:var(--faint);font-size:11.5px}
.dimtag{position:absolute;font-size:10.5px;color:var(--faint);letter-spacing:.02em}

/* tasks */
.tasks{display:grid;grid-template-columns:repeat(3,1fr);gap:8px}
.tile .btnrow{flex-wrap:nowrap}
.tile{display:grid;grid-template-columns:48px 1fr;gap:10px;align-items:start;border:1px solid var(--line-soft);border-radius:9px;padding:8px 10px;background:var(--bg)}
.tile .pv{width:48px;height:48px;overflow:hidden;border-radius:7px;background:#0b0a09;border:1px solid var(--line-soft);display:grid;place-items:center}
.tile .tt{display:flex;flex-direction:column;gap:3px;min-width:0}
.tile .tt b{font-size:13px;display:flex;gap:6px;align-items:center;white-space:nowrap}
.tile .tt b .badge{margin-left:auto}
.tile .tt span{font-size:12px;color:var(--muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.tile button{margin-top:4px;align-self:flex-start;min-height:32px}

/* meters */
.meter-row{display:flex;align-items:center;gap:12px}
.fbar{display:grid;grid-template-columns:34px 1fr 92px;gap:8px;align-items:center;font-size:12.5px}
.fbar .tr{height:10px;border-radius:5px;background:#2a2421;overflow:hidden;position:relative}
.fbar .tr i{position:absolute;top:0;bottom:0;left:0;border-radius:5px}
.fbar .tr i.plan{background:repeating-linear-gradient(135deg,transparent 0 3px,rgba(255,255,255,.14) 3px 6px)}
.fbar .n{text-align:right;color:var(--muted)}
.fl{display:inline-grid;place-items:center;min-width:28px;height:20px;padding:0 4px;border-radius:5px;font-size:11px;font-weight:800;color:#0e0c0b}
body.red .fl{color:var(--accent-ink)}
.space{height:10px;border-radius:5px;background:#2a2421;position:relative;overflow:hidden}
.space i{position:absolute;top:0;bottom:0;left:0}
.plot{position:relative;border-radius:7px;background:var(--plot-bg,#080606);border:1px solid var(--line-soft);overflow:hidden;flex:none}
.plot svg{position:absolute;inset:0;width:100%;height:100%}
.legend{display:flex;gap:12px;font-size:11.5px;color:var(--faint);flex-wrap:wrap}
.legend i{display:inline-block;width:14px;height:0;border-top:2px solid;vertical-align:3px;margin-right:4px}
.legend i.d{border-top-style:dashed}

/* filmstrip under the picture */
.film{display:flex;gap:6px;padding:8px 10px;border-top:1px solid var(--line-soft);align-items:flex-end;flex:none;overflow:hidden}
.film .fr{display:flex;flex-direction:column;gap:3px;align-items:center;font-size:10.5px;color:var(--faint)}
.film .fr .th{width:58px;height:40px;border-radius:4px;overflow:hidden;border:1px solid var(--line-soft);position:relative;background:#000}
.film .fr .th svg{position:absolute;inset:0;width:100%;height:100%}
.film .fr .q{width:58px;height:4px;border-radius:2px;background:var(--ok)}
.film .fr.out .q{background:var(--warn)}
.film .fr.out .th{border-color:#7a6220}
.film .fr.now .th{border-color:var(--accent)}
.film .lab{font-size:11.5px;color:var(--faint);writing-mode:vertical-rl;transform:rotate(180deg);align-self:center}

/* logs timeline */
.tl{position:relative}
.lane{display:grid;grid-template-columns:86px 1fr;align-items:center;height:30px;border-bottom:1px solid var(--line-soft)}
.lane>span{font-size:12px;color:var(--faint);display:flex;gap:6px;align-items:center}
.lane .lt{position:relative;height:100%}
.lane .lt svg{position:absolute;inset:0;width:100%;height:100%;overflow:visible}
.tax{display:grid;grid-template-columns:86px 1fr;height:20px}
.tax .lt{position:relative;font-size:10.5px;color:var(--faint)}
.tax .lt b{position:absolute;font-weight:500;transform:translateX(-50%)}
.story{display:flex;flex-direction:column;gap:2px;overflow:hidden}
.st{display:grid;grid-template-columns:44px 22px 1fr auto;gap:8px;align-items:center;min-height:36px;padding:3px 8px;border-radius:7px;font-size:13px}
.st time{color:var(--faint);font-size:12px}
.st.sel{background:#211814;outline:1px solid var(--accent)}
body.red .st.sel{background:var(--raised)}
.st.ch{color:var(--faint);font-size:11.5px;font-weight:700;letter-spacing:.05em;text-transform:uppercase;min-height:24px;grid-template-columns:44px 1fr}
.st .w{color:var(--warn)}

/* pictures */
.picbox{position:relative;overflow:hidden;background:#000;border-radius:8px}
.picbox>svg{position:absolute;inset:0;width:100%;height:100%;display:block}
body.red .picbox::after{content:"";position:absolute;inset:0;background:#ff0000;mix-blend-mode:multiply;pointer-events:none;z-index:3}
.stale{position:absolute;inset:0;background:rgba(0,0,0,.45);z-index:2}

/* compare page */
.cmp{display:grid;grid-template-columns:1fr 1fr;gap:16px;margin:10px 0 6px}
.cmp figure{margin:0}.cmp img{width:100%;border:1px solid var(--line-soft);border-radius:8px;display:block}
.cmp figcaption{font-size:12.5px;color:var(--faint);margin-top:5px}
.lost{columns:2;column-gap:28px}
.lost li{break-inside:avoid;margin:0 0 6px}

/* board pages (language, top bar) at 1180 wide */
.board{width:1180px;min-height:820px;background:var(--bg);padding:18px 22px;display:flex;flex-direction:column;gap:14px}
.board h1{font-size:19px;margin:0}
.board .sub{color:var(--muted);font-size:13px;margin:0}
.bgrid{display:grid;grid-template-columns:repeat(3,1fr);gap:12px}
.bgrid.two{grid-template-columns:1fr 1fr}
.spec{background:var(--surface)}
.icons{display:grid;grid-template-columns:repeat(6,1fr);gap:8px 6px}
.icons div{display:flex;flex-direction:column;align-items:center;gap:4px;font-size:10.5px;color:var(--faint);text-align:center}
.icons svg.i{width:24px;height:24px;color:var(--fg)}
.tbdemo{border:1px solid var(--line-soft);border-radius:9px;overflow:hidden;position:relative}
.tbdemo .lab{font-size:12px;color:var(--faint);padding:6px 10px;border-top:1px solid var(--line-soft);background:var(--surface)}
.pop2{position:absolute;z-index:7;background:#1d1917;border:1px solid var(--line);border-radius:12px;box-shadow:var(--shadow);padding:8px;display:flex;flex-direction:column;gap:4px;font-size:13px}
body.red .pop2{background:var(--surface)}
.toggle-red{position:fixed;right:14px;bottom:14px;z-index:50}
body.red .tile .pv,body.red .fbar .tr,body.red .space,body.red .plot{background:var(--bg)}body.red .prog,body.red .steps i{background:var(--line-soft)}
/* red theme: every picture and painted band goes through the same strict-red filter */
body.red .film .th,body.red .nb,body.red .tl{isolation:isolate}
body.red .film .th svg,body.red .nb .sky,body.red .tl svg{filter:grayscale(1)}
body.red .film .th::after,body.red .nb::after,body.red .tl::after{content:"";position:absolute;inset:0;background:#ff0000;mix-blend-mode:multiply;pointer-events:none;z-index:3}
body.red .cl{stroke:var(--line)}body.red .ca{stroke:var(--draw-line)}body.red .co.sel{border-width:2px}
body.red .film .fr.out .q{background:transparent;border:1px dashed var(--fg);height:5px}
body.red .film .fr.out .th{border-style:dashed}
"""

def page(title, body, below='', red=False):
    return f"""<!doctype html><html lang="en"><head><meta charset="utf-8"><title>{title}</title>
<meta name="viewport" content="width=device-width,initial-scale=1">
<style>{BASE_CSS}
{EXT_CSS}</style></head><body{' class="red"' if red else ''}>
{body}
{below}
<button class="toggle-red" onclick="document.body.classList.toggle('red')">Red night theme</button>
<script>if(location.hash==='#red')document.body.classList.add('red')</script>
</body></html>"""

# ---------------- icons (24 grid, one stroke weight) ----------------
IC = {
 'plan':'<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>',
 'frame':'<path d="M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4"/><rect x="9" y="9" width="6" height="6" rx="1"/>',
 'sequence':'<path d="M5 6h14M5 12h14M5 18h9"/>',
 'monitor':'<path d="M3 12h4l2-6 4 12 2-6h6"/>',
 'review':'<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 16l5-5 4 4 3-3 6 6"/><circle cx="16" cy="9" r="1.5"/>',
 'equipment':'<path d="M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-10 0V8zM12 17v4"/>',
 'logs':'<path d="M6 3h9l4 4v14H6z"/><path d="M9 11h7M9 15h7M9 7h3"/>',
 'camera':'<rect x="3" y="7" width="14" height="10" rx="2"/><path d="M17 10l4-2v8l-4-2"/><circle cx="10" cy="12" r="2.5"/>',
 'guide':'<rect x="2.5" y="9" width="12" height="6" rx="1"/><rect x="14.5" y="8" width="6" height="8" rx="1.5"/><path d="M5 9V7M11 9V7"/>',
 'mount':'<rect x="8" y="3" width="8" height="7" rx="1.5"/><path d="M12 10v4M12 14l-6 7M12 14l6 7M12 14v7"/>',
 'focuser':'<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2.5"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3"/>',
 'wheel':'<circle cx="12" cy="12" r="9"/><circle cx="12" cy="7" r="2"/><circle cx="16.8" cy="13.5" r="2"/><circle cx="7.2" cy="13.5" r="2"/>',
 'rotator':'<path d="M20 12a8 8 0 1 1-3-6.2"/><path d="M17 2v4h4"/><path d="M12 8v4l3 2"/>',
 'optics':'<path d="M3 9l14-4 2 7-14 4z"/><path d="M17 5l3 10"/><path d="M8 15l-2 6M12 14l2 7"/>',
 'cover':'<path d="M5 18a7 7 0 0 1 14 0z"/><path d="M12 11V6"/>',
 'box':'<rect x="5" y="5" width="14" height="14" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/>',
 'polar':'<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5"/><path d="M12 1v5M12 18v5M1 12h5M18 12h5"/>',
 'autofocus':'<path d="M3 5c3 0 5 14 9 14s6-14 9-14"/><circle cx="12" cy="19" r="1.5"/>',
 'darks':'<rect x="4" y="6" width="13" height="13" rx="1.5"/><path d="M7 3h13v13"/>',
 'solve':'<circle cx="12" cy="12" r="8"/><path d="M12 8l1.2 2.6 2.8.3-2.1 1.9.6 2.8L12 14.2 9.5 15.6l.6-2.8L8 10.9l2.8-.3z"/>',
 'flip':'<path d="M5 9a7 7 0 0 1 13-2"/><path d="M19 15a7 7 0 0 1-13 2"/><path d="M18 3v4h-4M6 21v-4h4"/>',
 'cloud':'<path d="M7 18h10a4 4 0 0 0 0-8 6 6 0 0 0-11.5 1.5A3.3 3.3 0 0 0 7 18z"/>',
 'moon':'<path d="M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10z"/>',
 'dither':'<path d="M12 3v6M12 15v6M3 12h6M15 12h6"/><path d="M10 5l2-2 2 2M10 19l2 2 2-2M5 10l-2 2 2 2M19 10l2 2-2 2"/>',
 'park':'<path d="M4 11l8-7 8 7v9H4z"/><path d="M10 20v-6h4v6"/>',
 'target':'<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/>',
 'help':'<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7"/><circle cx="12" cy="17" r=".6"/>',
 'theme':'<circle cx="12" cy="12" r="8"/><path d="M12 4v16a8 8 0 0 0 0-16z" fill="currentColor"/>',
 'gear':'<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1L7 17M17 7l2.1-2.1"/>',
 'link':'<path d="M2 9a15 15 0 0 1 20 0M5 13a10 10 0 0 1 14 0M8.5 16.5a5 5 0 0 1 7 0"/><circle cx="12" cy="20" r="1"/>',
 'eye':'<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
 'hand':'<path d="M8 13V5a1.5 1.5 0 0 1 3 0v6M11 11V4a1.5 1.5 0 0 1 3 0v7M14 11V6a1.5 1.5 0 0 1 3 0v8c0 4-2.5 7-6 7-2.5 0-4-1.2-5.5-3.5L3.5 14a1.5 1.5 0 0 1 2.5-1.6L8 15"/>',
 'drive':'<rect x="3" y="7" width="18" height="10" rx="2"/><path d="M7 12h6"/><circle cx="17" cy="12" r="1"/>',
 'thermo':'<path d="M10 4a2 2 0 0 1 4 0v10a4 4 0 1 1-4 0z"/><path d="M12 9v7"/>',
 'chev':'<path d="M6 9l6 6 6-6"/>',
 'check':'<path d="M4 12l5 5L20 6"/>',
 'dot':'<circle cx="12" cy="12" r="5" fill="currentColor"/>',
 'alert':'<path d="M12 3l10 18H2z"/><path d="M12 10v5M12 18v.5"/>',
 'clock':'<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
 'dash':'<path d="M5 12h14"/>',
 'x':'<path d="M6 6l12 12M18 6L6 18"/>',
 'search':'<circle cx="11" cy="11" r="7"/><path d="M16 16l5 5"/>',
 'download':'<path d="M12 3v12M7 10l5 5 5-5M4 20h16"/>',
 'pause':'<path d="M8 5v14M16 5v14"/>',
 'star':'<path d="M12 3l2.6 5.6 6 .7-4.5 4.1 1.2 6L12 16.4 6.7 19.4l1.2-6L3.4 9.3l6-.7z"/>',
}
def ic(name, cls=''):
    return f'<svg class="i {cls}" viewBox="0 0 24 24" aria-hidden="true">{IC[name]}</svg>'

BADGE_GLYPH = {'ok':'check','run':'dot','need':'alert','warn':'alert','bad':'x','wait':'clock','off':'dash','':'dash'}
def badge(word, kind=''):
    g = BADGE_GLYPH.get(kind, 'dash')
    return f'<span class="badge {kind}">{ic(g)}{word}</span>'

def num(n):
    return f'<span class="num n{n}">{n}</span>'

FCOL = {'L':'var(--fL)','R':'var(--fR)','G':'var(--fG)','B':'var(--fB)','Ha':'var(--fHa)','O':'var(--fO)','S':'var(--fS)'}
FNAME = {'L':'L','R':'R','G':'G','B':'B','Ha':'Ha','O':'OIII','S':'SII'}
def fl(f):
    return f'<span class="fl" style="background:{FCOL[f]}">{FNAME[f]}</span>'

# ---------------- shell: rail, top bar, run bar, status ----------------
RAIL = [('plan','Plan'),('frame','Frame'),('sequence','Sequence'),('monitor','Monitor'),('review','Review'),('equipment','Equipment'),('logs','Logs')]
def rail(on, pip=None):
    out = []
    for k, w in RAIL:
        p = '<span class="pip"></span>' if pip == k else ''
        out.append(f'<a class="{"on" if k==on else ""}">{ic(k)}<span>{w}</span>{p}</a>')
    return '<nav class="rail">' + ''.join(out) + '</nav>'

def nightband(now_h, w=150):
    # 16:00 .. 07:00 local; twilight 17:20 sunset, 18:52 dark, 06:31 end of dark
    def x(h):
        h = h + 24 if h < 12 else h
        return (h - 16) / 15 * 100
    sky = (f'linear-gradient(90deg,#5b4a63 0,#3a3350 {x(17.3):.1f}%,#15142a {x(18.2):.1f}%,#05050c {x(18.87):.1f}%,'
           f'#05050c {x(6.52):.1f}%,#15142a {x(6.9):.1f}%,#3a3350 100%)')
    return (f'<span class="nb" title="Tonight 16:00 to 07:00"><span class="sky" style="background:{sky}"></span>'
            f'<span class="now" style="left:{x(now_h):.1f}%"></span></span>')

def topbar(now='18:31', now_h=18.52, right_extra='', rig_multi=False, rig='Askar V80', sub='ASI2600MM · AM5', clock_note='Dark 18:52 – 06:31 · Moon 97 %'):
    chev = ic('chev','s') if rig_multi else ''
    return f"""<header class="top2">
<span class="logo"><i></i>SkyCtl</span>
<span class="rig {'multi' if rig_multi else ''}" title="This rig: its optical setup and camera"><b style="display:flex;align-items:center;gap:4px">{rig}{chev}</b><span>{sub}</span></span>
<span class="clock"><b>{now}</b>{nightband(now_h)}<span>{clock_note}</span></span><span class="grow"></span>
{right_extra}
<span class="ico" title="Help">{ic('help')}</span><span class="ico" title="Theme">{ic('theme')}</span><span class="ico" title="Settings">{ic('gear')}</span>
</header>"""

def runbar(state, kind, line1, line2, buttons, prog=None):
    p = f'<div class="bar"><div class="prog"><i style="width:{prog}%"></i></div></div>' if prog is not None else '<span style="flex:1"></span>'
    return f"""<div class="runbar">{badge(state, kind)}<div class="what"><b>{line1}</b><span>{line2}</span></div>{p}{buttons}</div>"""

def statbar(msg, cls=''):
    return f'<div class="stat"><span class="{cls}">{msg}</span><span style="flex:1"></span><span>v0.31.0</span></div>'

def device(top, railon, ws, run, stat, pip=None):
    return f"""<div class="dev ipadl touch">{top}<div class="app">{rail(railon, pip)}<div class="wsp" style="grid-template-rows:1fr">{ws}</div></div>{run}{stat}</div>"""

# ---------------- pictures: synthetic mono frames ----------------
def picture(w, h, kind='california', seed=3, uid='p', nstars=None, cloud=0.0, zoom=1.0):
    r = random.Random(seed)
    area = w * h
    n = nstars or int(area / 520)
    defs = ''
    neb = ''
    if kind in ('california', 'rosette'):
        if kind == 'california':
            grad = (f'<radialGradient id="g{uid}" cx=".5" cy=".5" r=".5" gradientTransform="translate(.5 .5) rotate(-28) scale(1 .32) translate(-.5 -.5)">'
                    '<stop offset="0" stop-color="#eee"/><stop offset=".5" stop-color="#999"/><stop offset=".85" stop-color="#1a1a1a"/><stop offset="1" stop-color="#000"/></radialGradient>')
            shape = f'<rect x="{-w*.1}" y="{-h*.1}" width="{w*1.2}" height="{h*1.2}" fill="url(#g{uid})"/>'
        else:
            grad = (f'<radialGradient id="g{uid}" cx=".5" cy=".5" r=".5">'
                    '<stop offset="0" stop-color="#000"/><stop offset=".22" stop-color="#111"/><stop offset=".42" stop-color="#ddd"/><stop offset=".62" stop-color="#888"/><stop offset=".9" stop-color="#111"/><stop offset="1" stop-color="#000"/></radialGradient>')
            s = min(w, h) * 1.05
            shape = f'<rect x="{w/2-s/2}" y="{h/2-s/2}" width="{s}" height="{s}" fill="url(#g{uid})"/>'
        bf = 0.010 / zoom * (700 / max(w, 300)) ** .3
        defs += (f'<filter id="t{uid}" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="{bf:.4f}" numOctaves="5" seed="{seed}"/>'
                 '<feColorMatrix type="matrix" values="0 0 0 0 .8 0 0 0 0 .8 0 0 0 0 .8 2.1 .6 0 0 -1.05"/></filter>'
                 f'{grad}<mask id="m{uid}">{shape}</mask>')
        neb = f'<rect width="{w}" height="{h}" filter="url(#t{uid})" mask="url(#m{uid})"/>'
    stars = []
    for i in range(n):
        x, y = r.random() * w, r.random() * h
        m = r.random() ** 4
        rad = (0.45 + 2.4 * m) * (1 + .6 * cloud)
        op = (0.3 + 0.7 * m) * (1 - .55 * cloud)
        if m > .55:
            stars.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{rad*2.6:.1f}" fill="#fff" opacity="{.12*op:.2f}"/>')
        stars.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{rad:.2f}" fill="#fff" opacity="{op:.2f}"/>')
    fog = f'<rect width="{w}" height="{h}" fill="#9a9a9a" opacity="{cloud*.28:.2f}"/>' if cloud else ''
    return (f'<svg viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid slice"><defs>{defs}</defs>'
            f'<rect width="{w}" height="{h}" fill="#060606"/>{neb}{fog}{"".join(stars)}</svg>')

# ---------------- meters ----------------
def ring(val, frac, sub, size=96, col='var(--info)'):
    rr = size / 2 - 7; c = 2 * math.pi * rr; a = c * .75
    return f"""<svg width="{size}" height="{size}" viewBox="0 0 {size} {size}">
<g transform="rotate(135 {size/2} {size/2})"><circle cx="{size/2}" cy="{size/2}" r="{rr}" fill="none" style="stroke:var(--line-soft)" stroke-width="7" stroke-dasharray="{a:.1f} {c:.1f}" stroke-linecap="round"/>
<circle cx="{size/2}" cy="{size/2}" r="{rr}" fill="none" stroke="{col}" stroke-width="7" stroke-dasharray="{a*frac:.1f} {c:.1f}" stroke-linecap="round"/></g>
<text x="{size/2}" y="{size/2+2}" text-anchor="middle" fill="var(--fg)" font-size="{size*.19:.0f}" font-weight="800">{val}</text>
<text x="{size/2}" y="{size/2+size*.2:.0f}" text-anchor="middle" fill="var(--faint)" font-size="{size*.11:.0f}">{sub}</text></svg>"""

def wheelring(slots, cur, size=40):
    out = [f'<svg width="{size}" height="{size}" viewBox="-20 -20 40 40"><circle r="18.5" fill="none" stroke="var(--line)"/>']
    for i, f in enumerate(slots):
        a = -math.pi / 2 + i * 2 * math.pi / len(slots)
        x, y = 12.5 * math.cos(a), 12.5 * math.sin(a)
        on = f == cur
        out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{4.6 if on else 3.6}" fill="{FCOL[f]}" opacity="{1 if on else .55}" stroke="{"var(--fg)" if on else "none"}" stroke-width="1.2"/>')
    out.append('</svg>')
    return ''.join(out)

def dial(angle, size=36):
    a = math.radians(angle - 90)
    x, y = 13 * math.cos(a), 13 * math.sin(a)
    return (f'<svg width="{size}" height="{size}" viewBox="-18 -18 36 36"><circle r="16" fill="none" stroke="var(--line)"/>'
            '<path d="M0 -16v4M16 0h-4M0 16v-4M-16 0h4" stroke="var(--faint)"/>'
            f'<path d="M0 0L{x:.1f} {y:.1f}" stroke="var(--accent)" stroke-width="2" stroke-linecap="round"/><circle r="2" fill="var(--accent)"/></svg>')

def bullseye(pts, size=84, scale=1.0):
    h = size / 2
    out = [f'<svg width="{size}" height="{size}" viewBox="{-h} {-h} {size} {size}">']
    for rr in (h - 2, (h - 2) * .5):
        out.append(f'<circle r="{rr:.1f}" fill="none" stroke="var(--line)"/>')
    out.append(f'<path d="M{-h} 0H{h}M0 {-h}V{h}" stroke="var(--line-soft)"/>')
    for (x, y) in pts:
        out.append(f'<circle cx="{x*scale*(h-2)/2:.1f}" cy="{y*scale*(h-2)/2:.1f}" r="1.6" fill="var(--info)" opacity=".75"/>')
    out.append('</svg>')
    return ''.join(out)

def series(vals, w, h, lo, hi, cls_style, pad=4):
    n = len(vals)
    pts = []
    for i, v in enumerate(vals):
        x = pad + (w - 2 * pad) * i / max(n - 1, 1)
        y = h - pad - (h - 2 * pad) * (v - lo) / (hi - lo)
        pts.append(f'{x:.1f},{y:.1f}')
    return f'<polyline points="{" ".join(pts)}" fill="none" {cls_style}/>'

def walk(n, seed, sd=.35, k=.6):
    r = random.Random(seed); v = 0; out = []
    for i in range(n):
        v = v * k + r.gauss(0, sd); out.append(v)
    return out

# ---------------- telescope line drawings (side elevation, millimetres) ----------------
class Draw:
    def __init__(self): self.el = []; self.anch = {}; self.bb = [1e9, 1e9, -1e9, -1e9]
    def _bb(self, x0, y0, x1, y1):
        b = self.bb; b[0] = min(b[0], x0, x1); b[1] = min(b[1], y0, y1); b[2] = max(b[2], x0, x1); b[3] = max(b[3], y0, y1)
    def R(self, x0, y0, x1, y1, cls='dl', rx=0, part=None):
        self._bb(x0, y0, x1, y1)
        self.el.append(('rect', (x0, y0, x1, y1, rx), cls, part))
    def L(self, x0, y0, x1, y1, cls='dd', part=None):
        self.el.append(('line', (x0, y0, x1, y1), cls, part))
    def C(self, cx, cy, r, cls='dl', part=None):
        self._bb(cx - r, cy - r, cx + r, cy + r)
        self.el.append(('circle', (cx, cy, r), cls, part))
    def P(self, pts, cls='dl', part=None, close=True):
        for x, y in pts: self._bb(x, y, x, y)
        self.el.append(('poly', (pts, close), cls, part))
    def A(self, name, x, y): self.anch[name] = (x, y)
    def svg(self, ox, oy, s, sel=None):
        out = []
        for kind, g, cls, part in self.el:
            c = cls + (' sel' if (sel and part == sel and cls.startswith('dl')) else '')
            if kind == 'rect':
                x0, y0, x1, y1, rx = g
                out.append(f'<rect class="{c}" x="{ox+x0*s:.1f}" y="{oy+y0*s:.1f}" width="{(x1-x0)*s:.1f}" height="{(y1-y0)*s:.1f}" rx="{rx*s:.1f}"/>')
            elif kind == 'line':
                x0, y0, x1, y1 = g
                out.append(f'<line class="{c}" x1="{ox+x0*s:.1f}" y1="{oy+y0*s:.1f}" x2="{ox+x1*s:.1f}" y2="{oy+y1*s:.1f}"/>')
            elif kind == 'circle':
                cx, cy, r = g
                out.append(f'<circle class="{c}" cx="{ox+cx*s:.1f}" cy="{oy+cy*s:.1f}" r="{r*s:.1f}"/>')
            else:
                pts, close = g
                d = 'M' + ' L'.join(f'{ox+x*s:.1f} {oy+y*s:.1f}' for x, y in pts) + (' Z' if close else '')
                out.append(f'<path class="{c}" d="{d}"/>')
        return ''.join(out)
    def fit(self, W, H, pad=0):
        b = self.bb; w = b[2] - b[0]; h = b[3] - b[1]
        s = min((W - 2 * pad) / w, (H - 2 * pad) / h)
        ox = (W - w * s) / 2 - b[0] * s; oy = (H - h * s) / 2 - b[1] * s
        return ox, oy, s

def mount(d, xc, yt, legs=True):
    # ZWO AM5-like strain-wave head, side view: saddle, Dec unit seen end-on, RA unit tilted, base, tripod head
    d.R(xc - 62, yt, xc + 62, yt + 13, rx=2, part='mount')
    d.C(xc + 70, yt + 6.5, 6, part='mount')
    ang = math.radians(-38)
    def rot(x, y):
        cx, cy = xc, yt + 112
        return (cx + (x - cx) * math.cos(ang) - (y - cy) * math.sin(ang), cy + (x - cx) * math.sin(ang) + (y - cy) * math.cos(ang))
    bc = rot(xc, yt + 226)
    by = bc[1] - 6; bx = bc[0]
    d.R(bx - 66, by, bx + 66, by + 26, rx=4, part='mount')
    d.R(bx - 90, by + 26, bx + 90, by + 38, rx=2, part='mount')
    d.P([rot(xc - 46, yt + 112), rot(xc + 46, yt + 112), rot(xc + 46, yt + 232), rot(xc - 46, yt + 232)], part='mount')
    p1, p2 = rot(xc - 46, yt + 196), rot(xc + 46, yt + 196)
    d.L(p1[0], p1[1], p2[0], p2[1])
    d.R(xc - 50, yt + 13, xc + 50, yt + 118, rx=12, part='mount')
    d.C(xc, yt + 62, 33, cls='dd'); d.C(xc, yt + 62, 12, cls='dd')
    if legs:
        for x0, x1 in ((bx - 80, bx - 150), (bx, bx), (bx + 80, bx + 150)):
            d.L(x0, by + 38, x1, by + 120, cls='dl')
        d.L(bx - 160, by + 120, bx + 160, by + 120, cls='axis')
    d.A('mount', xc - 50, yt + 70)
    return by, bx

def eaf_train(d, x, r_draw=31, guide=None):
    """focuser drawtube end at x; returns x after camera. reducer, CAA, EFW, camera."""
    d.R(x, -36, x + 38, 36, rx=2, part='optics'); d.L(x + 6, -36, x + 6, 36)  # reducer
    x += 38
    d.R(x, -54, x + 30, 54, rx=3, part='rotator'); d.L(x + 15, -54, x + 15, 54); d.A('rotator', x + 15, -54)
    x += 30
    d.R(x, -118, x + 32, 46, rx=10, part='wheel'); d.L(x + 5, -110, x + 5, 38); d.C(x + 16, -88, 4, cls='dd'); d.A('wheel', x + 16, -118)
    x += 32
    d.R(x, -40, x + 18, 40, rx=2, part='camera')
    d.R(x + 18, -40, x + 86, 40, rx=7, part='camera')
    for k in range(8):
        d.L(x + 32 + k * 6, -30, x + 32 + k * 6, 30)
    d.R(x + 86, -30, x + 94, 30, rx=3, part='camera'); d.R(x + 94, -8, x + 101, 8, rx=1, part='camera')
    d.A('camera', x + 52, 40)
    return x + 101

def guidescope(d, x0, ybase, ring1, ring2):
    # 32 mm / 120 mm guide scope with its camera, on rings over a handle at ybase (top surface)
    ya = ybase - 44
    d.R(ring1 - 6, ybase - 28, ring1 + 6, ybase, part='guide'); d.R(ring2 - 6, ybase - 28, ring2 + 6, ybase, part='guide')
    d.R(x0 + 24, ya - 20, x0 + 170, ya + 20, rx=2, part='guide')
    d.R(x0, ya - 23, x0 + 26, ya + 23, rx=2, part='guide')
    d.R(x0 + 170, ya - 13, x0 + 190, ya + 13, rx=1, part='guide')
    d.R(x0 + 190, ya - 16, x0 + 232, ya + 16, rx=5, part='guide')
    for k in range(4): d.L(x0 + 204 + k * 6, ya - 10, x0 + 204 + k * 6, ya + 10)
    d.A('guide', x0 + 211, ya - 16)

def rig_refractor(cover=False):
    d = Draw()
    d.L(-30, 0, 760, 0, cls='axis')
    if cover: d.R(-12, -60, 0, 60, rx=2, part='cover')
    else: d.R(-12, -60, -2, 60, cls='dl ghost', rx=2, part='cover')
    d.A('cover', -7, 60)
    d.R(0, -57, 112, 57, rx=2, part='optics'); d.L(8, -57, 8, 57)
    d.R(112, -54, 130, 54, rx=2, part='optics')
    d.R(130, -50, 432, 50, part='optics'); d.A('optics', 160, -57)
    for x in (192, 332):
        d.R(x, -58, x + 22, 58, rx=2, part='optics')
    d.R(180, -72, 366, -58, rx=3, part='optics')
    d.R(160, 58, 382, 72, rx=1, part='optics')
    d.R(432, -41, 492, 41, rx=4, part='focuser'); d.L(462, -41, 462, 41)
    d.R(492, -31, 512, 31, rx=1, part='focuser')
    d.R(438, 46, 488, 96, rx=6, part='focuser'); d.C(463, 71, 9, cls='dd'); d.L(463, 41, 463, 46)
    d.A('focuser', 463, 96)
    end = eaf_train(d, 512)
    guidescope(d, 168, -72, 232, 330)
    by, bx = mount(d, 271, 72)
    d.R(bx + 100, by + 48, bx + 166, by + 80, rx=3, part='box'); d.L(bx + 88, by + 58, bx + 100, by + 58)
    d.A('box', bx + 133, by + 80)
    return d

def rig_sct():
    # Celestron C11: 280 mm aperture, tube 312 mm, 610 mm long; rear cell, visual back, then the same train
    d = Draw()
    d.L(-30, 0, 990, 0, cls='axis')
    d.R(-12, -162, -2, 162, cls='dl ghost', rx=3, part='cover'); d.A('cover', -7, 162)
    d.R(0, -160, 16, 160, rx=4, part='optics'); d.C(8, 0, 34, cls='dd')
    d.R(16, -156, 560, 156, part='optics'); d.A('optics', 120, -156)
    d.P([(560, -156), (604, -128), (604, 128), (560, 156)], part='optics')
    d.C(588, 112, 8, cls='dd')
    d.R(120, -172, 480, -156, rx=2, part='optics')
    d.R(110, 156, 500, 172, rx=1, part='optics')
    d.R(604, -48, 640, 48, rx=2, part='optics')
    d.R(640, -42, 696, 42, rx=4, part='focuser'); d.L(668, -42, 668, 42)
    d.R(646, 46, 696, 96, rx=6, part='focuser'); d.C(671, 71, 9, cls='dd'); d.A('focuser', 671, 96)
    eaf_train(d, 696)
    guidescope(d, 170, -172, 232, 340)
    by, bx = mount(d, 305, 172)
    d.R(bx + 100, by + 48, bx + 166, by + 80, rx=3, part='box'); d.L(bx + 88, by + 58, bx + 100, by + 58); d.A('box', bx + 133, by + 80)
    return d

def rig_mak():
    # SkyMax 150 Maksutov: 150 mm, tube about 180 mm, rear focus, visual back
    d = Draw()
    d.L(-30, 0, 760, 0, cls='axis')
    d.R(0, -94, 18, 94, rx=4, part='optics'); d.C(9, 0, 18, cls='dd')
    d.R(18, -90, 360, 90, part='optics')
    d.P([(360, -90), (392, -70), (392, 70), (360, 90)], part='optics')
    d.R(392, -30, 424, 30, rx=2, part='optics')
    d.R(424, -40, 478, 40, rx=4, part='focuser'); d.R(430, 44, 478, 92, rx=6, part='focuser')
    eaf_train(d, 478)
    d.R(90, -104, 300, -90, rx=2, part='optics')
    guidescope(d, 70, -104, 130, 230)
    d.R(80, 90, 320, 104, rx=1, part='optics')
    mount(d, 200, 104)
    return d

def rig_newton():
    # 200 mm f/4 Newtonian: tube 232 mm, 760 mm; focuser on the side near the front, train standing off it
    d = Draw()
    d.L(-30, 0, 800, 0, cls='axis')
    d.R(0, -116, 760, 116, rx=2, part='optics'); d.L(14, -116, 14, 116)
    d.R(760, -112, 782, 112, rx=3, part='optics'); d.C(790, -70, 5, cls='dd'); d.C(790, 70, 5, cls='dd')
    for x in (240, 520): d.R(x, -124, x + 24, 124, rx=2, part='optics')
    d.R(96, -152, 152, -116, rx=4, part='focuser'); d.R(104, -178, 144, -152, part='focuser')
    d.R(100, -214, 148, -178, rx=2, part='optics')
    d.R(94, -244, 154, -214, rx=3, part='rotator')
    d.R(64, -276, 160, -244, rx=10, part='wheel')
    d.R(84, -364, 164, -276, rx=7, part='camera')
    for k in range(8): d.L(92 + k * 9, -350, 92 + k * 9, -290)
    d.R(230, 124, 560, 138, rx=1, part='optics')
    d.R(400, -140, 540, -124, rx=2, part='optics')
    guidescope(d, 360, -140, 420, 510)
    mount(d, 395, 138)
    return d

RIGS = {'refractor': rig_refractor, 'sct': rig_sct, 'mak': rig_mak, 'newton': rig_newton}

def rig_svg(d, W, H, sel=None, pad=6, callouts=None, extra=''):
    ox, oy, s = d.fit(W, H, pad)
    body = d.svg(ox, oy, s, sel)
    lead = ''
    if callouts:
        for part, (bx, by) in callouts.items():
            if part not in d.anch: continue
            ax, ay = d.anch[part]; ax = ox + ax * s; ay = oy + ay * s
            c = 'sel' if part == sel else ''
            lead += f'<path class="cl {c}" d="M{bx:.1f} {by:.1f} L{ax:.1f} {ay:.1f}"/><circle class="ca {c}" cx="{ax:.1f}" cy="{ay:.1f}" r="3.2"/>'
    return f'<svg viewBox="0 0 {W} {H}" preserveAspectRatio="xMidYMid meet">{body}{lead}{extra}</svg>', (ox, oy, s)

def rig_thumb(kind, W=150, H=96):
    d = RIGS[kind]()
    svg, _ = rig_svg(d, W, H, pad=4)
    return svg

def img_data(path):
    ext = path.rsplit('.', 1)[1].lower()
    mime = 'image/jpeg' if ext in ('jpg', 'jpeg') else 'image/png'
    return f'data:{mime};base64,' + base64.b64encode(open(path, 'rb').read()).decode()
