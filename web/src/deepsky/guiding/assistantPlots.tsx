// The Guiding Assistant's pictures: the drift over time, the star's places, the Dec backlash as a line, and the polar error. Shapes and dashes tell the
// series apart, not colour alone (the red theme has one).
import type { AssistTracePoint } from '../../api'
import { t } from '../../i18n'

const W = 440

/** RA solid and Dec dashed over the whole measurement, with the Dec drift so far dotted on to its end. */
export function DriftPlot({ samples, seconds, drift }: { samples: [number, number, number][]; seconds: number; drift: number | null }) {
  const H = 120
  const range = Math.max(4, Math.ceil(Math.max(0, ...samples.map((s) => Math.max(Math.abs(s[1]), Math.abs(s[2]))))))
  const x = (s: number) => 4 + ((W - 8) * Math.min(s, seconds)) / Math.max(seconds, 1)
  const y = (v: number) => H / 2 - (Math.max(-range, Math.min(range, v)) / range) * (H / 2 - 8)
  const line = (i: 1 | 2) => samples.map((s) => `${x(s[0]).toFixed(1)},${y(s[i]).toFixed(1)}`).join(' ')
  const last = samples.length ? samples[samples.length - 1] : null
  const mean = samples.length ? samples.reduce((a, s) => a + s[2], 0) / samples.length : 0
  const mid = samples.length ? samples.reduce((a, s) => a + s[0], 0) / samples.length : 0
  const trend = (s: number) => mean + ((drift ?? 0) / 60) * (s - mid)
  return (
    <div className="ga-plot">
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={t('deepsky.ga.plot_drift')} data-testid="ga-drift">
        <line className="ga-zero" x1="0" x2={W} y1={H / 2} y2={H / 2} />
        {drift != null && <line className="ga-trend" x1={x(0)} y1={y(trend(0))} x2={x(seconds)} y2={y(trend(seconds))} />}
        <polyline className="ga-ra" points={line(1)} />
        <polyline className="ga-dec" points={line(2)} />
        {last && <line className="ga-now" x1={x(last[0])} x2={x(last[0])} y1="0" y2={H} />}
      </svg>
      <span className="ga-range">{t('deepsky.ga.range', { range })}</span>
    </div>
  )
}

/** The places with the straight drift taken out, so that the picture shows the star's own dance (the drift has a picture of its own). */
function still(dots: [number, number][]): [number, number][] {
  const n = dots.length
  if (n < 3) return dots
  const mi = (n - 1) / 2
  const fit = (k: 0 | 1) => {
    const mean = dots.reduce((a, d) => a + d[k], 0) / n
    const slope = dots.reduce((a, d, i) => a + (i - mi) * (d[k] - mean), 0) / dots.reduce((a, _, i) => a + (i - mi) * (i - mi), 0)
    return (i: number) => dots[i][k] - mean - slope * (i - mi)
  }
  const ra = fit(0), dec = fit(1)
  return dots.map((_, i) => [ra(i), dec(i)])
}

/** Where the star was, with rings at 1″ and 2″, or one ring at the min move. */
export function Dots({ dots, size, ring }: { dots: [number, number][]; size: number; ring?: number }) {
  const span = 2.5, h = size / 2, k = (h - 4) / span
  const at = (v: number) => Math.max(-span, Math.min(span, v)) * k
  return (
    <svg viewBox={`${-h} ${-h} ${size} ${size}`} width={size} height={size} aria-hidden="true" className="ga-dots">
      {ring == null && [1, 2].map((r) => <circle key={r} className="ring" r={r * k} />)}
      <path className="ring" d={`M${-h} 0H${h}M0 ${-h}V${h}`} />
      {still(dots).map(([ra, dec], i) => <circle key={i} className="dot" cx={at(ra)} cy={-at(dec)} r="1.7" />)}
      {ring != null && <circle className="move" r={ring * k} />}
    </svg>
  )
}

/** The star's Dec place step by step: clear, north, south. The dashed line is where it would be going south with no backlash; the gap is the backlash. */
export function BacklashPlot({ trace, small, lost }: { trace: AssistTracePoint[]; small?: boolean; lost?: number | null }) {
  const w = small ? 132 : W, H = small ? 74 : 170
  const pts = trace.filter((p) => p.leg !== 'return')
  if (pts.length < 2) return <div className={small ? 'ga-mini' : 'ga-plot tall'} />
  const top = Math.max(...pts.map((p) => p.dec_arcsec), 1), low = Math.min(...pts.map((p) => p.dec_arcsec), 0)
  const x = (i: number) => 8 + ((w - 16) * i) / Math.max(pts.length - 1, 1)
  const y = (v: number) => H - 18 - ((H - 30) * (v - low)) / (top - low || 1)
  const north = pts.map((p, i) => ({ p, i })).filter((q) => q.p.leg === 'north')
  const south = pts.map((p, i) => ({ p, i })).filter((q) => q.p.leg === 'south')
  const turn = north.length ? north[north.length - 1] : null
  const step = north.length > 1 ? (north[north.length - 1].p.dec_arcsec - north[0].p.dec_arcsec) / (north.length - 1) : 0
  const ideal = turn && south.length ? [`${x(turn.i)},${y(turn.p.dec_arcsec)}`, ...south.map((q, n) => `${x(q.i)},${y(turn.p.dec_arcsec - step * (n + 1))}`)].join(' ') : ''
  const label = (leg: AssistTracePoint['leg']) => { const at = pts.findIndex((p) => p.leg === leg); return at < 0 || small ? null : <text key={leg} x={x(at)} y={H - 4} className="ga-leg">{t(`deepsky.ga.leg_${leg}`)}</text> }
  return (
    <div className={small ? 'ga-mini' : 'ga-plot tall'}>
      <svg viewBox={`0 0 ${w} ${H}`} preserveAspectRatio="none" role="img" aria-label={t('deepsky.ga.plot_backlash')} data-testid={small ? 'ga-backlash-small' : 'ga-backlash'}>
        {ideal && <polyline className="ga-ideal" points={ideal} />}
        <polyline className="ga-dec solid" points={pts.map((p, i) => `${x(i).toFixed(1)},${y(p.dec_arcsec).toFixed(1)}`).join(' ')} />
        {(['clear', 'north', 'south'] as const).map(label)}
        {!small && turn && lost != null && lost > 0 && <text x={x(turn.i) - 8} y={14} textAnchor="end" className="ga-lost">{t('deepsky.ga.lost_here', { s: (lost / 1000).toFixed(1) })}</text>}
      </svg>
    </div>
  )
}

/** The pole and how far the mount's axis is from it (a picture of the number, not of the direction). */
export function PolePicture({ arcmin }: { arcmin: number | null }) {
  const r = arcmin == null ? 0 : Math.min(30, 4 + arcmin * 3)
  return (
    <svg viewBox="0 0 92 92" width="74" height="74" aria-hidden="true" className="ga-pole">
      <circle cx="46" cy="46" r="34" className="ring" />
      <circle cx="46" cy="46" r="3" className="pole" />
      {arcmin != null && <><path d={`M46 46l${r * 0.66} ${-r * 0.75}`} className="err" /><circle cx={46 + r * 0.66} cy={46 - r * 0.75} r="3" className="axis" /></>}
    </svg>
  )
}
