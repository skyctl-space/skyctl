import type { Status } from '../api'
import { t } from '../i18n'

type Sweep = NonNullable<Status['star_focus']>

/** The size of the stars against the focuser position: a curve that comes down to a minimum. No axis text: the table beside it has the numbers. */
export function StarCurve({ points, best }: { points: Sweep['points']; best: number | null }) {
  if (points.length < 2) return null
  const xs = points.map((p) => p[0]), ys = points.map((p) => p[1])
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const px = (x: number) => 6 + (x1 > x0 ? ((x - x0) / (x1 - x0)) * 188 : 94)
  const py = (y: number) => 54 - (y1 > y0 ? ((y - y0) / (y1 - y0)) * 48 : 24)
  return (
    <svg className="vcurve" viewBox="0 0 200 60" role="img" aria-label={t('deepsky.focus_curve')} data-testid="ds-focus-curve">
      <polyline fill="none" stroke="currentColor" strokeWidth="1.5" points={points.map((p) => `${px(p[0])},${py(p[1])}`).join(' ')} />
      {points.map((p) => <circle key={p[0]} cx={px(p[0])} cy={py(p[1])} r="2.5" fill="currentColor" />)}
      {best !== null && <line x1={px(best)} x2={px(best)} y1="2" y2="58" stroke="currentColor" strokeDasharray="3 3" />}
    </svg>
  )
}

