# skyctl.drawing/1: a declarative telescope drawing (JSON) -> validated -> drawn in OUR line style.
# Mockup implementation of the schema in drawing-schema-v1.md (the product would do this in TypeScript,
# with the same limits, and the server would store the cleaned JSON per optical setup).
import json, math, re
from lib import Draw, mount
from look import PALETTE, FINISH, DETAILS

SCHEMA = 'skyctl.drawing/1'
SCHEMA2 = 'skyctl.drawing/2'
TYPES = ['refractor', 'sct', 'maksutov', 'newtonian', 'ritchey_chretien', 'other']
PARTS = ['dew_shield', 'lens_cell', 'corrector_cell', 'tube', 'rear_cell', 'focuser_body', 'helical_focuser',
         'drawtube', 'adapter', 'spacer', 'field_flattener', 'reducer', 'coma_corrector', 'visual_back', 'rotation_ring']
TRAIN = ['rotator', 'oag', 'filter_wheel', 'camera']
LIMITS = dict(max_bytes=8192, max_segments=16, max_side_segments=6, max_rings=3, len=(1, 1500), dia=(10, 600),
              total=(60, 3000), label=24, name=48)

TOP_KEYS = {'schema', 'name', 'type', 'optical_tube', 'side_focuser', 'focus_motor', 'mounting', 'guiding', 'train', 'style'}
PART_KEYS = {'part', 'length_mm', 'diameter_mm', 'diameter_back_mm', 'label', 'colour', 'finish', 'details'}
COLOURS = PALETTE + ['accent']

def _clean(s, n):
    s = re.sub(r'[\x00-\x1f\x7f<>{}\[\]`\\]', '', str(s)).strip()
    return s[:n]

def validate(text):
    """Returns (spec, errors). Errors are plain sentences a person can act on."""
    E = []
    if len(text.encode()) > LIMITS['max_bytes']:
        return None, [f'The answer is {len(text.encode())} bytes; a drawing is at most 8 KB. Paste only the JSON block.']
    t = text.strip()
    m = re.search(r'\{.*\}', t, re.S)
    if not m:
        return None, ['This is not a drawing: no JSON object found. Paste the part of the answer that starts with { and ends with }.']
    try:
        spec = json.loads(m.group(0))
    except json.JSONDecodeError as e:
        return None, [f'The JSON does not read: {e.msg} at line {e.lineno}, column {e.colno}. Ask the assistant to send the JSON again, with nothing else in the block.']
    if not isinstance(spec, dict):
        return None, ['The drawing must be one JSON object { ... }.']
    for k in spec:
        if k not in TOP_KEYS:
            E.append(f'"{_clean(k,30)}" is not part of a drawing; it was ignored. Known parts: {", ".join(sorted(TOP_KEYS))}.')
    v2 = spec.get('schema') == SCHEMA2
    if spec.get('schema') not in (SCHEMA, SCHEMA2):
        E.append(f'"schema" must be "{SCHEMA2}" (or "{SCHEMA}" without colours); this one says {json.dumps(spec.get("schema"))[:40]}.')
    st = spec.get('style')
    if st is not None:
        if not v2: E.append('"style" needs "schema": "skyctl.drawing/2".')
        elif not isinstance(st, dict) or st.get('accent', 'red') not in PALETTE or st.get('shading', 'soft') not in ('flat', 'soft'):
            E.append(f'"style": accent is one of {", ".join(PALETTE)}; shading is flat or soft.')
    if spec.get('type') not in TYPES:
        E.append(f'"type" must be one of {", ".join(TYPES)}.')
    def num(v, lo, hi, where):
        if not isinstance(v, (int, float)) or isinstance(v, bool) or not math.isfinite(v):
            E.append(f'{where}: a number of millimetres is needed.'); return None
        if v < lo or v > hi:
            E.append(f'{where}: {v:g} mm is outside {lo} to {hi} mm.'); return None
        return float(v)
    segs = spec.get('optical_tube')
    total = 0
    if not isinstance(segs, list) or not segs:
        E.append('"optical_tube" must list the tube\'s parts from the front to the back.')
        segs = []
    if len(segs) > LIMITS['max_segments']:
        E.append(f'"optical_tube" has {len(segs)} parts; at most {LIMITS["max_segments"]}.'); segs = segs[:LIMITS['max_segments']]
    for i, s in enumerate(segs, 1):
        w = f'Tube part {i}'
        if not isinstance(s, dict):
            E.append(f'{w}: must be an object.'); continue
        if s.get('part') not in PARTS:
            E.append(f'{w}: "{_clean(s.get("part"),30)}" is not a known part. Use one of: {", ".join(PARTS)}.')
        L = num(s.get('length_mm'), *LIMITS['len'], f'{w} ({_clean(s.get("part"),20)}) length')
        num(s.get('diameter_mm'), *LIMITS['dia'], f'{w} ({_clean(s.get("part"),20)}) diameter')
        if 'diameter_back_mm' in s:
            num(s['diameter_back_mm'], *LIMITS['dia'], f'{w} back diameter')
        for k in s:
            if k not in PART_KEYS: E.append(f'{w}: "{_clean(k,24)}" is not a field of a part; it was ignored.')
        if any(k in s for k in ('colour', 'finish', 'details')) and not v2:
            E.append(f'{w}: colours and finishes need "schema": "skyctl.drawing/2".')
        if 'colour' in s and s['colour'] not in COLOURS:
            E.append(f'{w}: colour {json.dumps(s["colour"])[:24]} is not in the palette. Use one of: {", ".join(COLOURS)} (no colour codes).')
        if 'finish' in s and s['finish'] not in FINISH:
            E.append(f'{w}: finish {json.dumps(s["finish"])[:24]} is not known. Use one of: {", ".join(FINISH)}.')
        if 'details' in s and (not isinstance(s['details'], list) or len(s['details']) > 4 or any(x not in DETAILS for x in s['details'])):
            E.append(f'{w}: details are up to 4 of: {", ".join(DETAILS)}.')
        total += L or 0
    if segs and not (LIMITS['total'][0] <= total <= LIMITS['total'][1]):
        E.append(f'The tube adds up to {total:g} mm; a drawing is {LIMITS["total"][0]} to {LIMITS["total"][1]} mm long.')
    g = spec.get('guiding', {'kind': 'none'})
    if not isinstance(g, dict) or g.get('kind') not in ('guide_scope', 'oag', 'none'):
        E.append('"guiding.kind" must be guide_scope, oag or none.')
    elif g['kind'] == 'guide_scope':
        gs = g.get('guide_scope', {})
        num(gs.get('aperture_mm'), 20, 120, 'Guide scope aperture'); num(gs.get('length_mm'), 80, 600, 'Guide scope length')
    tr = spec.get('train', ['rotator', 'filter_wheel', 'camera'])
    if not isinstance(tr, list) or any(x not in TRAIN for x in tr) or len(tr) > 6:
        E.append(f'"train" lists the devices behind the focuser, in order, from: {", ".join(TRAIN)}.')
    elif 'camera' in tr and tr[-1] != 'camera':
        E.append('"train": the camera is the last device.')
    elif g.get('kind') == 'oag' and 'oag' not in tr:
        E.append('Guiding is "oag", so "train" must include "oag" (usually before the filter wheel).')
    mt = spec.get('mounting', {})
    rings = mt.get('rings_at_mm', []) if isinstance(mt, dict) else []
    if len(rings) > LIMITS['max_rings']:
        E.append(f'At most {LIMITS["max_rings"]} rings.')
    for r in rings:
        num(r, 0, total or 3000, 'A ring position')
    fm = spec.get('focus_motor')
    if fm is not None:
        if fm.get('drive') not in ('knob', 'belt', 'direct'):
            E.append('"focus_motor.drive" must be knob, belt or direct.')
        num(fm.get('at_mm'), 0, total or 3000, 'Focus motor position')
    if 'name' in spec:
        spec['name'] = _clean(spec['name'], LIMITS['name'])
    for s in segs:
        if isinstance(s, dict) and 'label' in s:
            s['label'] = _clean(s['label'], LIMITS['label'])
    hard = [e for e in E if 'was ignored' not in e]
    return (spec if not hard else None), E

# ---------------- drawing ----------------
class TF(Draw):
    """A Draw that maps local (along, across) coordinates through tf before storing."""
    def __init__(self, base, tf): self.b = base; self.tf = tf
    def R(self, x0, y0, x1, y1, cls='dl', rx=0, part=None):
        a = self.tf(x0, y0); c = self.tf(x1, y1)
        self.b.R(min(a[0], c[0]), min(a[1], c[1]), max(a[0], c[0]), max(a[1], c[1]), cls, rx, part)
    def L(self, x0, y0, x1, y1, cls='dd', part=None):
        a = self.tf(x0, y0); c = self.tf(x1, y1); self.b.L(a[0], a[1], c[0], c[1], cls, part)
    def C(self, cx, cy, r, cls='dl', part=None):
        a = self.tf(cx, cy); self.b.C(a[0], a[1], r, cls, part)
    def P(self, pts, cls='dl', part=None, close=True):
        self.b.P([self.tf(x, y) for x, y in pts], cls, part, close)
    def A(self, name, x, y): self.b.A(name, *self.tf(x, y))

# device sizes are OURS (from the connected devices), never from the answer
def dev_rotator(d, x):
    d.R(x, -54, x + 30, 54, rx=3, part='rotator'); d.L(x + 15, -54, x + 15, 54); d.A('rotator', x + 15, -54); return x + 30
def dev_oag(d, x):
    d.R(x, -46, x + 20, 46, rx=3, part='guide')                       # OAG body (thin, wide)
    d.R(x + 4, -84, x + 16, -46, rx=1, part='guide')                  # prism stalk housing
    d.R(x - 4, -96, x + 24, -84, rx=2, part='guide')                  # guide camera adapter
    d.R(x - 6, -150, x + 26, -96, rx=5, part='guide')                 # guide camera, sticking out sideways
    for k in range(4): d.L(x - 2, -138 + k * 9, x + 22, -138 + k * 9)
    d.A('guide', x + 10, -150); return x + 20
def dev_wheel(d, x):
    d.R(x, -118, x + 32, 46, rx=10, part='wheel'); d.L(x + 5, -110, x + 5, 38); d.C(x + 16, -88, 4, cls='dd'); d.A('wheel', x + 16, -118); return x + 32
def dev_camera(d, x):
    d.R(x, -40, x + 18, 40, rx=2, part='camera'); d.R(x + 18, -40, x + 86, 40, rx=7, part='camera')
    for k in range(8): d.L(x + 32 + k * 6, -30, x + 32 + k * 6, 30)
    d.R(x + 86, -30, x + 94, 30, rx=3, part='camera'); d.R(x + 94, -8, x + 101, 8, rx=1, part='camera')
    d.A('camera', x + 52, 40); return x + 101
DEV = {'rotator': dev_rotator, 'oag': dev_oag, 'filter_wheel': dev_wheel, 'camera': dev_camera}

PART_OF = {'focuser_body': 'focuser', 'helical_focuser': 'focuser', 'drawtube': 'focuser'}

def draw_segments(d, segs, x0=0.0):
    x = x0; spans = {}
    for s in segs:
        L = s['length_mm']; r0 = s['diameter_mm'] / 2; r1 = s.get('diameter_back_mm', s['diameter_mm']) / 2
        part = PART_OF.get(s['part'], 'optics')
        if abs(r0 - r1) < .5:
            d.R(x, -r0, x + L, r0, rx=2 if s['part'] not in ('tube',) else 0, part=part)
        else:
            d.P([(x, -r0), (x + L, -r1), (x + L, r1), (x, r0)], part=part)
        if s['part'] == 'dew_shield': d.L(x + 6, -r0, x + 6, r0)
        if s['part'] == 'helical_focuser':
            for k in range(1, 6): d.L(x + k * L / 6, -r0, x + k * L / 6, r0)
        if s['part'] in ('corrector_cell', 'lens_cell') and len(spans) == 0: d.C(x + L / 2, 0, min(r0 * .25, 30), cls='dd')
        spans.setdefault(s['part'], []).append((x, x + L, max(r0, r1)))
        x += L
    return x, spans

def render(spec, mount_x=None):
    d = Draw(); segs = spec['optical_tube']
    d.L(-30, 0, sum(s['length_mm'] for s in segs) + 360, 0, cls='axis')
    end, spans = draw_segments(d, segs)
    rmax = max(s['diameter_mm'] for s in segs) / 2
    tube = spans.get('tube', [(0, end, rmax)])[0]
    if spec.get('side_focuser'):
        d.A('optics', tube[0] + (tube[1] - tube[0]) * .8, tube[2])
    else:
        d.A('optics', tube[0] + (tube[1] - tube[0]) * .2, -tube[2])
    if spec['optical_tube'][0]['part'] != 'dew_shield' or True:
        d.R(-12, -rmax - 2, -2, rmax + 2, cls='dl ghost', rx=2, part='cover'); d.A('cover', -7, rmax + 2)
    train = spec.get('train', ['rotator', 'filter_wheel', 'camera'])
    sf = spec.get('side_focuser')
    if sf:
        at = sf['at_mm']; tr = tube[2]
        t = TF(d, lambda u, v: (at + v, -tr - u))
        u, _ = draw_segments(t, sf['parts'])
        for k in train: u = DEV[k](t, u)
        d.A('focuser', at, -tr - sf['parts'][0]['length_mm'] / 2)
    else:
        x = end
        for k in train: x = DEV[k](d, x)
    fm = spec.get('focus_motor')
    if fm:
        a = fm['at_mm']
        if sf:
            t = TF(d, lambda u, v: (sf['at_mm'] + v, -tube[2] - u))
            t.R(a - 25, 30, a + 25, 78, rx=6, part='focuser'); t.C(a, 54, 9, cls='dd'); t.A('focuser', a, 78)
        else:
            rr = max((sp[2] for k, v in spans.items() for sp in v if sp[0] <= a <= sp[1]), default=rmax)
            yb = rr + 4
            if fm.get('drive') == 'belt':
                d.R(a - 22, rr + 6, a + 22, rr + 18, rx=2, part='focuser')           # bracket
                d.R(a - 26, rr + 18, a + 26, rr + 64, rx=6, part='focuser')          # motor
                d.P([(a - 14, rr), (a - 6, rr + 22), (a + 6, rr + 22), (a + 14, rr)], cls='dd', close=False)  # belt
                d.C(a, rr + 41, 9, cls='dd'); d.A('focuser', a, rr + 64)
            else:
                d.R(a - 25, yb, a + 25, yb + 50, rx=6, part='focuser'); d.C(a, yb + 25, 9, cls='dd'); d.A('focuser', a, yb + 50)
    mt = spec.get('mounting', {})
    rw = mt.get('ring_width_mm', 20)
    for r in mt.get('rings_at_mm', []):
        rr = max((sp[2] for k, v in spans.items() for sp in v if sp[0] <= r <= sp[1]), default=rmax)
        d.R(r - rw / 2, -rr - 7, r + rw / 2, rr + 7, rx=2, part='optics')
    top = -rmax - 7
    rings = mt.get('rings_at_mm', [])
    if mt.get('handle') and rings:
        d.R(min(rings) - 12, top - 14, max(rings) + 12, top, rx=3, part='optics'); top -= 14
    dv = mt.get('dovetail')
    bot = rmax + 7
    if dv:
        d.R(dv['from_mm'], bot, dv['to_mm'], bot + (14 if dv.get('kind') != 'losmandy' else 18), rx=1, part='optics')
        bot += 14 if dv.get('kind') != 'losmandy' else 18
    g = spec.get('guiding', {})
    if g.get('kind') == 'guide_scope':
        gs = g['guide_scope']; ga = gs['aperture_mm'] / 2 + 4; gl = gs['length_mm']
        cx = (min(rings) + max(rings)) / 2 if rings else end * .45
        x0 = cx - gl / 2; ya = top - 30 - ga
        for rx_ in (x0 + gl * .3, x0 + gl * .75):
            d.R(rx_ - 6, ya + ga - 4, rx_ + 6, top, part='guide')
        d.R(x0 + 22, ya - ga, x0 + gl, ya + ga, rx=2, part='guide'); d.R(x0, ya - ga - 3, x0 + 24, ya + ga + 3, rx=2, part='guide')
        d.R(x0 + gl, ya - 13, x0 + gl + 18, ya + 13, part='guide'); d.R(x0 + gl + 18, ya - 16, x0 + gl + 60, ya + 16, rx=5, part='guide')
        d.A('guide', x0 + gl + 39, ya - 16)
    mx = mount_x if mount_x is not None else ((dv['from_mm'] + dv['to_mm']) / 2 if dv else end * .45)
    by, bx = mount(d, mx, bot)
    d.R(bx + 100, by + 48, bx + 166, by + 80, rx=3, part='box'); d.L(bx + 88, by + 58, bx + 100, by + 58); d.A('box', bx + 133, by + 80)
    return d

# ---------------- built-in drawings expressed in the same schema ----------------
SCT_OAG = {"schema": SCHEMA, "name": "Celestron C11 + 0.7x reducer, OAG", "type": "sct",
  "optical_tube": [{"part": "corrector_cell", "length_mm": 16, "diameter_mm": 320},
                   {"part": "tube", "length_mm": 544, "diameter_mm": 312},
                   {"part": "rear_cell", "length_mm": 44, "diameter_mm": 312, "diameter_back_mm": 256},
                   {"part": "reducer", "length_mm": 36, "diameter_mm": 96},
                   {"part": "focuser_body", "length_mm": 56, "diameter_mm": 84}],
  "focus_motor": {"at_mm": 670, "side": "below", "drive": "direct"},
  "mounting": {"rings_at_mm": [], "handle": False, "dovetail": {"from_mm": 110, "to_mm": 500, "kind": "losmandy"}},
  "guiding": {"kind": "oag"}, "train": ["rotator", "oag", "filter_wheel", "camera"]}

NEWTON = {"schema": SCHEMA, "name": "200 mm f/4 Newtonian + coma corrector", "type": "newtonian",
  "optical_tube": [{"part": "tube", "length_mm": 760, "diameter_mm": 232},
                   {"part": "rear_cell", "length_mm": 22, "diameter_mm": 224}],
  "side_focuser": {"at_mm": 124, "parts": [{"part": "focuser_body", "length_mm": 36, "diameter_mm": 70},
                                           {"part": "drawtube", "length_mm": 26, "diameter_mm": 56},
                                           {"part": "coma_corrector", "length_mm": 44, "diameter_mm": 64}]},
  "focus_motor": {"at_mm": 18, "side": "below", "drive": "knob"},
  "mounting": {"rings_at_mm": [250, 520], "ring_width_mm": 24, "handle": True, "dovetail": {"from_mm": 220, "to_mm": 560, "kind": "losmandy"}},
  "guiding": {"kind": "guide_scope", "guide_scope": {"aperture_mm": 50, "length_mm": 190, "on": "handle"}},
  "train": ["rotator", "filter_wheel", "camera"]}

REDCAT_TEXT = open(__file__.replace('spec_draw.py', 'redcat71-gen1.json')).read()

BROKEN_TEXT = '''Sure! Here is the drawing for your RedCat 71:
```json
{
  "schema": "skyctl.drawing/2",
  "name": "RedCat 71 <b>WIFD</b>",
  "type": "refractor",
  "colour": "red",
  "optical_tube": [
    {"part": "dew_shield", "length_mm": 110, "diameter_mm": 98, "colour": "#ff2200"},
    {"part": "lens hood", "length_mm": 20, "diameter_mm": 96},
    {"part": "tube", "length_mm": 170, "diameter_mm": 1200},
    {"part": "helical_focuser", "length_mm": 55, "diameter_mm": 94}
  ],
  "focus_motor": {"at_mm": 330, "side": "below", "drive": "gear"},
  "guiding": {"kind": "oag"},
  "train": ["filter_wheel", "camera"]
}
```'''
