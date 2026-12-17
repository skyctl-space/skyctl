/**
 * One rule for everything that floats over the picture: a widget keeps the place the person gave it; only when a chip, a label of the picture or another
 * widget is there does it go to the nearest free place (down or up before sideways). It never moves for something it does not touch.
 */
export interface Box { x: number; y: number; w: number; h: number }

const GAP = 4
const hits = (a: Box, b: Box) => a.x < b.x + b.w + GAP && b.x < a.x + a.w + GAP && a.y < b.y + b.h + GAP && b.y < a.y + a.h + GAP

/** The place nearest to `want`, inside the layer, that touches none of `taken`; null when there is none. */
function nearest(width: number, height: number, want: Box, taken: Box[]): Box | null {
  const free = (p: Box) => !taken.some((o) => hits(p, o))
  if (free(want)) return want
  const inside = (v: number, size: number, max: number) => Math.max(0, Math.min(v, max - size))
  const xs = [want.x, 0, width - want.w, ...taken.flatMap((o) => [o.x + o.w + GAP, o.x - want.w - GAP])]
  const ys = [want.y, 0, height - want.h, ...taken.flatMap((o) => [o.y + o.h + GAP, o.y - want.h - GAP])]
  let best: Box | null = null, cost = Infinity
  for (const x of xs) for (const y of ys) {
    const p = { x: inside(x, want.w, width), y: inside(y, want.h, height), w: want.w, h: want.h }
    const c = Math.abs(p.x - want.x) * 2 + Math.abs(p.y - want.y)
    if (c < cost && free(p)) { cost = c; best = p }
  }
  return best
}

/**
 * Where each of `wanted` goes, in order of priority, in a layer of `width` x `height` with `fixed` things (the chips) that do not move. `soft` things
 * (the picture's own size label) are avoided too, but not at the price of two widgets on each other. On a picture too small for all of them a widget
 * may lie on another widget, but still not on a chip.
 */
export function place(width: number, height: number, wanted: Box[], fixed: Box[], soft: Box[] = []): Box[] {
  const taken = [...fixed, ...soft]
  let stuck = false
  const out = wanted.map((want) => {
    let p = nearest(width, height, want, taken)
    if (!p) { stuck = true; p = nearest(width, height, want, fixed) ?? want }
    taken.push(p)
    return p
  })
  return stuck && soft.length ? place(width, height, wanted, fixed) : out
}
