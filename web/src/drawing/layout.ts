// The geometry of a drawing: a `Spec` (millimetres) becomes a list of shapes (ADR 0091; the line style and the "picture" look of the
// approved mockups, docs/project/deep-sky/visual/). Pure: no DOM, no text from the spec ever becomes a class or a style: every look is a
// name looked up in a fixed list here.
import { Devices, PALETTE, Part, Spec } from './schema'

export type Point = [number, number]
export type Shape =
  | { k: 'rect'; x: number; y: number; w: number; h: number; rx: number; cls: string; part?: string; shade?: 'across' | 'down' }
  | { k: 'line'; x1: number; y1: number; x2: number; y2: number; cls: string; part?: string }
  | { k: 'circle'; cx: number; cy: number; r: number; cls: string; part?: string }
  | { k: 'poly'; points: Point[]; close: boolean; cls: string; part?: string }
export interface Layout { shapes: Shape[]; /** where a callout's leader line ends, per device */ anchors: Record<string, Point>; /** x, y, width, height */ box: [number, number, number, number] }

export type Mode = 'line' | 'picture'

class Pen {
  shapes: Shape[] = []
  anchors: Record<string, Point> = {}
  private b: [number, number, number, number] = [1e9, 1e9, -1e9, -1e9]
  constructor(private tf: (x: number, y: number) => Point = (x, y) => [x, y], private root?: Pen) {}
  /** a pen that draws in local (along, across) coordinates into this one (the side focuser of a Newtonian) */
  turned(tf: (x: number, y: number) => Point): Pen { return new Pen(tf, this.root ?? this) }
  private grow(x: number, y: number) { const b = (this.root ?? this).b; b[0] = Math.min(b[0], x); b[1] = Math.min(b[1], y); b[2] = Math.max(b[2], x); b[3] = Math.max(b[3], y) }
  private add(s: Shape) { (this.root ?? this).shapes.push(s) }
  rect(x0: number, y0: number, x1: number, y1: number, cls: string, part?: string, rx = 0, shade?: 'across' | 'down') {
    const a = this.tf(x0, y0), c = this.tf(x1, y1)
    const x = Math.min(a[0], c[0]), y = Math.min(a[1], c[1]), w = Math.abs(c[0] - a[0]), h = Math.abs(c[1] - a[1])
    this.grow(x, y); this.grow(x + w, y + h)
    this.add({ k: 'rect', x, y, w, h, rx, cls, part, shade })
  }
  line(x0: number, y0: number, x1: number, y1: number, cls = 'dwg-d', part?: string) {
    const a = this.tf(x0, y0), c = this.tf(x1, y1)
    this.add({ k: 'line', x1: a[0], y1: a[1], x2: c[0], y2: c[1], cls, part })
  }
  circle(cx: number, cy: number, r: number, cls = 'dwg-l', part?: string) {
    const [x, y] = this.tf(cx, cy)
    this.grow(x - r, y - r); this.grow(x + r, y + r)
    this.add({ k: 'circle', cx: x, cy: y, r, cls, part })
  }
  poly(points: Point[], cls = 'dwg-l', part?: string, close = true) {
    const p = points.map(([x, y]) => this.tf(x, y))
    p.forEach(([x, y]) => this.grow(x, y))
    this.add({ k: 'poly', points: p, close, cls, part })
  }
  anchor(name: string, x: number, y: number) { (this.root ?? this).anchors[name] = this.tf(x, y) }
  layout(): Layout { const [x0, y0, x1, y1] = this.b; return { shapes: this.shapes, anchors: this.anchors, box: [x0, y0, x1 - x0, y1 - y0] } }
}

const FOCUSER_PARTS = ['focuser_body', 'helical_focuser', 'drawtube']
const partOf = (p: Part) => (FOCUSER_PARTS.includes(p.part) ? 'focuser' : 'optics')

/**
 * One rectangle. In the picture mode it gets the palette colour, the finish and the details; in the line mode the outline only.
 * `colour` is whatever the drawing said: only a name of the palette (or `accent`) ever makes a class.
 */
class Look {
  readonly line: boolean
  constructor(private pen: Pen, mode: Mode, readonly accent: string, private soft: boolean) { this.line = mode === 'line' }
  /** the class of a shape that is not a rectangle (a tapered cell, the mount's tilted axis) */
  cls(colour: string | undefined): string { return this.line ? 'dwg-l' : `dwg-fill dwg-edged dwg-c-${this.colour(colour)}` }
  colour(c: string | undefined, fallback = 'black'): string {
    const name = c === 'accent' ? this.accent : c ?? fallback
    return (PALETTE as readonly string[]).includes(name) ? name : fallback
  }
  box(x0: number, y0: number, x1: number, y1: number, o: { part: string; rx?: number; colour?: string; finish?: string; details?: string[]; upright?: boolean; fallback?: string; pen?: Pen }) {
    const pen = o.pen ?? this.pen
    if (this.line) return pen.rect(x0, y0, x1, y1, 'dwg-l', o.part, o.rx ?? 0)
    const rx = o.rx ?? 0
    pen.rect(x0, y0, x1, y1, `dwg-fill dwg-c-${this.colour(o.colour, o.fallback)}`, o.part, rx)
    const w = x1 - x0, h = y1 - y0
    const ticks = (step: number, from: number, to: number, cls: string) => { for (let x = x0 + step; x < x1 - 0.5; x += step) pen.line(x, from, x, to, cls) }
    if (o.finish === 'knurled') ticks(5, y0 + 1, y1 - 1, 'dwg-knurl')
    if (o.finish === 'grooved') ticks(8, y0 + 1, y1 - 1, 'dwg-groove')
    if (o.finish === 'carbon') { ticks(10, y0 + 1, y1 - 1, 'dwg-groove'); for (let y = y0 + 10; y < y1; y += 10) pen.line(x0 + 1, y, x1 - 1, y, 'dwg-groove') }
    if (this.soft) pen.rect(x0, y0, x1, y1, 'dwg-shade', undefined, rx, o.upright ? 'across' : 'down')
    if (o.finish === 'gloss') pen.rect(x0 + 2, y0 + h * 0.2, x1 - 2, y0 + h * 0.25, 'dwg-gloss')
    for (const d of o.details ?? []) {
      if (d === 'gear_teeth') for (let x = x0; x + 4 < x1; x += 7) pen.rect(x, y1, x + 4, y1 + 6, 'dwg-fill dwg-c-black', o.part)
      else if (d === 'engraved_scale') for (let i = 1; x0 + i * 7 < x1; i++) pen.line(x0 + i * 7, y0 + 1, x0 + i * 7, y0 + h * (i % 5 === 0 ? 0.28 : 0.15), 'dwg-mark')
      else if (d === 'dew_strap') {
        pen.rect(x1 - w * 0.42, y0 - 3, x1, y1 + 3, 'dwg-fill dwg-c-carbon', o.part, 4)
        if (this.soft) pen.rect(x1 - w * 0.42, y0 - 3, x1, y1 + 3, 'dwg-shade', undefined, 4, 'down')
      } else if (d === 'bevel') pen.line(x0 + 3, y0 + 1, x0 + 3, y1 - 1, 'dwg-mark')
      else if (d === 'holes') { const n = Math.max(0, Math.floor((w - 12) / 28)); for (let i = 0; i < n; i++) pen.rect(x0 + 8 + i * 28, y0 + h * 0.36, x0 + 8 + i * 28 + 13, y0 + h * 0.64, 'dwg-fill dwg-c-black', o.part, h * 0.14) }
      else if (d === 'logo') pen.circle(x0 + w / 2, y0 + h * 0.32, Math.max(3, Math.min(w, h) * 0.12), 'dwg-dot')
      else if (d === 'fins') {
        pen.rect(x0 + w * 0.2, y0 + h * 0.22, x0 + w * 0.8, y0 + h * 0.78, 'dwg-fill dwg-c-black', o.part, 3)
        for (let x = x0 + w * 0.2 + 7; x < x0 + w * 0.8 - 2; x += 7) pen.line(x, y0 + h * 0.26, x, y0 + h * 0.74, 'dwg-fin')
      } else if (d === 'clamp_knob') pen.rect(x0 + w * 0.3, y1, x0 + w * 0.7, y1 + 12, 'dwg-fill dwg-c-black', o.part, 4)
    }
    pen.rect(x0, y0, x1, y1, 'dwg-edge', o.part, rx)
  }
}

interface Span { part: string; x0: number; x1: number; r: number }

/** The parts along an axis from `x`, front to back; returns where they end and what is where. */
function segments(pen: Pen, look: Look, parts: Part[]): { end: number; spans: Span[] } {
  let x = 0
  const spans: Span[] = []
  for (const s of parts) {
    const L = s.length_mm, r0 = s.diameter_mm / 2, r1 = (s.diameter_back_mm ?? s.diameter_mm) / 2
    const part = partOf(s)
    if (Math.abs(r0 - r1) < 0.5) look.box(x, -r0, x + L, r0, { pen, part, rx: s.part === 'tube' ? 0 : 3, colour: s.colour, finish: s.finish, details: s.details })
    else pen.poly([[x, -r0], [x + L, -r1], [x + L, r1], [x, r0]], look.cls(s.colour), part)
    if (look.line) {
      if (s.part === 'dew_shield') pen.line(x + 6, -r0, x + 6, r0)
      if (s.part === 'helical_focuser') for (let k = 1; k < 6; k++) pen.line(x + (k * L) / 6, -r0, x + (k * L) / 6, r0)
      if (s.part === 'drawtube') pen.line(x + L / 2, -r0, x + L / 2, r0)
      if ((s.part === 'corrector_cell' || s.part === 'lens_cell') && spans.length === 0) pen.circle(x + L / 2, 0, Math.min(r0 * 0.25, 30), 'dwg-d')
    }
    spans.push({ part: s.part, x0: x, x1: x + L, r: Math.max(r0, r1) })
    x += L
  }
  return { end: x, spans }
}

interface Ctx { pen: Pen; look: Look }

/** The devices behind the focuser: their size and look are ours (ADR 0091 point 6), never the drawing's. ZWO's are anodised in the accent. */
const DEVICES: Record<string, (c: Ctx, pen: Pen, x: number) => number> = {
  rotator: ({ look }, pen, x) => {
    look.box(x, -54, x + 30, 54, { pen, part: 'rotator', rx: 3, colour: 'accent', finish: 'anodised', details: ['engraved_scale'] })
    if (look.line) pen.line(x + 15, -54, x + 15, 54)
    pen.anchor('rotator', x + 15, -54)
    return x + 30
  },
  oag: ({ look }, pen, x) => {
    look.box(x, -46, x + 20, 46, { pen, part: 'guide', rx: 3 })
    look.box(x + 4, -84, x + 16, -46, { pen, part: 'guide', rx: 1 })
    look.box(x - 6, -150, x + 26, -96, { pen, part: 'guide', rx: 5, colour: 'accent', finish: 'anodised', details: ['fins'], upright: true })
    look.box(x - 4, -96, x + 24, -84, { pen, part: 'guide', rx: 2 })
    if (look.line) for (let k = 0; k < 4; k++) pen.line(x - 2, -138 + k * 9, x + 22, -138 + k * 9)
    pen.anchor('guide', x + 10, -150)
    return x + 20
  },
  filter_wheel: ({ look }, pen, x) => {
    look.box(x, -118, x + 32, 46, { pen, part: 'wheel', rx: 10, colour: 'accent', finish: 'anodised', details: ['bevel'], upright: true })
    if (look.line) { pen.line(x + 5, -110, x + 5, 38); pen.circle(x + 16, -88, 4, 'dwg-d') }
    else look.box(x + 8, -60, x + 24, 30, { pen, part: 'wheel', rx: 3, upright: true })
    pen.anchor('wheel', x + 16, -118)
    return x + 32
  },
  camera: ({ look }, pen, x) => {
    look.box(x, -40, x + 18, 40, { pen, part: 'camera', rx: 2 })
    look.box(x + 18, -40, x + 86, 40, { pen, part: 'camera', rx: 7, colour: 'accent', finish: 'anodised', details: ['fins', 'bevel'] })
    if (look.line) for (let k = 0; k < 8; k++) pen.line(x + 32 + k * 6, -30, x + 32 + k * 6, 30)
    look.box(x + 86, -30, x + 94, 30, { pen, part: 'camera', rx: 3 })
    look.box(x + 94, -8, x + 101, 8, { pen, part: 'camera', rx: 1 })
    pen.anchor('camera', x + 52, 40)
    return x + 101
  },
}

/** The mount under the dovetail: an AM5-like head seen from the side. Returns its base. */
function mount({ pen, look }: Ctx, xc: number, yt: number): { x: number; y: number } {
  const ang = (-38 * Math.PI) / 180
  const rot = (x: number, y: number): Point => {
    const cy = yt + 112
    return [xc + (x - xc) * Math.cos(ang) - (y - cy) * Math.sin(ang), cy + (x - xc) * Math.sin(ang) + (y - cy) * Math.cos(ang)]
  }
  const [bx, b0] = rot(xc, yt + 226)
  const by = b0 - 6
  look.box(xc - 62, yt, xc + 62, yt + 13, { part: 'mount', rx: 2, colour: 'accent', finish: 'anodised', details: ['clamp_knob'] })
  if (look.line) pen.circle(xc + 70, yt + 6.5, 6, 'dwg-l', 'mount')
  look.box(bx - 66, by, bx + 66, by + 26, { part: 'mount', rx: 4 })
  look.box(bx - 90, by + 26, bx + 90, by + 38, { part: 'mount', rx: 2, colour: 'accent', finish: 'anodised' })
  pen.poly([rot(xc - 46, yt + 112), rot(xc + 46, yt + 112), rot(xc + 46, yt + 232), rot(xc - 46, yt + 232)], look.cls('black'), 'mount')
  if (look.line) { const a = rot(xc - 46, yt + 196), b = rot(xc + 46, yt + 196); pen.line(a[0], a[1], b[0], b[1]) }
  look.box(xc - 50, yt + 13, xc + 50, yt + 118, { part: 'mount', rx: 12 })
  pen.circle(xc, yt + 62, 33, look.line ? 'dwg-d' : `dwg-fill dwg-edged dwg-c-${look.accent}`)
  pen.circle(xc, yt + 62, 12, 'dwg-d')
  for (const [x0, x1] of [[bx - 80, bx - 150], [bx, bx], [bx + 80, bx + 150]]) pen.line(x0, by + 38, x1, by + 120, 'dwg-leg', 'mount')
  pen.line(bx - 160, by + 120, bx + 160, by + 120, 'dwg-axis')
  pen.anchor('mount', xc - 50, yt + 70)
  return { x: bx, y: by }
}

export function layout(spec: Spec, o: { mode?: Mode; devices?: Devices } = {}): Layout {
  const mode: Mode = o.mode === 'picture' && spec.schema === 'skyctl.drawing/2' ? 'picture' : 'line'
  const pen = new Pen()
  const accent = (PALETTE as readonly string[]).includes(spec.style?.accent ?? '') ? spec.style!.accent! : 'red'
  const look = new Look(pen, mode, accent, spec.style?.shading !== 'flat')
  const c: Ctx = { pen, look }
  const d = o.devices ?? {}
  const train = (spec.train ?? ['rotator', 'filter_wheel', 'camera']).filter((k) => !(k === 'rotator' && d.rotator === false) && !(k === 'filter_wheel' && d.filterWheel === false))
  const parts = spec.optical_tube
  pen.line(-30, 0, parts.reduce((n, s) => n + s.length_mm, 0) + 360, 0, 'dwg-axis')
  const { end, spans } = segments(pen, look, parts)
  const rmax = Math.max(...parts.map((s) => s.diameter_mm)) / 2
  const tube = spans.find((s) => s.part === 'tube') ?? { x0: 0, x1: end, r: rmax }
  const side = spec.side_focuser
  if (side) pen.anchor('optics', tube.x0 + (tube.x1 - tube.x0) * 0.8, tube.r)
  else pen.anchor('optics', tube.x0 + (tube.x1 - tube.x0) * 0.2, -tube.r)
  pen.rect(-12, -rmax - 2, -2, rmax + 2, 'dwg-ghost', 'cover', 2)
  pen.anchor('cover', -7, rmax + 2)

  // the imaging train: behind the tube, or standing off a Newtonian's side
  const sidePen = side ? pen.turned((u, v) => [side.at_mm + v, -tube.r - u]) : null
  if (side && sidePen) {
    let u = segments(sidePen, look, side.parts).end
    for (const k of train) u = DEVICES[k]?.(c, sidePen, u) ?? u
    pen.anchor('focuser', side.at_mm, -tube.r - side.parts[0].length_mm / 2)
  } else {
    let x = end
    for (const k of train) x = DEVICES[k]?.(c, pen, x) ?? x
  }
  const radiusAt = (a: number) => Math.max(...spans.filter((s) => s.x0 <= a && a <= s.x1).map((s) => s.r), 0) || rmax

  const motor = spec.focus_motor
  if (motor && d.focuser !== false) {
    const a = motor.at_mm
    const dress = { part: 'focuser', rx: 6, colour: 'accent', finish: 'anodised', details: ['bevel'] }
    if (side && sidePen) {
      look.box(a - 25, 30, a + 25, 78, { ...dress, pen: sidePen })
      sidePen.circle(a, 54, 9, 'dwg-d')
      sidePen.anchor('focuser', a, 78)
    } else {
      const r = radiusAt(a), up = motor.side === 'above' ? -1 : 1
      const box = (x0: number, y0: number, x1: number, y1: number, opts: Parameters<Look['box']>[4]) => look.box(x0, Math.min(up * y0, up * y1), x1, Math.max(up * y0, up * y1), opts)
      if (motor.drive === 'belt') {
        box(a - 24, r + 6, a + 24, r + 18, { part: 'focuser', rx: 2 })
        box(a - 27, r + 18, a + 27, r + 66, { ...dress, rx: 7 })
        if (look.line) pen.poly([[a - 14, up * r], [a - 6, up * (r + 22)], [a + 6, up * (r + 22)], [a + 14, up * r]], 'dwg-d', 'focuser', false)
        else { box(a - 12, r - 2, a - 8, r + 22, { part: 'focuser' }); box(a + 8, r - 2, a + 12, r + 22, { part: 'focuser' }) }
        pen.circle(a, up * (r + 41), 9, 'dwg-d', 'focuser')
        pen.anchor('focuser', a, up * (r + 66))
      } else {
        box(a - 25, r + 4, a + 25, r + 54, dress)
        pen.circle(a, up * (r + 29), 9, 'dwg-d', 'focuser')
        pen.anchor('focuser', a, up * (r + 54))
      }
    }
  }

  const mt = spec.mounting ?? {}
  const rings = mt.rings_at_mm ?? []
  const half = (mt.ring_width_mm ?? 20) / 2
  for (const x of rings) {
    const r = radiusAt(x)
    look.box(x - half, -r - 7, x + half, r + 7, { part: 'optics', rx: 2, colour: mt.ring_colour, details: mt.ring_style === 'clamp' ? ['logo'] : [] })
  }
  let top = -rmax - 7
  if (mt.handle && rings.length) {
    look.box(Math.min(...rings) - 20, top - 14, Math.max(...rings) + 20, top, { part: 'optics', rx: 3, colour: mt.handle_colour ?? 'accent', finish: 'anodised', details: ['holes'] })
    top -= 14
  }
  let bottom = rmax + 7
  const dv = mt.dovetail
  if (dv) {
    const h = dv.kind === 'losmandy' ? 18 : 14
    look.box(dv.from_mm, bottom, dv.to_mm, bottom + h, { part: 'optics', rx: 1, colour: dv.colour ?? 'accent', finish: 'anodised', details: ['holes'] })
    bottom += h
  }

  const guide = spec.guiding?.kind === 'guide_scope' ? spec.guiding.guide_scope : undefined
  if (guide) {
    const ga = guide.aperture_mm / 2 + 4, gl = guide.length_mm
    const cx = rings.length ? (Math.min(...rings) + Math.max(...rings)) / 2 : end * 0.45
    const x0 = cx - gl / 2, ya = top - 30 - ga
    for (const x of [x0 + gl * 0.3, x0 + gl * 0.75]) look.box(x - 6, ya + ga - 4, x + 6, top, { part: 'guide', colour: guide.ring_colour ?? 'accent', finish: 'anodised' })
    look.box(x0 + 22, ya - ga, x0 + gl, ya + ga, { part: 'guide', rx: 2, colour: guide.colour ?? 'white', finish: 'gloss' })
    look.box(x0, ya - ga - 3, x0 + 24, ya + ga + 3, { part: 'guide', rx: 2 })
    if (!look.line) for (const x of [x0 + 24, x0 + gl - 10]) look.box(x, ya - ga - 1, x + 9, ya + ga + 1, { part: 'guide', colour: guide.accent ?? 'gold', finish: 'knurled' })
    look.box(x0 + gl, ya - 13, x0 + gl + 18, ya + 13, { part: 'guide' })
    look.box(x0 + gl + 18, ya - 16, x0 + gl + 60, ya + 16, { part: 'guide', rx: 5, colour: 'accent', finish: 'anodised', details: ['bevel'] })
    pen.anchor('guide', x0 + gl + 39, ya - 16)
  }

  const base = mount(c, dv ? (dv.from_mm + dv.to_mm) / 2 : end * 0.45, bottom)
  look.box(base.x + 100, base.y + 48, base.x + 166, base.y + 80, { part: 'box', rx: 3, colour: 'grey' })
  pen.line(base.x + 88, base.y + 58, base.x + 100, base.y + 58)
  pen.anchor('box', base.x + 133, base.y + 80)
  return pen.layout()
}
