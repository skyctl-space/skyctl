import { useLayoutEffect, useRef, useState } from 'react'
import { t } from '../../i18n'
import { clock } from '../../sky/skyCard'
import type { Visibility } from '../../sky/skyApi'
import './plan.css'
import '../limits/limits.css'

const H = 96, PADL = 22, PADB = 14

/** Tonight's altitude through the night (`visibility.curve`: 25 points from sunset to sunrise) with the dark hours shaded, the lowest altitude the plan accepts as a dashed line, the time the plan images it as a band, its start as a mark and now as a mark. Numbers only: the words are the caption's. */
export function Curve({ v, minAlt, maxAlt, band, startAt, nowS, tz }: { v: Visibility; minAlt: number; maxAlt?: number | null; band: [number, number] | null; startAt: number | null; nowS: number | null; tz?: string }) {
  // the drawing is as wide as the card, one unit a pixel: a fixed width stretched to fit drew the numbers wide in a broad sheet
  const [W, setW] = useState(300)
  const box = useRef<HTMLElement>(null)
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const measure = () => { const w = Math.round(el.getBoundingClientRect().width); if (w > PADL + 40) setW(w) }
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  const pts = v.curve ?? []
  if (pts.length < 2) return null
  const t0 = pts[0][0], t1 = pts[pts.length - 1][0]
  const x = (s: number) => PADL + ((Math.min(Math.max(s, t0), t1) - t0) / (t1 - t0)) * (W - PADL - 2)
  const y = (a: number) => 2 + (1 - (Math.min(Math.max(a, 0), 90)) / 90) * (H - PADB - 4)
  const line = pts.map(([s, a]) => `${x(s).toFixed(1)},${y(a).toFixed(1)}`).join(' ')
  const mark = (s: number | null, cls: string, id: string) => s != null && s >= t0 && s <= t1 ? <line key={id} className={cls} x1={x(s)} x2={x(s)} y1={2} y2={H - PADB} data-testid={`plan-curve-${id}`} /> : null
  return (
    <figure className="plan-curve" data-testid="plan-curve" ref={box}>
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t('plan.card.curve')} preserveAspectRatio="none">
        {(v.dark_windows ?? []).map((w, i) => <rect key={i} className="pc-dark" x={x(w.start)} width={Math.max(0, x(w.end) - x(w.start))} y={2} height={H - PADB - 4} />)}
        {band && <rect className="pc-band" data-testid="plan-curve-band" x={x(band[0])} width={Math.max(0, x(band[1]) - x(band[0]))} y={2} height={H - PADB - 4} />}
        <line className="pc-min" x1={PADL} x2={W - 2} y1={y(minAlt)} y2={y(minAlt)} />
        {maxAlt != null && <line className="pc-max" x1={PADL} x2={W - 2} y1={y(maxAlt)} y2={y(maxAlt)} />}
        {/* with a horizon each point also says the ground along the object's way: a band under the curve, dashed where it hides */}
        {pts.some((p) => p[2] != null) && <polygon className="pc-ground" data-testid="plan-curve-ground" points={`${x(t0)},${y(0)} ${pts.map((p) => `${x(p[0]).toFixed(1)},${y(p[2] ?? 0).toFixed(1)}`).join(' ')} ${x(t1)},${y(0)}`} />}
        {pts.some((p) => p[2] != null)
          ? pts.slice(1).map((p, i) => <line key={i} className={p[1] < (p[2] ?? 0) ? 'pc-line pc-hidden' : 'pc-line'} x1={x(pts[i][0])} y1={y(pts[i][1])} x2={x(p[0])} y2={y(p[1])} />)
          : <polyline className="pc-line" points={line} fill="none" />}
        {mark(startAt, 'pc-start', 'start')}
        {mark(nowS, 'pc-now', 'now')}
        <text className="pc-axis" x={PADL - 3} y={y(0) + 3} textAnchor="end">0</text>
        <text className="pc-axis" x={PADL - 3} y={y(60) + 3} textAnchor="end">60</text>
        <text className="pc-axis" x={PADL} y={H - 2}>{clock(t0, tz)}</text>
        <text className="pc-axis" x={W - 2} y={H - 2} textAnchor="end">{clock(t1, tz)}</text>
      </svg>
      <figcaption><details className="plan-curve-legend" data-testid="plan-curve-legend"><summary aria-label={t('plan.card.curve_legend')}>{'\u24d8'}</summary><p className="hint-text">{t('plan.card.curve_note')}</p></details></figcaption>
    </figure>
  )
}
