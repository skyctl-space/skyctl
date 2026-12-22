import { useRef } from 'react'
import { Status, KeyedNote } from '../api'
import { t, tr } from '../i18n'

/**
 * The cross-hair of the polar alignment run on the live picture (docs/project/deep-sky/polar-alignment.md, "The picture overlay"): a ring on a bright star,
 * and where that star will be once the axis is right; outside the picture an arrow to the edge with the distance. It is drawn from `status.polar.overlay`
 * (the sensor's pixels of the picture the last solve used, FITS numbering: first pixel 1,1, first row at the bottom) with the picture's own box (the svg has
 * the picture's aspect and is fitted into the same box as the picture), and shapes, not hues, tell the ring from the target. A ring is never drawn on a newer
 * picture with older numbers: the picture's frame count is kept when the numbers arrive, and a newer one dims the cross-hair and says so in a chip.
 */
export function useCrosshair(status: Status | null): { note: KeyedNote | null; stale: boolean; o: NonNullable<NonNullable<Status['polar']>['overlay']> | null } {
  const o = status?.polar?.state === 'adjusting' ? status.polar.overlay : null
  const seen = useRef<{ n: number; frames: number } | null>(null)
  const frames = status?.camera?.frames ?? 0
  if (o && seen.current?.n !== o.exposure_n) seen.current = { n: o.exposure_n, frames }
  if (!o) seen.current = null
  const stale = !!o && !!seen.current && frames > seen.current.frames
  return { note: o?.paused ?? null, stale, o: o && !o.paused ? o : null }
}

export function Crosshair({ status }: { status: Status | null }) {
  const { o, stale } = useCrosshair(status)
  if (!o || !o.star_px || !o.target_px || !o.width || !o.height) return null
  const W = o.width, H = o.height
  const px = (p: [number, number]) => ({ x: p[0] - 0.5, y: H - p[1] + 0.5 })
  const s = px(o.star_px), g = px(o.target_px)
  const k = Math.max(W, H) / 400
  // the arrow to the edge: along the line from the star to the target, as far as the picture's edge (with a margin)
  let end = g
  if (!o.inside) {
    const dx = g.x - s.x, dy = g.y - s.y, m = 12 * k
    const f = Math.min(dx > 0 ? (W - m - s.x) / dx : dx < 0 ? (m - s.x) / dx : Infinity, dy > 0 ? (H - m - s.y) / dy : dy < 0 ? (m - s.y) / dy : Infinity)
    end = { x: s.x + dx * Math.max(0, f), y: s.y + dy * Math.max(0, f) }
  }
  const ang = Math.atan2(end.y - s.y, end.x - s.x)
  const head = (x: number, y: number) => `M${x} ${y}L${x - 10 * k * Math.cos(ang - 0.5)} ${y - 10 * k * Math.sin(ang - 0.5)}M${x} ${y}L${x - 10 * k * Math.cos(ang + 0.5)} ${y - 10 * k * Math.sin(ang + 0.5)}`
  return (
    <svg className="polar-xhair" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="xMidYMid meet" aria-hidden="true" data-testid="polar-xhair" data-inside={o.inside ? 'yes' : 'no'} data-stale={stale ? 'yes' : 'no'} opacity={stale ? 0.35 : 1}>
      <g fill="none" stroke="currentColor" strokeWidth={2 * k}>
        <circle data-testid="polar-xhair-star" cx={s.x} cy={s.y} r={14 * k} />
        <path d={`M${end.x} ${end.y}L${s.x + 14 * k * Math.cos(ang)} ${s.y + 14 * k * Math.sin(ang)}`} strokeDasharray={`${6 * k} ${5 * k}`} />
        {o.inside
          ? <g data-testid="polar-xhair-target"><circle cx={g.x} cy={g.y} r={10 * k} strokeDasharray={`${4 * k} ${3 * k}`} /><path d={`M${g.x - 18 * k} ${g.y}h${36 * k}M${g.x} ${g.y - 18 * k}v${36 * k}`} /></g>
          : <path data-testid="polar-xhair-arrow" d={head(end.x, end.y)} />}
      </g>
    </svg>
  )
}

/** The chip over the picture: why the cross-hair is not drawn, or how far the target is when it is outside. */
export function CrosshairChip({ status }: { status: Status | null }) {
  const { note, stale, o } = useCrosshair(status)
  if (note) return <span className="lv-chip" data-testid="polar-xhair-chip" role="status">{tr(note.key, note.params, note.text)}</span>
  if (!o) return null
  if (stale) return <span className="lv-chip" data-testid="polar-xhair-chip" role="status">{t('polarrun.xhair_waits')}</span>
  if (!o.inside && o.distance_arcmin != null) return <span className="lv-chip" data-testid="polar-xhair-chip" role="status">{t('polarrun.xhair_outside', { distance: o.distance_arcmin >= 60 ? t('polarrun.deg', { n: (o.distance_arcmin / 60).toFixed(1) }) : t('polarrun.arcmin', { arcmin: o.distance_arcmin.toFixed(0) }) })}</span>
  return null
}
