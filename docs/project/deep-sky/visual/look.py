# skyctl.drawing/2: the same declarative parts as /1, plus a LOOK from fixed lists (colour from a small palette,
# finish, a few details, soft shading). OUR renderer turns them into shapes; the red theme maps every colour to
# red-on-black (CSS variables below), so nothing from the answer can put green or blue on a night screen.
import math
from lib import Draw

PALETTE = ['black', 'white', 'grey', 'silver', 'red', 'orange', 'gold', 'blue', 'green', 'carbon']
FINISH = ['anodised', 'matte', 'gloss', 'knurled', 'grooved', 'painted', 'carbon']
DETAILS = ['gear_teeth', 'engraved_scale', 'dew_strap', 'bevel', 'holes', 'logo', 'fins', 'clamp_knob']

LOOK_CSS = r"""
:root{--pal-black:#1b1b1e;--pal-white:#d8d5cf;--pal-grey:#6e7075;--pal-silver:#a7abb1;--pal-red:#c8381f;--pal-orange:#de6a2c;
  --pal-gold:#b8923e;--pal-blue:#2d5591;--pal-green:#2f7a4f;--pal-carbon:#232325;--hl:#ffffff;--edge:rgba(0,0,0,.55);--etch:rgba(255,255,255,.16)}
body.red{--pal-black:#0a0000;--pal-white:#2e0000;--pal-grey:#1c0000;--pal-silver:#260000;--pal-red:#9a0000;--pal-orange:#9a0000;
  --pal-gold:#3c0000;--pal-blue:#140000;--pal-green:#140000;--pal-carbon:#0c0000;--hl:#ff0000;--edge:#ff0000;--etch:rgba(255,0,0,.35)}
.lk-edge{fill:none;stroke:var(--edge);stroke-width:1;vector-effect:non-scaling-stroke}
body.red .lk-edge{stroke-width:.8;stroke-opacity:.7}
.dl.lk-black{fill:var(--pal-black);stroke:var(--edge)}.dl.lk-white{fill:var(--pal-white);stroke:var(--edge)}.dl.lk-grey{fill:var(--pal-grey);stroke:var(--edge)}.dl.lk-silver{fill:var(--pal-silver);stroke:var(--edge)}.dl.lk-red{fill:var(--pal-red);stroke:var(--edge)}.dl.lk-orange{fill:var(--pal-orange);stroke:var(--edge)}.dl.lk-gold{fill:var(--pal-gold);stroke:var(--edge)}.dl.lk-blue{fill:var(--pal-blue);stroke:var(--edge)}.dl.lk-green{fill:var(--pal-green);stroke:var(--edge)}.dl.lk-carbon{fill:var(--pal-carbon);stroke:var(--edge)}
.dl.lkfill{fill:var(--pal-black);stroke:var(--edge)}.dl.lkacc{fill:var(--pal-red);stroke:var(--edge)}
.lk-sel{fill:none;stroke:var(--accent);stroke-width:2.2;vector-effect:non-scaling-stroke}
"""

class LDraw(Draw):
    def __init__(self, uid='lk', shading='soft'):
        super().__init__(); self.uid = uid; self.shading = shading
    def LR(self, x0, y0, x1, y1, colour='black', finish='matte', details=(), rx=0, part=None, vertical=False):
        self._bb(x0, y0, x1, y1)
        self.el.append(('lrect', (x0, y0, x1, y1, rx, colour, finish, tuple(details), vertical), 'dl', part))
    def svg(self, ox, oy, s, sel=None):
        u = self.uid
        defs = (f'<defs><linearGradient id="cy{u}" x1="0" y1="0" x2="0" y2="1">'
                '<stop offset="0" stop-color="#000" stop-opacity=".45"/><stop offset=".22" style="stop-color:var(--hl)" stop-opacity=".22"/>'
                '<stop offset=".38" style="stop-color:var(--hl)" stop-opacity=".05"/><stop offset=".7" stop-color="#000" stop-opacity=".12"/>'
                '<stop offset="1" stop-color="#000" stop-opacity=".55"/></linearGradient>'
                f'<linearGradient id="cx{u}" x1="0" y1="0" x2="1" y2="0">'
                '<stop offset="0" stop-color="#000" stop-opacity=".45"/><stop offset=".25" style="stop-color:var(--hl)" stop-opacity=".2"/>'
                '<stop offset=".7" stop-color="#000" stop-opacity=".12"/><stop offset="1" stop-color="#000" stop-opacity=".55"/></linearGradient></defs>')
        out = [defs]
        sel_boxes = []
        for el in self.el:
            kind, g, cls, part = el
            if kind != 'lrect':
                tmp = Draw(); tmp.el = [el]; out.append(tmp.svg(ox, oy, s, sel)); continue
            x0, y0, x1, y1, rx, col, fin, det, vert = g
            X, Y, W, H, R = ox + x0 * s, oy + y0 * s, (x1 - x0) * s, (y1 - y0) * s, rx * s
            out.append(f'<rect x="{X:.1f}" y="{Y:.1f}" width="{W:.1f}" height="{H:.1f}" rx="{R:.1f}" style="fill:var(--pal-{col})"/>')
            # finish texture
            if fin == 'knurled':
                step = max(1.4, 1.6 * s)
                n = int(W / step)
                out.append('<g stroke="#000" stroke-opacity=".45" stroke-width=".8">' + ''.join(f'<line x1="{X+i*step:.1f}" y1="{Y+1:.1f}" x2="{X+i*step:.1f}" y2="{Y+H-1:.1f}"/>' for i in range(1, n)) + '</g>')
            elif fin == 'grooved':
                step = max(2.2, 3 * s)
                n = int(W / step)
                out.append('<g style="stroke:var(--etch)" stroke-width=".7">' + ''.join(f'<line x1="{X+i*step:.1f}" y1="{Y+1:.1f}" x2="{X+i*step:.1f}" y2="{Y+H-1:.1f}"/>' for i in range(1, n)) + '</g>')
            elif fin == 'carbon':
                out.append(f'<rect x="{X:.1f}" y="{Y:.1f}" width="{W:.1f}" height="{H:.1f}" fill="none" style="stroke:var(--etch)" stroke-dasharray="2 2" stroke-width="{H:.1f}" stroke-opacity=".25"/>')
            if self.shading == 'soft':
                out.append(f'<rect x="{X:.1f}" y="{Y:.1f}" width="{W:.1f}" height="{H:.1f}" rx="{R:.1f}" fill="url(#{"cx" if vert else "cy"}{u})"/>')
            if fin == 'gloss':
                out.append(f'<rect x="{X+2:.1f}" y="{Y+H*.2:.1f}" width="{max(W-4,0):.1f}" height="{max(H*.05,1):.1f}" style="fill:var(--hl)" opacity=".14"/>')
            for dt in det:
                if dt == 'gear_teeth':
                    step = max(2, 2.2 * s); n = int(W / step)
                    out.append('<g style="fill:var(--pal-black)">' + ''.join(f'<rect x="{X+i*step:.1f}" y="{Y+H:.1f}" width="{step*.55:.1f}" height="{max(1.5,2.2*s):.1f}"/>' for i in range(n)) + '</g>')
                elif dt == 'engraved_scale':
                    step = max(2, 2.5 * s); n = int(W / step)
                    out.append('<g style="stroke:var(--hl)" stroke-opacity=".55" stroke-width=".8">' + ''.join(f'<line x1="{X+i*step:.1f}" y1="{Y+1:.1f}" x2="{X+i*step:.1f}" y2="{Y+H*(0.28 if i % 5 == 0 else 0.15):.1f}"/>' for i in range(1, n)) + '</g>')
                elif dt == 'dew_strap':
                    bw = W * .42
                    out.append(f'<rect x="{X+W-bw:.1f}" y="{Y-1.5*s:.1f}" width="{bw:.1f}" height="{H+3*s:.1f}" rx="{2*s:.1f}" style="fill:var(--pal-carbon)"/>'
                               f'<rect x="{X+W-bw:.1f}" y="{Y-1.5*s:.1f}" width="{bw:.1f}" height="{H+3*s:.1f}" rx="{2*s:.1f}" fill="url(#cy{u})"/>')
                elif dt == 'bevel':
                    out.append(f'<line x1="{X+1.5:.1f}" y1="{Y+1:.1f}" x2="{X+1.5:.1f}" y2="{Y+H-1:.1f}" style="stroke:var(--hl)" stroke-opacity=".5"/>')
                elif dt == 'holes':
                    step = max(10, 14 * s); n = int((W - 8) / step)
                    out.append('<g style="fill:var(--pal-black)">' + ''.join(f'<rect x="{X+6+i*step:.1f}" y="{Y+H*.38:.1f}" width="{step*.45:.1f}" height="{H*.26:.1f}" rx="{H*.13:.1f}"/>' for i in range(n)) + '</g>')
                elif dt == 'logo':
                    out.append(f'<circle cx="{X+W/2:.1f}" cy="{Y+H*.32:.1f}" r="{max(1.6,min(W,H)*.12):.1f}" style="fill:var(--hl)" opacity=".6"/>')
                elif dt == 'fins':
                    step = max(2.5, 5 * s); n = int(W * .6 / step)
                    out.append(f'<rect x="{X+W*.2:.1f}" y="{Y+H*.22:.1f}" width="{W*.6:.1f}" height="{H*.56:.1f}" rx="2" style="fill:var(--pal-black)"/>'
                               + '<g style="stroke:var(--pal-grey)" stroke-width="1">' + ''.join(f'<line x1="{X+W*.2+i*step:.1f}" y1="{Y+H*.26:.1f}" x2="{X+W*.2+i*step:.1f}" y2="{Y+H*.74:.1f}"/>' for i in range(1, n)) + '</g>')
                elif dt == 'clamp_knob':
                    out.append(f'<rect x="{X+W*.3:.1f}" y="{Y+H:.1f}" width="{W*.4:.1f}" height="{6*s:.1f}" rx="{2*s:.1f}" style="fill:var(--pal-black)"/>')
            out.append(f'<rect class="lk-edge" x="{X:.1f}" y="{Y:.1f}" width="{W:.1f}" height="{H:.1f}" rx="{R:.1f}"/>')
            if sel and part == sel:
                sel_boxes.append(f'<rect class="lk-sel" x="{X-1:.1f}" y="{Y-1:.1f}" width="{W+2:.1f}" height="{H+2:.1f}" rx="{R+1:.1f}"/>')
        out += sel_boxes
        return ''.join(out)

# ----- devices with a known look (from our device catalogue: ZWO is red anodised) -----
def l_rotator(d, x, acc):
    d.LR(x, -54, x + 30, 54, acc, 'anodised', ['engraved_scale'], rx=3, part='rotator'); d.A('rotator', x + 15, -54); return x + 30
def l_oag(d, x, acc):
    d.LR(x, -46, x + 20, 46, 'black', 'matte', rx=3, part='guide'); d.LR(x + 4, -84, x + 16, -46, 'black', 'matte', part='guide')
    d.LR(x - 6, -150, x + 26, -96, acc, 'anodised', ['fins'], rx=5, part='guide', vertical=True); d.LR(x - 4, -96, x + 24, -84, 'black', 'matte', part='guide')
    d.A('guide', x + 10, -150); return x + 20
def l_wheel(d, x, acc):
    d.LR(x, -118, x + 32, 46, acc, 'anodised', ['bevel'], rx=10, part='wheel', vertical=True); d.LR(x + 8, -60, x + 24, 30, 'black', 'matte', rx=3, part='wheel', vertical=True)
    d.A('wheel', x + 16, -118); return x + 32
def l_camera(d, x, acc):
    d.LR(x, -40, x + 18, 40, 'black', 'matte', rx=2, part='camera')
    d.LR(x + 18, -42, x + 90, 42, acc, 'anodised', ['fins', 'bevel'], rx=7, part='camera')
    d.LR(x + 90, -32, x + 98, 32, 'black', 'matte', rx=3, part='camera'); d.LR(x + 98, -8, x + 105, 8, 'black', 'matte', rx=1, part='camera')
    d.A('camera', x + 54, 42); return x + 105
LDEV = {'rotator': l_rotator, 'oag': l_oag, 'filter_wheel': l_wheel, 'camera': l_camera}

def l_mount(d, xc, yt, acc):
    # AM5-like: black body, red accents; same geometry as the line drawing
    ang = math.radians(-38)
    def rot(x, y):
        cx, cy = xc, yt + 112
        return (cx + (x - cx) * math.cos(ang) - (y - cy) * math.sin(ang), cy + (x - cx) * math.sin(ang) + (y - cy) * math.cos(ang))
    bc = rot(xc, yt + 226); by = bc[1] - 6; bx = bc[0]
    d.LR(bx - 66, by, bx + 66, by + 26, 'black', 'matte', rx=4, part='mount'); d.LR(bx - 90, by + 26, bx + 90, by + 38, acc, 'anodised', rx=2, part='mount')
    d.P([rot(xc - 46, yt + 112), rot(xc + 46, yt + 112), rot(xc + 46, yt + 232), rot(xc - 46, yt + 232)], cls='dl lkfill', part='mount')
    d.LR(xc - 62, yt, xc + 62, yt + 13, acc, 'anodised', ['clamp_knob'], rx=2, part='mount')
    d.LR(xc - 50, yt + 13, xc + 50, yt + 118, 'black', 'matte', rx=12, part='mount')
    d.C(xc, yt + 62, 33, cls='dl lkacc'); d.C(xc, yt + 62, 12, cls='dd')
    for x0, x1 in ((bx - 80, bx - 150), (bx, bx), (bx + 80, bx + 150)):
        d.L(x0, by + 38, x1, by + 120, cls='dl')
    d.A('mount', xc - 50, yt + 70)
    return by, bx

PARTMAP = {'focuser_body': 'focuser', 'helical_focuser': 'focuser', 'drawtube': 'focuser'}

def render_rich(spec, uid='lk'):
    st = spec.get('style', {}); acc = st.get('accent', 'red')
    d = LDraw(uid, st.get('shading', 'soft'))
    col = lambda c: acc if c == 'accent' else (c or 'black')
    segs = spec['optical_tube']; x = 0; spans = []
    for sg in segs:
        L = sg['length_mm']; r0 = sg['diameter_mm'] / 2; r1 = sg.get('diameter_back_mm', sg['diameter_mm']) / 2
        part = PARTMAP.get(sg['part'], 'optics')
        if abs(r0 - r1) < .5:
            d.LR(x, -r0, x + L, r0, col(sg.get('colour')), sg.get('finish', 'matte'), sg.get('details', []), rx=2 if sg['part'] != 'tube' else 0, part=part)
        else:  # taper
            d.P([(x, -r0), (x + L, -r1), (x + L, r1), (x, r0)], cls='dl lk-' + col(sg.get('colour')), part=part)
        spans.append((sg['part'], x, x + L, max(r0, r1))); x += L
    end = x; rmax = max(s[3] for s in spans)
    tube = next((s for s in spans if s[0] == 'tube'), spans[0])
    d.A('optics', tube[1] + (tube[2] - tube[1]) * .25, -tube[3])
    d.R(-12, -rmax - 2, -2, rmax + 2, cls='dl ghost', rx=2, part='cover'); d.A('cover', -7, rmax + 2)
    for k in spec.get('train', ['rotator', 'filter_wheel', 'camera']):
        x = LDEV[k](d, x, acc)
    def r_at(a): return max((s[3] for s in spans if s[1] <= a <= s[2]), default=rmax)
    fm = spec.get('focus_motor')
    if fm:
        a = fm['at_mm']; rr = r_at(a)
        if fm.get('drive') == 'belt':
            d.LR(a - 24, rr + 4, a + 24, rr + 16, 'black', 'matte', rx=2, part='focuser')
            d.LR(a - 28, rr + 16, a + 28, rr + 66, acc, 'anodised', ['bevel'], rx=7, part='focuser')
            d.LR(a - 12, rr - 2, a - 8, rr + 22, 'black', 'matte', part='focuser'); d.LR(a + 8, rr - 2, a + 12, rr + 22, 'black', 'matte', part='focuser')
            d.A('focuser', a, rr + 66)
        else:
            d.LR(a - 25, rr + 4, a + 25, rr + 54, acc, 'anodised', ['bevel'], rx=6, part='focuser'); d.A('focuser', a, rr + 54)
    mt = spec.get('mounting', {}); rw = mt.get('ring_width_mm', 20)
    rings = mt.get('rings_at_mm', [])
    for r in rings:
        rr = r_at(r)
        d.LR(r - rw / 2, -rr - 7, r + rw / 2, rr + 7, col(mt.get('ring_colour', 'black')), 'matte', ['logo'] if mt.get('ring_style') == 'clamp' else [], rx=3, part='optics')
    top = -rmax - 7
    if mt.get('handle') and rings:
        d.LR(min(rings) - 30, top - 14, max(rings) + 30, top, col(mt.get('handle_colour', 'accent')), 'anodised', ['holes'], rx=3, part='optics'); top -= 14
    dv = mt.get('dovetail'); bot = rmax + 7
    if dv:
        h = 18 if dv.get('kind') == 'losmandy' else 14
        d.LR(dv['from_mm'], bot, dv['to_mm'], bot + h, col(dv.get('colour', 'accent')), 'anodised', ['holes'], rx=2, part='optics'); bot += h
    g = spec.get('guiding', {})
    if g.get('kind') == 'guide_scope':
        gs = g['guide_scope']; ga = gs['aperture_mm'] / 2 + 4; gl = gs['length_mm']
        cx = (min(rings) + max(rings)) / 2 if rings else end * .45
        x0 = cx - gl / 2; ya = top - 30 - ga
        for rx_ in (x0 + gl * .3, x0 + gl * .75):
            d.LR(rx_ - 6, ya + ga - 4, rx_ + 6, top, col(gs.get('ring_colour', 'accent')), 'anodised', part='guide')
        d.LR(x0 + 22, ya - ga, x0 + gl, ya + ga, col(gs.get('colour', 'white')), 'gloss', rx=2, part='guide')
        d.LR(x0, ya - ga - 3, x0 + 24, ya + ga + 3, 'black', 'matte', rx=2, part='guide')
        d.LR(x0 + 24, ya - ga - 1, x0 + 32, ya + ga + 1, col(gs.get('accent', 'gold')), 'knurled', part='guide')
        d.LR(x0 + gl - 10, ya - ga - 1, x0 + gl, ya + ga + 1, col(gs.get('accent', 'gold')), 'knurled', part='guide')
        d.LR(x0 + gl, ya - 13, x0 + gl + 18, ya + 13, 'black', 'matte', part='guide')
        d.LR(x0 + gl + 18, ya - 16, x0 + gl + 60, ya + 16, acc, 'anodised', ['bevel'], rx=5, part='guide')
        d.A('guide', x0 + gl + 39, ya - 16)
    mx = (dv['from_mm'] + dv['to_mm']) / 2 if dv else end * .45
    by, bx = l_mount(d, mx, bot, acc)
    d.LR(bx + 100, by + 48, bx + 166, by + 80, 'grey', 'matte', rx=3, part='box'); d.A('box', bx + 133, by + 80)
    return d

REDCAT2 = {
  "schema": "skyctl.drawing/2", "name": "William Optics RedCat 71 (first generation)", "type": "refractor",
  "style": {"accent": "red", "shading": "soft"},
  "optical_tube": [
    {"part": "dew_shield", "length_mm": 112, "diameter_mm": 100, "colour": "accent", "finish": "anodised", "details": ["bevel", "dew_strap"]},
    {"part": "helical_focuser", "length_mm": 44, "diameter_mm": 98, "colour": "accent", "finish": "knurled", "details": ["gear_teeth"], "label": "helical, 2GT gear"},
    {"part": "tube", "length_mm": 150, "diameter_mm": 84, "colour": "black", "finish": "grooved"},
    {"part": "field_flattener", "length_mm": 58, "diameter_mm": 96, "colour": "accent", "finish": "anodised", "details": ["bevel"], "label": "rear lens group"},
    {"part": "rotation_ring", "length_mm": 16, "diameter_mm": 92, "colour": "black", "finish": "matte", "details": ["engraved_scale"]},
    {"part": "adapter", "length_mm": 22, "diameter_mm": 70, "colour": "black", "finish": "matte"}
  ],
  "focus_motor": {"at_mm": 134, "side": "below", "drive": "belt"},
  "mounting": {"rings_at_mm": [178, 246], "ring_width_mm": 20, "ring_style": "clamp", "ring_colour": "black", "handle": True, "handle_colour": "accent",
               "dovetail": {"from_mm": 150, "to_mm": 300, "kind": "vixen", "colour": "accent"}},
  "guiding": {"kind": "guide_scope", "guide_scope": {"aperture_mm": 32, "length_mm": 150, "on": "handle", "colour": "white", "accent": "gold", "ring_colour": "accent"}},
  "train": ["filter_wheel", "camera"]
}

C11_RICH = {
  "schema": "skyctl.drawing/2", "name": "Celestron C11 + 0.7x reducer", "type": "sct",
  "style": {"accent": "red", "shading": "soft"},
  "optical_tube": [
    {"part": "corrector_cell", "length_mm": 18, "diameter_mm": 320, "colour": "silver", "finish": "anodised", "details": ["bevel", "logo"]},
    {"part": "tube", "length_mm": 542, "diameter_mm": 312, "colour": "black", "finish": "gloss"},
    {"part": "rear_cell", "length_mm": 44, "diameter_mm": 312, "diameter_back_mm": 250, "colour": "silver", "finish": "anodised"},
    {"part": "reducer", "length_mm": 36, "diameter_mm": 96, "colour": "black", "finish": "matte", "details": ["bevel"]},
    {"part": "focuser_body", "length_mm": 56, "diameter_mm": 86, "colour": "silver", "finish": "knurled", "details": ["clamp_knob"]}
  ],
  "focus_motor": {"at_mm": 670, "side": "below", "drive": "knob"},
  "mounting": {"rings_at_mm": [], "handle": False, "dovetail": {"from_mm": 110, "to_mm": 500, "kind": "losmandy", "colour": "black"}},
  "guiding": {"kind": "oag"}, "train": ["rotator", "oag", "filter_wheel", "camera"]
}
