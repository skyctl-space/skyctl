import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { t } from '../i18n'

/**
 * SPIKE, off by default (docs/project/live-overlay-design-2026-12-31.md): Jupiter's moons named on the live picture. Shown only when this browser has
 * `localStorage['skyctl.devOverlay'] = '1'` AND the server answers `/api/overlay` (started with `SKYCTL_DEV_OVERLAY=1`), on the planet profile.
 *
 * The server sends each moon as an offset on the sky in Jupiter radii and the picture's orientation, asked again every 5 s (the moons move about a
 * pixel a minute); the page places them on EVERY render from the tracker's disc (`status.sun`, the one model), so the labels follow the disc between
 * two answers. Nothing here is drawn into the stream or a file: it is an SVG over the picture, like the Sun outline.
 */
interface OverlayMoon { name: string; state: 'clear' | 'transit' | 'behind' | 'eclipsed'; east_radii: number; north_radii: number; shadow: { east_radii: number; north_radii: number } | null }
interface OverlayAnswer { orientation: { north_deg: number; mirrored: boolean; source: string }; moons: OverlayMoon[]; cost_us: number }

export const devOverlayOn = () => { try { return localStorage.getItem('skyctl.devOverlay') === '1' } catch { return false } }

/** A sky offset (east, north) in disc radii to a pixel step (y down), for north at `northDeg` clockwise from the top: the same maths as `skyctl_sky::overlay`. */
export function toScreen(northDeg: number, mirrored: boolean, east: number, north: number): [number, number] {
  const pa = Math.atan2(east, north)
  const len = Math.hypot(east, north)
  const phi = (northDeg * Math.PI) / 180 + (mirrored ? pa : -pa)
  return [len * Math.sin(phi), -len * Math.cos(phi)]
}

export function MoonsOverlay({ status, W, H }: { status: Status | null; W: number; H: number }) {
  const [ans, setAns] = useState<OverlayAnswer | null>(null)
  const on = devOverlayOn() && status?.profile === 'planet'
  useEffect(() => {
    if (!on) { setAns(null); return }
    let live = true
    const ask = () => api<OverlayAnswer>('GET', '/overlay').then((a) => { if (live) setAns(a) }).catch(() => { if (live) setAns(null) })
    ask()
    const id = window.setInterval(ask, 5000)
    return () => { live = false; window.clearInterval(id) }
  }, [on])
  const disc = status?.sun
  if (!on || !ans || !disc) return null
  const u = Math.max(W, H) / 560
  const r = disc.radius
  const at = (e: number, n: number): [number, number] => { const [dx, dy] = toScreen(ans.orientation.north_deg, ans.orientation.mirrored, e, n); return [disc.pos.x + dx * r, disc.pos.y + dy * r] }
  const inside = (p: [number, number]) => p[0] >= 0 && p[0] <= W && p[1] >= 0 && p[1] <= H
  // labels never overlap: two moons close together (Io and Ganymede near elongation) get their labels stacked, the lower one pushed down a line
  const labelY = new Map<string, number>()
  const placed: [number, number][] = []
  for (const m of [...ans.moons].sort((a, b) => at(a.east_radii, a.north_radii)[1] - at(b.east_radii, b.north_radii)[1])) {
    const p = at(m.east_radii, m.north_radii)
    let y = p[1] + 16 * u
    while (placed.some(([x0, y0]) => Math.abs(x0 - p[0]) < 90 * u && Math.abs(y0 - y) < 14 * u)) y += 14 * u
    placed.push([p[0], y]); labelY.set(m.name, y)
  }
  return (
    <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio={t('liveview.xmidymid_meet')} className="coll-overlay moons-overlay" data-testid="moons-overlay" aria-hidden="true">
      {ans.moons.map((m) => {
        const p = at(m.east_radii, m.north_radii)
        const hidden = m.state === 'behind' || m.state === 'eclipsed'
        const sh = m.shadow ? at(m.shadow.east_radii, m.shadow.north_radii) : null
        const label = m.state === 'transit' ? t('overlay.moon_transit', { name: m.name }) : m.state === 'behind' ? t('overlay.moon_behind', { name: m.name }) : m.state === 'eclipsed' ? t('overlay.moon_eclipsed', { name: m.name }) : m.name
        if (!inside(p)) {
          // an arrow on the edge toward a moon out of the frame
          const dx = p[0] - disc.pos.x, dy = p[1] - disc.pos.y, len = Math.hypot(dx, dy) || 1
          const k = Math.min(dx > 0 ? (W - 24 * u - disc.pos.x) / dx : dx < 0 ? (24 * u - disc.pos.x) / dx : Infinity, dy > 0 ? (H - 24 * u - disc.pos.y) / dy : dy < 0 ? (24 * u - disc.pos.y) / dy : Infinity)
          const ax = disc.pos.x + dx * k, ay = disc.pos.y + dy * k, ux = dx / len, uy = dy / len
          return (
            <g key={m.name} data-testid={`moon-${m.name}`} data-state="outside" opacity={hidden ? 0.5 : 1}>
              <path d={`M${ax + ux * 10 * u} ${ay + uy * 10 * u}L${ax - uy * 6 * u} ${ay + ux * 6 * u}L${ax + uy * 6 * u} ${ay - ux * 6 * u}Z`} style={{ fill: 'var(--fg)' }} />
              <text x={ax - ux * 30 * u} y={ay - uy * 30 * u + 4 * u} fontSize={12 * u} textAnchor="middle" style={{ fill: 'var(--fg)', stroke: 'var(--bg)' }} strokeWidth={3 * u} paintOrder="stroke">{label}</text>
            </g>
          )
        }
        const left = p[0] < disc.pos.x
        return (
          <g key={m.name} data-testid={`moon-${m.name}`} data-state={m.state}>
            {sh && <circle cx={sh[0]} cy={sh[1]} r={3 * u} style={{ fill: 'var(--bg)', stroke: 'var(--fg)' }} strokeWidth={u} data-testid={`shadow-${m.name}`} />}
            <circle cx={p[0]} cy={p[1]} r={6 * u} fill="none" style={{ stroke: 'var(--fg)' }} strokeWidth={1.2 * u} strokeDasharray={hidden ? `${2 * u} ${2 * u}` : undefined} opacity={hidden ? 0.6 : 1} />
            {/* the label sits beside the moon, away from the disc, below it so that two moons on one line do not collide */}
            <text x={p[0] + (left ? -9 : 9) * u} y={labelY.get(m.name) ?? p[1] + 16 * u} fontSize={12 * u} textAnchor={left ? 'end' : 'start'} style={{ fill: 'var(--fg)', stroke: 'var(--bg)' }} strokeWidth={3 * u} paintOrder="stroke" opacity={hidden ? 0.6 : 1}>{label}</text>
          </g>
        )
      })}
      <text x={12 * u} y={H - 12 * u} fontSize={11 * u} style={{ fill: 'var(--fg)', stroke: 'var(--bg)' }} strokeWidth={3 * u} paintOrder="stroke" data-testid="moons-overlay-note">{t('overlay.dev_note', { source: ans.orientation.source })}</text>
    </svg>
  )
}
