import type { Status } from '../api'
import { t } from '../i18n'

/**
 * The collimation over the picture (mockups c01 to c06): the averaged ring in place of the boiling live window, the two fitted circles (the disc, dashed; the shadow), the
 * crosshair, the arrow with its number, the screw letters where a clockwise turn pushes the shadow, the on-axis zone and the trail of a teaching turn. All in frame pixels.
 */
export function CollimOverlay({ status, W, H }: { status: Status | null; W: number; H: number }) {
  const c = status?.collimation
  if (!c?.star) return null
  const wp = c.window_px
  const sx = c.star.x, sy = c.star.y
  const ox = sx - wp / 2, oy = sy - wp / 2
  const u = Math.max(W, H) / 560 // one design pixel: the mockup's strokes
  const ring = c.ring
  const disc = ring ? { x: ox + ring.disc.x, y: oy + ring.disc.y, r: ring.disc.r } : null
  const sh = ring ? { x: ox + ring.shadow.x, y: oy + ring.shadow.y, r: ring.shadow.r } : null
  const next = c.next?.screw ?? null
  const off = c.offset
  const arrow = disc && sh && off && !off.greyed && off.pct > 0.2 && c.phase !== 'off_axis'
  const st = (v: string) => ({ stroke: v })
  const fl = (v: string) => ({ fill: v })
  let arrowEnd: { x2: number; y2: number; hx: number; hy: number; ux: number; uy: number } | null = null
  if (arrow && disc && sh) {
    const dx = sh.x - disc.x, dy = sh.y - disc.y, m = Math.hypot(dx, dy) || 1
    const ux = dx / m, uy = dy / m, L = disc.r * 0.62
    arrowEnd = { x2: disc.x + ux * L, y2: disc.y + uy * L, hx: -uy * 6 * u, hy: ux * 6 * u, ux, uy }
  }
  return (
    <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio={t('liveview.xmidymid_meet')} className="coll-overlay" data-testid="collimation-overlay" aria-hidden="true">
      {c.ring_seq > 0 && ring && <image href={`/api/collimation/ring.png?seq=${c.ring_seq}`} x={ox} y={oy} width={wp} height={wp} preserveAspectRatio="none" data-testid="collimation-ring" />}
      {c.phase === 'off_axis' && (
        <g data-testid="collimation-zone">
          <circle cx={W / 2} cy={H / 2} r={c.star.limit_px} fill="none" style={st('var(--faint)')} strokeWidth={1.2 * u} strokeDasharray={`${4 * u} ${4 * u}`} />
          <line x1={sx} y1={sy} x2={W / 2} y2={H / 2} style={st('var(--warn)')} strokeWidth={2 * u} strokeDasharray={`${4 * u} ${3 * u}`} />
        </g>
      )}
      {disc && sh && (
        <g fill="none">
          <circle cx={disc.x} cy={disc.y} r={disc.r + 1.5 * u} style={st('var(--info)')} strokeWidth={1.4 * u} strokeDasharray={`${5 * u} ${4 * u}`} data-testid="collimation-disc" />
          <circle cx={sh.x} cy={sh.y} r={sh.r + u} style={st('var(--accent)')} strokeWidth={1.6 * u} data-testid="collimation-shadow" />
          <path d={`M${disc.x - 5 * u} ${disc.y}h${10 * u}M${disc.x} ${disc.y - 5 * u}v${10 * u}`} style={st('var(--info)')} strokeWidth={1.5 * u} />
          <path d={`M${sh.x - 4 * u} ${sh.y - 4 * u}l${8 * u} ${8 * u}M${sh.x + 4 * u} ${sh.y - 4 * u}l${-8 * u} ${8 * u}`} style={st('var(--accent)')} strokeWidth={1.5 * u} />
        </g>
      )}
      {arrowEnd && disc && off && (
        <g data-testid="collimation-arrow">
          <line x1={disc.x} y1={disc.y} x2={arrowEnd.x2} y2={arrowEnd.y2} style={st('var(--accent)')} strokeWidth={3 * u} />
          <path d={`M${arrowEnd.x2 + arrowEnd.ux * 9 * u} ${arrowEnd.y2 + arrowEnd.uy * 9 * u}L${arrowEnd.x2 + arrowEnd.hx} ${arrowEnd.y2 + arrowEnd.hy}L${arrowEnd.x2 - arrowEnd.hx} ${arrowEnd.y2 - arrowEnd.hy}Z`} style={fl('var(--accent)')} />
          <text x={arrowEnd.x2 + arrowEnd.ux * 14 * u + (arrowEnd.ux >= 0 ? 4 * u : -4 * u)} y={arrowEnd.y2 + arrowEnd.uy * 14 * u} fontSize={13 * u} fontWeight="700" textAnchor={arrowEnd.ux >= 0 ? 'start' : 'end'} style={{ fill: '#fff', stroke: '#000' }} strokeWidth={3 * u} paintOrder="stroke">{off.pct.toFixed(1)} %</text>
        </g>
      )}
      {disc && c.teach && c.teach.trail.length > 1 && (
        <polyline data-testid="collimation-trail" fill="none" style={st('var(--accent)')} strokeWidth={2 * u} strokeDasharray={`${2 * u} ${2 * u}`}
          points={c.teach.trail.map(([dx, dy]) => `${(disc.x + (dx / 100) * disc.r).toFixed(1)},${(disc.y + (dy / 100) * disc.r).toFixed(1)}`).join(' ')} />
      )}
      {disc && c.has_screws && c.flow !== 'measure' && c.flow !== 'measure_only' && c.phase !== 'off_axis' && c.learning.letters.map((l) => {
        if (!l.vector) return null
        const m = Math.hypot(l.vector[0], l.vector[1]) || 1
        const tx = disc.x + (l.vector[0] / m) * disc.r * 0.74, ty = disc.y + (l.vector[1] / m) * disc.r * 0.74
        const on = l.id === next || (c.teach?.screw === l.id)
        return (
          <g key={l.id} data-testid={`collimation-letter-${l.id}`} data-hot={on ? '1' : '0'}>
            <circle cx={tx} cy={ty} r={12 * u} style={{ fill: on ? 'var(--accent)' : 'rgba(24,21,19,.9)', stroke: on ? 'var(--accent)' : 'var(--control-line)' }} strokeWidth={1.5 * u} strokeDasharray={l.predicted ? `${3 * u} ${2 * u}` : undefined} />
            <text x={tx} y={ty + 4.5 * u} fontSize={13 * u} fontWeight="800" textAnchor="middle" style={fl(on ? '#0e0c0b' : '#fff')}>{l.id}</text>
          </g>
        )
      })}
    </svg>
  )
}
