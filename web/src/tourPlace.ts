/** Where the tour's explanation panel goes (pure geometry, so it can be tested without a browser). Boxes are { l, t, r, b } in page pixels. */
export interface Box { l: number; t: number; r: number; b: number }
export interface Pos { x: number; y: number }

const overlap = (a: Box, b: Box) => Math.max(0, Math.min(a.r, b.r) - Math.max(a.l, b.l)) * Math.max(0, Math.min(a.b, b.b) - Math.max(a.t, b.t))
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v))

/** Keep a panel of `size` inside `room`, `gap` px from its edges (a panel bigger than the room sits at the top left corner of it). */
export function fitInRoom(p: Pos, size: { w: number; h: number }, room: Box, gap: number): Pos {
  return {
    x: Math.round(clamp(p.x, room.l + gap, Math.max(room.l + gap, room.r - gap - size.w))),
    y: Math.round(clamp(p.y, room.t + gap, Math.max(room.t + gap, room.b - gap - size.h))),
  }
}

/**
 * The panel's default place. With no target it sits at the bottom of the room (`fallback` 'bottom') or in the middle of it. With a target (the lit
 * control, already grown by whatever margin the caller wants) it takes the first place that is inside the room and does not touch the target:
 * the edge of the room on the far side from the target, then right next to the target above or below it, then beside it. When none is free
 * it takes the place that covers the least of the target.
 */
export function placeTourPanel(target: Box | null, size: { w: number; h: number }, room: Box, gap = 10, fallback: 'bottom' | 'middle' = 'bottom'): Pos {
  const cx = (room.l + room.r) / 2 - size.w / 2
  if (!target) return fitInRoom({ x: cx, y: fallback === 'bottom' ? room.b - gap - size.h : (room.t + room.b) / 2 - size.h / 2 }, size, room, gap)
  const tx = (target.l + target.r) / 2, ty = (target.t + target.b) / 2
  const lower = ty > (room.t + room.b) / 2
  const topEdge: Pos = { x: cx, y: room.t + gap }
  const bottomEdge: Pos = { x: cx, y: room.b - gap - size.h }
  const above: Pos = { x: clamp(tx - size.w / 2, room.l + gap, room.r - gap - size.w), y: target.t - gap - size.h }
  const below: Pos = { x: above.x, y: target.b + gap }
  const midY = clamp(ty - size.h / 2, room.t + gap, room.b - gap - size.h)
  const right: Pos = { x: target.r + gap, y: midY }
  const left: Pos = { x: target.l - gap - size.w, y: midY }
  const order = lower ? [topEdge, above, bottomEdge, below, right, left] : [bottomEdge, below, topEdge, above, right, left]
  const box = (p: Pos): Box => ({ l: p.x, t: p.y, r: p.x + size.w, b: p.y + size.h })
  const inside = (p: Pos) => p.x >= room.l + gap - 0.5 && p.y >= room.t + gap - 0.5 && p.x + size.w <= room.r - gap + 0.5 && p.y + size.h <= room.b - gap + 0.5
  for (const p of order) if (inside(p) && overlap(box(p), target) === 0) return fitInRoom(p, size, room, gap)
  let best = fitInRoom(order[0], size, room, gap), bestArea = Infinity
  for (const p of order) { const f = fitInRoom(p, size, room, gap); const a = overlap(box(f), target); if (a < bestArea) { best = f; bestArea = a } }
  return best
}
