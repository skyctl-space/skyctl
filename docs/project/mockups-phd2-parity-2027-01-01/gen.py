# PHD2 parity mockups M1 to M4 (issue #1445, plan docs/project/phd2-parity-plan-2027-01-01.md section 10). Static, not product code.
# Reuses the approved language: the Guiding Assistant pages' helpers (../deep-sky/guiding-assistant/gen.py, up to its page calls),
# which load the planning and sequencer helpers and ../deep-sky/visual/lib.py. Run: python3 gen.py
# Every site, object position, time and number here is invented.
import os, math, random
HERE = os.path.dirname(os.path.abspath(__file__))
DS = os.path.join(HERE, '..', 'deep-sky')
GA = os.path.join(DS, 'guiding-assistant', 'gen.py')
os.environ['SKYCTL_DS'] = DS
src = open(GA).read().split('\np05()\n')[0]
G = {'__file__': os.path.join(HERE, 'gen.py'), '__name__': 'galib'}
exec(compile(src, GA, 'exec'), G)
S = G['S']; lib = G['lib']
ic, badge, num = lib.ic, lib.badge, lib.num
field, inp, sw, stat, runbar, insp_card, frames = S['field'], S['inp'], S['sw'], S['stat'], S['runbar'], S['insp_card'], G['frames']
device, topbar, eq_bg = G['device'], G['topbar'], G['eq_bg']

lib.EXT_CSS += r"""
/* ---- 2027-01-01 PHD2 parity mockups: layouts of existing parts only ---- */
.fh{display:flex;justify-content:space-between;gap:6px;min-width:0}.fh>span:first-child{white-space:nowrap}
.p2{font-size:12px;color:var(--faint);font-weight:400;white-space:nowrap}
.axis{border:1px solid var(--line-soft);border-radius:8px;padding:8px;display:flex;flex-direction:column;gap:6px;background:var(--surface)}
.axis .ah{display:flex;align-items:baseline;gap:8px}.axis .ah b{font-size:13.5px}.axis .ah .sp{flex:1}
.pick{display:flex;align-items:center;gap:8px;min-height:var(--ctl);padding:0 10px;border:1px solid var(--control-line);border-radius:8px;background:var(--bg);font-size:13px;cursor:pointer}
.pick b{font-weight:600}.pick .sp{flex:1}.pick svg{width:14px;height:14px}
.algos{position:absolute;z-index:8;background:#1d1917;border:1px solid var(--line);border-radius:10px;box-shadow:0 10px 28px rgba(0,0,0,.6);padding:6px;display:flex;flex-direction:column;gap:4px;width:344px}
body.red .algos{background:var(--surface)}
.algos .ar{display:grid;grid-template-columns:1fr auto;gap:1px 8px;padding:6px 9px;border:1px solid var(--line-soft);border-radius:8px;background:var(--bg);font-size:13px;cursor:pointer}
.algos .ar.sel{border-color:var(--accent);background:#211814}
body.red .algos .ar.sel{background:var(--raised)}
.algos .ar small{grid-column:1/3;color:var(--faint);font-size:12px}
.algos .ar .p2{text-align:right}
.auto{display:inline-flex;align-items:center;gap:6px}.auto .tag{border:1px solid var(--info);color:var(--info);border-radius:99px;padding:0 6px;font-size:11px;font-weight:700;letter-spacing:.04em;text-transform:uppercase}
body.red .auto .tag{border-color:var(--fg);color:var(--fg)}
a.lk{color:var(--link);text-decoration:underline;font-size:12px;cursor:pointer}
body.red a.lk{color:var(--fg)}
.cal{display:flex;flex-direction:column;gap:3px;border-top:1px solid var(--line-soft);padding-top:6px}
.cal .l1{display:flex;gap:8px;align-items:baseline;font-size:13px}.cal .l1 .sp{flex:1}
.adv-line{display:grid;grid-template-columns:16px 1fr;gap:1px 6px;align-items:start;font-size:13px;color:var(--fg)}
.adv-line .tri{color:var(--warn);font-size:12px;line-height:18px}
body.red .adv-line .tri{color:var(--fg)}
.adv-line small{grid-column:2;color:var(--faint);font-size:12px}
.advice{border:1.5px solid var(--warn);border-radius:9px;padding:8px 10px;display:flex;flex-direction:column;gap:6px;background:var(--bg)}
body.red .advice{border-color:var(--fg)}
.advice h4{margin:0;font-size:13.5px;display:flex;gap:8px;align-items:baseline}
.advice p{margin:0;font-size:12.5px;color:var(--muted)}
.advice p b{color:var(--fg)}
.alist{width:100%;border-collapse:collapse;font-size:12.5px}
.alist th,.alist td{border-bottom:1px solid var(--line-soft);padding:6px 8px;text-align:left;vertical-align:top}
.alist th{color:var(--faint);font-weight:600;font-size:11.5px;text-transform:uppercase;letter-spacing:.03em}
.alist td{color:var(--muted)}.alist td:first-child{color:var(--fg);width:27%}.alist td:nth-child(2){width:29%}.alist td:nth-child(3){width:25%}.alist td .p2{white-space:normal}
.alist .tri{color:var(--warn)}body.red .alist .tri{color:var(--fg)}
.alist td b{color:var(--fg)}
.alist tr.g td{color:var(--fg);font-weight:700;background:var(--surface);font-size:12px;letter-spacing:.03em;text-transform:uppercase}
.pat{display:grid;grid-template-columns:repeat(3,1fr);gap:6px}
.pat .po{border:1px solid var(--control-line);border-radius:8px;background:var(--bg);padding:6px;display:flex;flex-direction:column;gap:3px;align-items:center;font-size:13px;cursor:pointer}
.pat .po.on{border:2px solid var(--accent);padding:5px}
.pat .po svg{width:74px;height:56px}
.pat .po .p2{font-size:12px}
.sub{position:absolute;border:2px solid var(--ok);z-index:3}
.pic .ov{z-index:5}
body.red .sub{border-color:var(--fg)}
"""

NAV = [('index.html', 'Index'), ('01-corrections.html', 'M1. Corrections'), ('02-calibration-alerts.html', 'M2. Calibration advice'),
       ('03-dither-pattern.html', 'M3. Dither pattern'), ('04-subframes.html', 'M4. Subframes'), ('05-phone.html', 'Phone')]
G['NAV'] = NAV
write = G['write']; shots = G['shots']

def p2(name):
    return f'<span class="p2">PHD2: {name}</span>'

def fld(label, v, phd=None, lock=False):
    """A field whose PHD2 name (only when it differs from ours) sits small at the right of the label."""
    side = f'<span class="p2">PHD2: {phd}</span>' if phd else ''
    return f'<div class="field"><span class="fh"><span>{label}</span>{side}</span>' + inp(v, lock=lock) + '</div>'

def caret():
    return ic('chev')

RB_READY = runbar('Ready', 'ok', 'Ready: 2 targets, 18:55 to 06:20', '1 Heart and Soul, 6 panels, then 2 Rosette Nebula',
                  '<button class="pri">Start the night</button><button class="stopm">Stop motion</button>')
RB_RUN = runbar('Running', 'run', '1 Heart and Soul P2 &#183; Ha 14 of 30', 'Ends 06:20 &#183; next: P3 at 21:39',
                '<button>Pause</button><button>More</button><button class="stopm">Stop motion</button>', prog=38)

# ================================================================ M1 the Corrections block
ALGOS = [
    ('hys', 'Smoothed', 'Hysteresis', 'A share of the error, blended with the last correction. PHD2&#39;s choice for RA.'),
    ('rs', 'Resist a change of side', 'Resist Switch', 'Corrects only when the star keeps going one way; a big jump switches at once. PHD2&#39;s choice for Dec.'),
    ('lp2', 'Follow the trend', 'LowPass2', 'The trend of the last 10 frames, not each frame. Short exposures, a steady mount.'),
    ('lp', 'Follow the trend, older', 'LowPass', 'The middle of the last 11 frames plus their slope. For PHD2 users who had it.'),
    ('zf', 'Filter out the seeing', 'Z-Filter', 'A smooth filter over the frames the seeing lasts. Short exposures in poor seeing.'),
]
AN = {k: (n, p) for k, n, p, _ in ALGOS}

def params(axis, algo, own=None):
    """The chosen algorithm's parameters only, PHD2's names small, PHD2's ranges in the reason line."""
    if algo == 'hys':
        return ('<div class="r2">' + fld('Aggressiveness', '70 %') + fld('Last one kept', '10 %') + '</div>'
                '<div class="why">0 to 200 % of the error; 0 to 99 % of the last correction kept in the next. PHD2&#39;s defaults: 70 %, 10 %. ' + p2('Aggressiveness, Hysteresis') + '</div>')
    if algo == 'rs':
        return ('<div class="r2" style="align-items:end">' + fld('Aggressiveness', '100 %') + sw('Switch at once on a big jump', True) + '</div>'
                '<div class="why">1 to 100 %. A big jump is 3 times the min move. ' + p2('Fast switch for large deflections') + '</div>')
    if algo == 'lp2':
        return ('<div class="r2">' + fld('Aggressiveness', '80 %') + '<span></span></div>'
                '<div class="why">0 to 100 %. A jump over 4 times the min move is corrected at once and starts the trend again. PHD2&#39;s default: 80 %.</div>')
    if algo == 'lp':
        return ('<div class="r2">' + fld('Weight of the slope', '5.0', 'Slope Weight') + '<span></span></div>'
                '<div class="why">0 to 20. Never more than the error itself. PHD2&#39;s default: 5.0.</div>')
    return ('<div class="r2">' + fld('Seeing lasts (frames)', '2.0', 'Exposure Factor') + '<span></span></div>'
            '<div class="why">1 to 20 frames; at 2 s a frame, 2.0 smooths over about 4 s. Changing it starts the filter again. PHD2&#39;s default: 2.0.</div>')

def axis_block(axis, algo, pick_open=False, dis=None):
    n, p = AN[algo]
    hl = ' style="border-color:var(--accent)"' if pick_open else ''
    pick = (f'<div class="pick"{hl}><b>{n}</b><span class="sp"></span>{p2(p)}{caret()}</div>')
    if dis:
        pick = f'<div class="pick" style="border-style:dashed;color:var(--disabled-fg)"><b>{n}</b><span class="sp"></span>{p2(p)}{caret()}</div><div class="why" data-why>{dis}</div>'
        return f'<div class="axis new"><div class="ah"><b>{axis}</b><span class="why">how it corrects</span><span class="sp"></span></div>{pick}</div>'
    return f'<div class="axis new"><div class="ah"><b>{axis}</b><span class="why">how it corrects</span><span class="sp"></span></div>{pick}{params(axis, algo)}</div>'

def algo_menu(axis, sel, top, left=14):
    rows = ''.join(f'<div class="ar{" sel" if k == sel else ""}"><b>{n}</b>{p2(p)}<small>{d}</small></div>' for k, n, p, d in ALGOS
                   if not (axis == 'RA' and k == 'rs'))
    return f'<div class="algos new" style="top:{top}px;left:{left}px"><div class="why" style="padding:2px 4px">How the guider turns the star&#39;s error into a {axis} pulse</div>{rows}</div>'

def minmove(axis, auto=True, val='0.28'):
    if auto:
        v = f'<span class="auto"><span class="tag">Auto</span>{val} px</span>'
    else:
        v = f'{val} px'
    return f'<div class="field new">Min move {axis}' + inp(v) + '</div>'

def corrections(dec='Both ways', auto=True, comp=True):
    decseg = '<div class="seg full">' + ''.join(f'<button class="{"on" if o == dec else ""}">{o}</button>' for o in ['Both ways', 'North only', 'South only', 'Off']) + '</div>'
    why_dec = {'Both ways': 'The guider pulls north and south; each turn of the Dec gears costs the backlash.',
               'North only': 'The guider only ever pulls north, so the Dec gears never turn round.',
               'Off': 'Dec is not corrected.'}[dec]
    mm = ('<div class="r2">' + minmove('RA', auto) + minmove('Dec', auto, '0.28' if auto else '0.35') + '</div>')
    if auto:
        mmwhy = ('<div class="why new">Auto follows the guide camera&#39;s scale, 1.20&Prime;/px here: it changes by itself with the optics or the binning. '
                 'Type a number to use your own. ' + p2('Minimum Move, smart default') + '</div>')
    else:
        mmwhy = ('<div class="why new">RA follows the scale (Auto, 1.20&Prime;/px). Dec is your own 0.35 px from the Guiding Assistant: it stays when the optics change. '
                 '<a class="lk">Back to Auto (0.28 px)</a></div>')
    return ('<div class="field" style="margin-top:4px">Corrections <span class="why" style="display:inline">for this guide camera on the AM5</span></div>'
            + '<div class="field"><span class="fh"><span>Dec guiding</span><span class="p2">PHD2: Dec guide mode</span></span>' + decseg + '</div>'
            + f'<div class="why">{why_dec}</div>'
            + '<div class="r2" style="align-items:end">' + field('Backlash compensation', '240 ms' if comp and dec == 'Both ways' else 'Off', lock=(dec != 'Both ways'))
            + sw('Adjust as it guides', comp and dec == 'Both ways', dis=(dec != 'Both ways')) + '</div>'
            + mm + mmwhy)

def guide_head():
    graph = ('<div class="plot" style="height:62px"><svg viewBox="0 0 330 62" preserveAspectRatio="none"><line x1="0" x2="330" y1="31" y2="31" stroke="var(--line-soft)"/>'
             + lib.series([math.sin(i / 7) * .4 + random.Random(i).gauss(0, .25) for i in range(70)], 330, 62, -2, 2, 'stroke="var(--info)" stroke-width="1.4"')
             + lib.series([.2 + random.Random(i + 99).gauss(0, .22) for i in range(70)], 330, 62, -2, 2, 'stroke="var(--warn)" stroke-width="1.4" stroke-dasharray="4 2"')
             + '</svg></div>')
    return ('<div class="ihead">' + ic('guide') + '<b>Guider</b><span class="why">ASI462MM on the guide scope &#183; 1.20&Prime;/px</span></div>'
            + graph + '<div class="big"><b>0.58&Prime;</b><span>RMS &#183; RA 0.41 &#183; Dec 0.40</span></div>')

ADV_SUM = 'RA smoothed 70 % &#183; Dec resists a change of side 100 % &#183; pulses up to 2.5 s &#183; full frame &#183; exposure 2 s &#183; gain 100'

def cal_line(alert=None):
    l = ('<div class="cal"><div class="l1"><span class="why" style="font-weight:700;text-transform:uppercase;letter-spacing:.03em">Calibration</span>'
         '<span>22:58, west of the pier</span><span class="sp"></span><button class="ghost" style="min-height:30px">Calibrate again</button></div>')
    if alert:
        l += f'<div class="adv-line new"><span class="tri">&#9650;</span><span>{alert[0]}</span><small>{alert[1]}</small></div>'
    return l + '</div>'

def insp_m1(dec='Both ways', auto=True, comp=True):
    body = (guide_head() + corrections(dec, auto, comp)
            + '<div class="ihead" style="margin-top:2px">' + badge('Measured', 'ok') + '<span class="why">Assistant 21:55: seeing 0.61&Prime;, backlash 0.24 s</span></div>'
            + cal_line()
            + '<div class="btnrow"><button>Guiding Assistant&#8230;</button><button class="ghost">Stop guiding</button></div>'
            + f'<details class="adv new"><summary>Advanced <span>{ADV_SUM}</span></summary></details>')
    return insp_card(body, 'Guide camera')

def adv_open(ra='hys', dec='rs', sub_dis=None, dec_dis=None, part='axes'):
    if part == 'axes':
        inner = axis_block('RA', ra) + axis_block('Dec', dec, dis=dec_dis) + '<div class="why">Below: the longest pulses, the largest move, subframes, exposure.</div>'
    else:
        sub = sw('Read only a box around the star', False, dis=bool(sub_dis), new=True)
        subwhy = (f'<div class="why new" data-why>{sub_dis}</div>' if sub_dis else
                  '<div class="why new">Faster frames and less USB traffic; the whole frame is read at the start, after a lost star and once a minute for the picture. ' + p2('Use Subframes') + '</div>')
        inner = ('<div class="why">Above: how RA and Dec correct.</div>'
                 + '<div class="r2 new">' + fld('Longest RA pulse', '2500 ms') + fld('Longest Dec pulse', '2500 ms') + '</div>'
                 + '<div class="why new">50 to 8000 ms, as PHD2. Over Bluetooth the computer cuts each pulse at 400 ms; a line says so when it happens 5 times in a row. ' + p2('Max RA duration, Max Dec duration') + '</div>'
                 + '<div class="r2">' + field('Largest move a frame (px)', '10') + '<span></span></div>'
                 + '<div class="why">Ours, not PHD2&#39;s: a frame that says the star jumped further is not acted on (never act on one measurement).</div>'
                 + sub + subwhy
                 + '<div class="r3">' + field('Exposure', '2 s') + field('Gain', '100') + field('Binning', '1') + '</div>')
    return ('<details class="adv" open><summary>Advanced <span>how each axis corrects, the longest pulses, the camera</span></summary>'
            '<div style="display:flex;flex-direction:column;gap:8px;margin-top:6px">' + inner + '</div></details>')

def insp_m1_adv(ra='hys', dec='rs', sub_dis=None, dec_dis=None, dec_mode='Both ways', part='axes'):
    body = ('<div class="ihead">' + ic('guide') + '<b>Guider</b><span class="why">scrolled to Advanced</span></div>'
            + f'<div class="why">Dec guiding: {dec_mode} &#183; min move RA Auto 0.28 px, Dec Auto 0.28 px</div>'
            + adv_open(ra, dec, sub_dis, dec_dis, part))
    return insp_card(body, 'Guide camera')

def eq_dev(insp, overlay='', kind='ipadl'):
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px;position:relative">{eq_bg()}<div class="col">{insp}</div>{overlay}</div>'
    return device('equipment', '', ws, RB_READY, stat(), kind=kind, top=topbar('21:58', 21.97))

def p01():
    d1 = eq_dev(insp_m1())
    d2 = eq_dev(insp_m1_adv())
    d3 = eq_dev(insp_m1_adv(), overlay=algo_menu('Dec', 'rs', 300, 770))
    d4 = eq_dev(insp_m1_adv(part='rest'))
    d5 = eq_dev(insp_m1_adv('zf', 'lp2'))
    d6 = eq_dev(insp_m1_adv('hys', 'rs', dec_dis='Greyed: Dec guiding is Off, so Dec sends no pulse. Dec guiding, above.', dec_mode='Off'))
    d7 = eq_dev(insp_m1('North only', auto=False, comp=False))
    d8 = eq_dev(insp_m1_adv(part='rest', sub_dis='Greyed: the guider follows several stars (Advanced &gt; Several stars), and that needs the whole frame.'))
    notes = """<h2>M1. The Corrections block, PHD2's settings in our words</h2>
<p>The guide camera Inspector in Equipment (approved 2026-12-23, <a href="../deep-sky/guiding-assistant/06-guide-settings.html">guiding-assistant/06</a>; built as <code>deepsky/devices/GuideCorrections.tsx</code>). The default view keeps its size: Dec guiding, backlash compensation, the two min moves. What PHD2 puts in its algorithm panes goes in <b>Advanced</b>, one box per axis.</p>
<ol><li><b>Default view.</b> The old <i>Aggressiveness</i> field leaves the default view: in PHD2 it belongs to an algorithm (Z-Filter and LowPass have none), and RA and Dec now differ (70 % and 100 %). Its place goes to the min moves, which now say <b>Auto</b>.</li>
<li><b>Advanced, per axis.</b> <i>Algorithm</i> (our name, PHD2's small at the right) and only that algorithm's parameters, with PHD2's ranges and defaults said once in the reason line; the longest RA and Dec pulse; our 10 px guard; the subframes switch; exposure, gain, binning.</li>
<li><b>The algorithm list</b> (a pop-over of rows, one line each on what it does). RA offers four (PHD2 offers Resist Switch for Dec only).</li>
<li><b>Further down</b>: the longest RA and Dec pulse (PHD2's 50 to 8000 ms; our Bluetooth cut at 400 ms said once), our 10 px guard (D2), the subframes switch, exposure, gain, binning.</li>
<li><b>Other algorithms</b>: RA on <i>Filter out the seeing</i> (one parameter), Dec on <i>Follow the trend</i>.</li>
<li><b>Dec guiding Off</b>: the Dec box is greyed with its reason, never hidden.</li>
<li><b>An own min move</b>: after the Guiding Assistant, Dec says 0.35 px without the Auto tag; <i>Back to Auto</i> undoes it. North only greys the compensation (unchanged).</li>
<li><b>Subframes greyed</b> with the reason (multistar needs the whole frame, as in PHD2).</li></ol>
<p>The full list of words and what each replaces is in the README.</p>"""
    write('01-corrections.html', 'M1. Corrections: algorithm per axis, min move Auto, longest pulses, subframes', frames(
        ('1. Default view: Dec guiding, backlash, the two min moves on Auto. Aggressiveness moves into Advanced.', d1),
        ('2. Advanced, how each axis corrects: one box per axis, PHD2&#39;s names small.', d2),
        ('3. The Dec algorithm list opened: five rows, each said in one line.', d3),
        ('4. Advanced, further down: longest pulses, our 10 px guard, subframes, exposure.', d4),
        ('5. RA on Filter out the seeing, Dec on Follow the trend: only their own parameters.', d5),
        ('6. Dec guiding Off: the Dec box is greyed with its reason.', d6),
        ('7. North only, Dec min move set by the Assistant (own value, Back to Auto).', d7),
        ('8. Subframes greyed with the reason: several stars need the whole frame.', d8)), notes, 8)

# ================================================================ M2 calibration advice
ALERTS = [
    ('steps', 'Few steps in RA (3): the rates are rough',
     'RA moved its 25 px in 3 steps; 4 or more give a steady rate. Guiding works.',
     'Calibrate again. If it happens again, the mount&#39;s guide speed is faster than the computer thinks: check it in the mount&#39;s settings.',
     'Fewer than 4 RA steps, or 1 to 3 Dec steps', 'after a calibration'),
    ('square', 'Axes 14&deg; from square',
     'RA and Dec should move the star at right angles. 14&deg; off usually means Dec backlash, or the star moved during the Dec steps. Guiding works, less well.',
     'Calibrate again. If it stays, measure the Dec backlash with the Guiding Assistant.',
     'More than 12.5&deg; from perpendicular (over 25&deg; stays a refusal)', 'after a calibration'),
    ('ratio', 'RA rate off by 24 % for this declination',
     'At Dec +32&deg; RA should move the star at 0.85 of the Dec rate; it moved at 0.64. Usually the declination was wrong, or RA and Dec guide at different speeds.',
     'Check that the mount says where it points (Monitor shows Dec +32&deg;), then Calibrate again.',
     'Dec known, within 60&deg;: |cos(dec) &minus; RA rate &times; speed ratio / Dec rate| over 0.20', 'after a calibration'),
    ('changed', 'Dec rate 27 % away from the last calibration',
     'Same guide camera, same angle, yet Dec moves the star at a different rate. A changed guide speed, a slipping clutch or Dec backlash.',
     'Check the guide speed and the Dec clutch, then Calibrate again.',
     'Against the last calibration at this scale and an angle within 5&deg;: more than 20 %', 'after a calibration'),
    ('speed', 'The guide speed changed since the calibration (0.5&times; to 0.9&times;)',
     'The pulses would be the wrong length: corrections too big by 80 %.',
     'Calibrate again, or set the guide speed back to 0.5&times; in the mount.',
     'Guide speed more than 5 % off the calibration&#39;s', 'when guiding starts'),
    ('high', 'Calibrated at Dec +68&deg;: calibrate again nearer the equator',
     'So far from the equator RA barely moves the star, so its rate is rough, and it is not scaled for other targets.',
     'Before the night: Go to a star within 20&deg; of the equator and Calibrate there.',
     'Calibration made above 60&deg; of Dec', 'when guiding starts'),
]

def guide_card_monitor(alert=None, dither=None, menu_pop=''):
    pts = [(random.Random(i).gauss(0, .45), random.Random(i + 99).gauss(0, .5)) for i in range(70)]
    gp = ('<div class="plot" style="height:74px"><svg viewBox="0 0 338 74">' + '<path d="M0 37H338" stroke="var(--line-soft)"/>'
          + lib.series(lib.walk(120, 5, .22, .7), 338, 74, -2, 2, 'stroke="var(--info)" stroke-width="1.4"')
          + lib.series(lib.walk(120, 6, .25, .72), 338, 74, -2, 2, 'stroke="var(--warn)" stroke-width="1.4" stroke-dasharray="4 2"')
          + '<text x="4" y="11" fill="var(--faint)" font-size="10">&#177;2&Prime; &#183; last 10 min</text></svg></div>')
    cal = ''
    if alert:
        cal = (f'<div class="adv-line new"><span class="tri">&#9650;</span><span>{alert} <a class="lk">What to do</a></span>'
               '<small>Calibration 22:58, west. Guiding works; this is advice.</small></div>')
    dl = f'<div class="why new">{dither}</div>' if dither else ''
    return (f'<section class="card" style="position:relative"><header><h3>Guiding</h3>{badge("Guiding", "run")}<span class="menu">&#8943;</span></header><div class="bd">{gp}'
            f'<div class="meter-row">{lib.bullseye(pts, 64)}<div><div class="big"><b>0.62&Prime;</b><span>RMS</span></div><div class="why">RA 0.41 &#183; Dec 0.47 &#183; 2 s &#183; star SNR 38</div></div></div>'
            f'{cal}<div class="btnrow fill"><button>Pause guiding</button><button>Dither now</button></div>{dl}</div>{menu_pop}</section>')

def monitor(right_cards, st, run=RB_RUN, pic_chip=None, pic=None, pic_over=''):
    pic = pic or lib.picture(738, 560, 'stars', seed=12, uid='m2', nstars=240)
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    top_chips = pic_chip or (chip(num(1) + '<b>Heart and Soul P2</b>', 'acc') + chip('Ha 14 of 30 &#183; 300 s'))
    pc = (f'<section class="card grow"><header><h3>Live view</h3><div class="seg"><button class="on">Follows the run</button><button>Focus assist</button></div><span class="menu">&#8943;</span></header>'
          f'<div class="pic">{pic}{pic_over}<div class="ov" style="left:10px;top:10px">{top_chips}</div>'
          f'<div class="ov" style="left:10px;bottom:10px">{chip(ic("guide","s") + "0.62&Prime;")}{chip(ic("flip","s") + "Flip 01:12")}</div></div></section>')
    ws = f'<div class="ws" style="grid-template-columns:1fr 360px"><div class="col">{pc}</div><div class="col">{right_cards}</div></div>'
    return device('monitor', '', ws, run, st, top=topbar('23:14', 23.23))

def sky_card():
    return ('<section class="card grow"><header><h3>Sky and focus</h3><span class="menu">&#8943;</span></header><div class="bd">'
            '<div class="plot" style="height:80px"><svg viewBox="0 0 338 80">' + lib.series([2.2 + .08 * math.sin(i / 9) + random.Random(i).gauss(0, .04) for i in range(90)], 338, 80, 1.6, 3.2, 'stroke="var(--ok)" stroke-width="1.6"') + '</svg></div>'
            '<div class="legend"><span><i style="border-color:var(--ok)"></i>HFR</span></div><div class="why">Since 19:00 &#183; HFR 2.2 px &#183; no frame left out</div></div></section>')

def tonight_card():
    return ('<section class="card"><header><h3>Tonight</h3><span class="why" style="margin-right:8px">23:14</span></header><div class="bd">'
            '<dl class="kv"><dt>Next</dt><dd>P3 at 21:39 &#183; flip at 01:12</dd><dt>Then</dt><dd>' + num(2) + ' Rosette at 03:10</dd></dl></div></section>')

KV = {'square': '<dl class="kv" style="grid-template-columns:100px 1fr"><dt>RA</dt><dd>7.9 px/s, 9 steps</dd><dt>Dec</dt><dd>7.4 px/s, 8 steps</dd><dt>Angle</dt><dd>RA 102&deg;, Dec 14&deg; from square</dd></dl>',
      'ratio': '<dl class="kv" style="grid-template-columns:100px 1fr"><dt>RA</dt><dd>4.9 px/s, 12 steps</dd><dt>Dec</dt><dd>7.6 px/s, 8 steps</dd><dt>At</dt><dd>Dec +32&deg; (RA expected 6.5 px/s)</dd></dl>'}

def insp_m2(which='square'):
    a = [x for x in ALERTS if x[0] == which][0]
    body = (guide_head()
            + '<div class="cal"><div class="l1"><span class="why" style="font-weight:700;text-transform:uppercase;letter-spacing:.03em">Calibration</span>'
              '<span>22:58, west of the pier</span><span class="sp"></span></div>'
            + '' + KV[which] + '</div>'
            + f'<div class="advice new"><h4>&#9650; {a[1]}</h4><p>{a[2]}</p><p><b>What to do:</b> {a[3]}</p>'
              '<div class="btnrow"><button>Calibrate again</button><span class="sp"></span><button class="ghost">Keep it</button></div>'
              f'<div class="why">Advice, as PHD2 gives it: guiding goes on. {p2("calibration sanity check")}</div></div>'
            + corrections()
            + f'<details class="adv"><summary>Advanced <span>{ADV_SUM}</span></summary></details>')
    return insp_card(body, 'Guide camera')

def board_alerts():
    rows = ''.join(f'<tr><td><span class="tri">&#9650;</span> <b>{t}</b></td><td>{m}</td><td>{d}</td><td>{w}<br><span class="p2">{c}</span></td></tr>' for k, t, m, d, c, w in ALERTS)
    ref = ('<tr class="g"><td colspan="4">Refusals stay ours (the calibration is not saved; a Bad line, as today)</td></tr>'
           '<tr><td><span style="color:var(--bad)">&#9670;</span> <b>Calibration refused: the star did not come back</b></td><td>No return, axes more than 25&deg; from square, too little movement, too noisy, star lost.</td><td>The line names the cause and the fix (unchanged).</td><td>during a calibration</td></tr>')
    return ('<div class="boardw"><h2 style="margin:0;font-size:16px">Calibration advice: the six lines, word for word</h2>'
            '<p class="why" style="margin:0">A triangle and an amber line (Warn), never a colour alone; the status bar says the first line once; the guide log&#39;s header keeps it as <i>Last Cal Issue</i>. Numbers are examples.</p>'
            '<table class="alist"><tr><th>The line</th><th>What it means</th><th>What to do</th><th>When &#183; PHD2&#39;s check</th></tr>'
            f'<tr class="g"><td colspan="4">Advice, as in PHD2 (guiding goes on)</td></tr>{rows}{ref}</table></div>')

def p02():
    st = stat('&#9650; Calibration: axes 14&deg; from square. Guiding works; calibrate again when you can.', 'warn')
    d1 = monitor(tonight_card() + guide_card_monitor('Axes 14&deg; from square.') + sky_card(), st)
    d2 = eq_dev(insp_m2('square'))
    d3 = eq_dev(insp_m2('ratio'))
    d4 = monitor(tonight_card() + guide_card_monitor('Guide speed changed since the calibration.') + sky_card(),
                 stat('&#9650; Guide speed 0.9&times; but calibrated at 0.5&times;: calibrate again, or set it back.', 'warn'))
    b = board_alerts()
    notes = """<h2>M2. Calibration advice, worded as advice</h2>
<p>PHD2's sanity checks, ported (plan stage 3), said as advice with what to do. <b>They never refuse</b>: guiding goes on. Our refusals stay as they are (the last rows of the board).</p>
<ul><li><b>Monitor, Guiding card</b>: one line under the numbers, a triangle, the short sentence and <i>What to do</i>, which opens the Inspector in Equipment at the advice. The status bar says it once (a warning notice: Warn tone).</li>
<li><b>Equipment, guide camera Inspector</b>: the calibration's numbers and the advice box: what it means, what to do, <i>Calibrate again</i>, <i>Guiding Assistant&#8230;</i>, <i>Keep it</i> (closes the box; the line stays until the next calibration).</li>
<li><b>The guide-speed and high-Dec checks</b> run when guiding starts (frame 4); the others after a calibration.</li>
<li>No nagging: a line is said once in the status bar, then only where the calibration is shown; a session start raises nothing for an old calibration (owner rule).</li></ul>"""
    write('02-calibration-alerts.html', 'M2. Calibration advice: the line, the box, the six checks', frames(
        ('1. Monitor: one advice line in the Guiding card; the status bar says it once.', d1),
        ('2. Equipment: the advice box in the guide camera Inspector, with what to do.', d2),
        ('3. The same box for an RA rate that does not fit the declination.', d3),
        ('4. At the start of guiding: the guide speed changed since the calibration.', d4),
        ('5. The six lines and the refusals that stay, word for word.', f'<div class="dev board" style="width:1180px">{b}</div>')), notes, 5)

# ================================================================ M3 dither pattern
def pat_svg(kind):
    r = random.Random(4)
    if kind == 'walk':
        pts = [(0, 0)]; x = y = 0
        for _ in range(10):
            a = r.uniform(0, 2 * math.pi); x = max(-1, min(1, x + .55 * math.cos(a))); y = max(-1, min(1, y + .55 * math.sin(a))); pts.append((x, y))
    elif kind == 'random':
        pts = [(r.uniform(-1, 1), r.uniform(-1, 1)) for _ in range(11)]
    else:
        pts = [(0, 0), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1), (2, -1), (2, 0), (2, 1), (2, 2)]
        pts = [(px / 2, py / 2) for px, py in pts]
    P = lambda p: (37 + p[0] * 26, 28 - p[1] * 20)
    path = 'M' + ' L'.join(f'{P(p)[0]:.1f} {P(p)[1]:.1f}' for p in pts)
    dots = ''.join(f'<circle cx="{P(p)[0]:.1f}" cy="{P(p)[1]:.1f}" r="2" fill="var(--info)"/>' for p in pts)
    line = f'<path d="{path}" fill="none" stroke="var(--faint)" stroke-dasharray="{"2 2" if kind == "random" else "0"}"/>' if kind != 'random' else ''
    return f'<svg viewBox="0 0 74 56"><rect x="1" y="1" width="72" height="54" rx="4" fill="none" stroke="var(--line-soft)"/>{line}{dots}<circle cx="37" cy="28" r="3" fill="none" stroke="var(--fg)"/></svg>'

def pattern_choice(on='walk'):
    opts = [('walk', 'Walk', 'ours, the default'), ('random', 'Random', 'PHD2: Random'), ('spiral', 'Spiral', 'PHD2: Spiral')]
    po = ''.join(f'<div class="po{" on" if k == on else ""}">{pat_svg(k)}<b>{n}</b><span class="p2">{s}</span></div>' for k, n, s in opts)
    why = {'walk': 'Walk: each dither a short step from the last, never far from the start, in the same order every night (seeded). Frames of a target land on different pixels.',
           'random': 'Random: anywhere in the circle each time, as PHD2 does by default; the draws are logged so a night can be replayed.',
           'spiral': 'Spiral: a square spiral out from the start, one step at a time, starting again when guiding starts; kept inside the guide frame.'}[on]
    return f'<div class="field new">Dither pattern</div><div class="pat new">{po}</div><div class="why new">{why}</div>'

def insp_allnight_m3(on='walk', ra_only=False, ra_dis=None):
    base = ('<div class="ihead"><b>All night</b><span class="why">scrolled to Advanced</span></div>'
            '<div class="why">Guide with the ASI462MM &#183; dither every 3 frames &#183; autofocus every 60 min and at 1 &deg;C &#183; re-centre every 30 min &#183; clouds: hold and alert &#183; flip 5 min after</div>')
    rao = sw('RA only', ra_only, dis=bool(ra_dis), new=True)
    rwhy = f'<div class="why new" data-why>{ra_dis}</div>' if ra_dis else '<div class="why new">Dithers move RA and Dec. RA only leaves Dec alone (a one-way Dec keeps pulling its way). ' + p2('RA only') + '</div>'
    ab = ('<div style="display:flex;flex-direction:column;gap:8px;margin-top:6px">'
          + f'<div class="r2">{field("Dither distance (&Prime;)", "10")}{field("Settle (s)", "5")}</div>'
          + pattern_choice(on) + rao + rwhy
          + f'<div class="r2">{sw("Centre again after the flip", True)}{field("Settle after the flip (s)", "10")}</div>'
          + '</div>')
    s = 'dither 10&Prime;, settle 5 s, ' + {'walk': 'walk', 'random': 'random', 'spiral': 'spiral'}[on] + ' &#183; centre after the flip &#183; 1 try'
    return base + f'<details class="adv" open><summary>Advanced <span>{s}</span></summary>{ab}</details>'

def seq_dev(insp):
    night = S['night_doc']('all', warn=False)
    ws = f'<div class="ws" style="grid-template-columns:1fr 372px"><div class="col">{night}</div><div class="col">{insp_card(insp)}</div></div>'
    return S['device']('ipadl', 'sequence', S['seq_toolbar'](0), ws, S['RB_READY'], stat())

def p03():
    d1 = seq_dev(insp_allnight_m3('walk'))
    d2 = seq_dev(insp_allnight_m3('spiral', True, 'On and greyed: Dec guiding is Off (Equipment &gt; Guide camera), so a dither cannot move Dec.'))
    d3 = monitor(tonight_card() + guide_card_monitor(dither='Dither 10&Prime; by the plan&#39;s walk &#183; 14 done, all settled') + sky_card(), stat())
    notes = """<h2>M3. The dither pattern: Walk (ours, the default), Random and Spiral (PHD2's)</h2>
<p>Owner decision D8: the seeded walk of ADR 0077 stays the default; PHD2's two patterns become choices. The choice is a rule of the night, so it sits with the dither distance and settle in <b>Night &gt; All night &gt; Advanced</b> (the approved place for dither settings, <a href="../deep-sky/sequencer/06-all-night.html">sequencer/06</a>).</p>
<ul><li><b>Three tiles with a small picture each</b> (the offsets of ten dithers, the same picture in every language), the name, and PHD2's name small. One sentence under them says the chosen one.</li>
<li><b>RA only</b>: PHD2's switch. With Dec guiding Off it is on and greyed, with the reason and the place to change it. With North only or South only, Dec still dithers (PHD2 guides Dec both ways until the settle ends); the switch stays free.</li>
<li><b>Dither now</b> (Monitor &gt; Guiding) uses the plan's pattern and distance when a plan is loaded, the walk otherwise; its line says which.</li></ul>"""
    write('03-dither-pattern.html', 'M3. Dither pattern: Walk, Random, Spiral; RA only', frames(
        ('1. Night &gt; All night &gt; Advanced: the pattern, Walk chosen (the default).', d1),
        ('2. Spiral chosen; Dec guiding is Off, so RA only is on and greyed with its reason.', d2),
        ('3. Monitor: Dither now says which pattern it follows.', d3)), notes, 3)

# ================================================================ M4 subframes
def guide_pic(box=True, lost=False):
    pic = lib.picture(738, 560, 'stars', seed=33, uid='g4', nstars=260)
    over = ''
    if box and not lost:
        over = ('<div class="sub new" style="left:286px;top:260px;width:70px;height:70px;box-shadow:0 0 0 9999px rgba(8,6,6,.62)"></div>'
                '<div style="position:absolute;left:304px;top:278px;width:34px;height:34px;border:2px solid var(--ok);z-index:4"></div>')
    elif lost:
        over = '<div style="position:absolute;left:286px;top:260px;width:70px;height:70px;border:2px dashed var(--warn);z-index:3"></div>'
    return pic, over

def p04():
    chip = lambda h, c='': f'<span class="chip {c}">{h}</span>'
    pic, over = guide_pic()
    c1 = chip('Guide camera &#183; ASI462MM &#183; 2 s') + chip('Reading a box of 70 px around the star', 'new') + chip('Whole frame 0:41 ago')
    gc = guide_card_monitor()
    d1 = monitor(tonight_card() + gc + sky_card(), stat(), pic_chip=c1, pic=pic, pic_over=over)
    pic2, over2 = guide_pic(lost=True)
    c2 = chip('Guide camera &#183; ASI462MM &#183; 2 s') + chip('&#9650; Star lost: reading the whole frame', 'warn')
    d2 = monitor(tonight_card() + guide_card_monitor() + sky_card(), stat('&#9650; Guide star lost: reading the whole frame to find it again.', 'warn'), pic_chip=c2, pic=pic2, pic_over=over2)
    notes = """<h2>M4. What the picture shows when only a box is read</h2>
<p>With <i>Read only a box around the star</i> on (M1, Advanced), the guide camera reads a box about 70 px wide (PHD2's rule: twice the 15 px search region and a margin, fitted to what the camera can read). The Live view of the guide camera would otherwise become a tiny square.</p>
<ul><li><b>The last whole frame stays</b>, dimmed; the box is drawn on it and is live. A chip says <i>Reading a box of 70 px around the star</i> and how old the whole frame is.</li>
<li><b>The whole frame is read again</b> once a minute (every 30 frames at 2 s; N is the owner's choice), at the start, for a calibration, after a dither that leaves the box, and at once when the star is lost (frame 2: the box dashed, a Warn chip and the status line).</li>
<li>Nothing changes in the Guiding card: the graph and the numbers do not depend on it.</li></ul>"""
    write('04-subframes.html', 'M4. Subframes: the box on the last whole frame', frames(
        ('1. The guide camera reads a box: the last whole frame dimmed, the box live.', d1),
        ('2. The star is lost: the whole frame is read at once.', d2)), notes, 2)

# ================================================================ phone (status only)
def phone(dest, screen, statline, rb=''):
    tabs = [('Glance', 'monitor'), ('Live', 'camera'), ('Run', 'sequence'), ('Alerts', 'alert'), ('More', 'chev')]
    pb = ''.join(f'<a class="{"on" if n == dest else ""}">{ic(i)}<span>{n}</span></a>' for n, i in tabs)
    tb = ('<header class="top2" style="height:48px"><span class="logo"><i></i></span><span class="rig"><b>Askar V80</b><span>23:14 &#183; Moon 12 %</span></span><span class="grow"></span>'
          f'<span class="ico">{ic("help")}</span><span class="ico">{ic("gear")}</span></header>')
    return (f'<div class="dev phone touch" style="display:inline-grid;vertical-align:top;margin-right:18px">{tb}<div class="pscreen">{screen}</div>{rb}'
            f'<footer class="stat"><span>{statline}</span></footer><nav class="pbar" style="grid-template-columns:repeat(5,1fr)">{pb}</nav></div>')

def p05():
    card = S['card']
    rbc = runbar('Running', 'run', 'Heart and Soul P2 &#183; Ha 14/30', 'next: P3 21:39', '<button>Pause</button><button class="stopm">Stop motion</button>')
    al = (card('Alerts', '<div class="adv-line new"><span class="tri">&#9650;</span><span><b>Calibration: axes 14&deg; from square</b></span>'
               '<small>23:02 &#183; Guiding works; this is advice. Calibrate again when you can: Equipment &gt; Guide camera, on an iPad or a laptop.</small></div>'
               '<div class="adv-line"><span class="tri" style="color:var(--info)">&#9679;</span><span>Meridian flip at 01:12</span><small>22:40 &#183; planned</small></div>', menu=False))
    p1 = phone('Alerts', al, '&#9650; Calibration: axes 14&deg; from square', rbc)
    gl = (card('Guiding', '<div class="big"><b>0.62&Prime;</b><span>RMS &#183; RA 0.41 &#183; Dec 0.47</span></div>'
               '<div class="adv-line new"><span class="tri">&#9650;</span><span>Axes 14&deg; from square</span><small>advice, guiding works</small></div>'
               '<div class="why new">Dither 10&Prime;, walk &#183; 14 done &#183; RA smoothed, Dec resists a change of side &#183; min move Auto</div>'
               '<div class="why">Read only. Guiding is set on an iPad or a laptop.</div>', menu=False))
    p2_ = phone('Glance', gl, 'Nothing else needs you.', rbc)
    notes = """<h2>The phone: status only</h2>
<p>The deep-sky phone edits nothing (owner, 2026-12-17). These screens only <b>say</b> what M1 to M3 set: the calibration advice in Alerts (the same words as the status bar) and on Glance's guiding card, the dither pattern and the algorithms in one read-only line. No algorithm, min move or pattern control is on the phone.</p>"""
    body = '<div style="padding:10px 22px">' + p1 + p2_ + '</div>'
    write('05-phone.html', 'Phone: the advice and the settings said, read only', body, notes, 2)

def p_index():
    cards = ''.join(f'<a class="cardlink" href="{f}"><b>{n}</b><span>{f}</span></a>' for f, n in NAV[1:])
    body = ('<div class="boardw"><h1 style="font-size:20px;margin:0">Star guider, PHD2 parity: mockups M1 to M4 (2027-01-01, for approval)</h1>'
            '<p style="color:var(--muted);margin:0">iPad landscape 1180 x 820 (the size the UI pull requests compare at) and the phone (status only). '
            'Night and red themes. The site, the night, every number and every time are invented. A dashed ember outline (button at the foot) marks what is new. README.md lists every choice and every word.</p>'
            f'<div class="map-index" style="grid-template-columns:repeat(3,1fr)">{cards}</div></div>')
    open(os.path.join(HERE, 'index.html'), 'w').write(S['_page']('PHD2 parity mockups', body, ''))

p01(); p02(); p03(); p04(); p05(); p_index()
open(os.path.join(HERE, 'shots.txt'), 'w').write('\n'.join(f'{n} {k}' for n, k in shots) + '\n')
print('written', len(shots), 'pages')
