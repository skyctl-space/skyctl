import { useRef, useState } from 'react'
import { t } from '../../../i18n'
import { timeOf } from '../Story'
import { plotLimit, segmentStarts, settlingRuns, timeTicks, type Analysis, type GEvent, type Unit } from './model'

/** The marks above the plot: a shape with its word (the colour is never the only sign). */
const MARK: Record<string, { glyph: string; warn?: boolean }> = {
  dither: { glyph: '◇' }, calibration_in_force: { glyph: '⊕' }, flip: { glyph: '⇄' }, stars_lost: { glyph: '▲', warn: true }, camera_lost: { glyph: '▲', warn: true },
}
export const marksOf = (events: GEvent[]): GEvent[] => events.filter((e) => MARK[e.kind])

const W = 1000, H = 200
/** RA and Dec error over time (visual mockup 02-over-time, frame 1): two lines on the guider's axes, settling shaded, the events as marks above; a drag zooms. */
export function OverTime({ a, unit, picked, pick, zoom, canZoomIn, focus }: {
  a: Analysis; unit: Unit; picked: GEvent | null; pick: (e: GEvent | null) => void
  /** The moment of the finding being shown, outlined on the plot. */
  focus?: [number, number] | null
  zoom: (from: number, to: number) => void; canZoomIn: boolean
}) {
  const cols = a.series?.columns ?? []
  const box = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<[number, number] | null>(null)
  const scale = unit === 'arcsec' ? (a.pixel_scale_arcsec ?? 1) : 1
  const rms = (unit === 'arcsec' ? a.summary.rms_arcsec : a.summary.rms_px)?.total ?? null
  if (cols.length < 2) return <p className="hint-text" role="status" data-testid="ga-empty">{t('deepsky.ga_log.plot_empty')}</p>
  const d0 = cols[0].t_ms, d1 = cols[cols.length - 1].t_ms
  const lim = plotLimit(cols, scale, rms)
  const x = (ms: number) => ((ms - d0) / (d1 - d0)) * 100
  const y = (px: number) => H / 2 - Math.max(-1, Math.min(1, (px * scale) / lim)) * (H / 2)
  const line = (lo: 'ra_min' | 'dec_min', hi: 'ra_max' | 'dec_max') => {
    const starts = segmentStarts(cols)
    return starts.map((s, k) => {
      const end = starts[k + 1] ?? cols.length
      const pts: string[] = []
      for (let i = s; i < end; i++) {
        const c = cols[i], px = (x(c.t_ms) * W) / 100
        pts.push(`${px.toFixed(1)},${y(c[hi]).toFixed(1)}`)
        if (c[lo] !== c[hi]) pts.push(`${px.toFixed(1)},${y(c[lo]).toFixed(1)}`)
      }
      return pts.length > 1 ? `M${pts.join('L')}` : `M${pts[0]}l0.1,0`
    }).join('')
  }
  const runs = settlingRuns(cols)
  const axis = (sign: string, v: number) => t(unit === 'arcsec' ? 'deepsky.ga_log.axis_arcsec' : 'deepsky.ga_log.axis_px', { sign, value: String(Number(v.toPrecision(3))) })
  const marks = marksOf(a.events).filter((e) => e.t_ms >= d0 && e.t_ms <= d1)
  const ticks = timeTicks(d0, d1, 7)
  const frac = (clientX: number) => { const r = box.current!.getBoundingClientRect(); return Math.min(1, Math.max(0, (clientX - r.left) / r.width)) }
  const done = () => {
    if (drag && box.current && Math.abs(drag[1] - drag[0]) * box.current.getBoundingClientRect().width >= 12) {
      const [lo, hi] = [Math.min(...drag), Math.max(...drag)]
      zoom(d0 + lo * (d1 - d0), d0 + hi * (d1 - d0))
    }
    setDrag(null)
  }
  return (
    <div className="gx-plot-wrap">
      <div className="gx-marks" data-testid="ga-marks">
        {marks.map((e) => (
          <button key={`${e.t_ms}-${e.kind}-${e.frame}`} type="button" className={`gx-mark${MARK[e.kind].warn ? ' warn' : ''}`} data-testid="ga-mark" data-kind={e.kind} aria-pressed={picked?.t_ms === e.t_ms && picked.kind === e.kind}
            style={{ left: `${x(e.t_ms).toFixed(2)}%` }} title={`${timeOf(e.t_ms)} ${e.text}`} aria-label={`${timeOf(e.t_ms)} ${e.text}`} onClick={() => pick(picked?.t_ms === e.t_ms && picked.kind === e.kind ? null : e)}>{MARK[e.kind].glyph}</button>
        ))}
      </div>
      <div className="gx-plot" ref={box} data-testid="ga-plot" data-limit={lim} data-from={d0} data-to={d1} data-columns={cols.length} role="img" aria-label={t('deepsky.ga_log.plot_label')}
        onPointerDown={(e) => { if (e.button !== 0) return; e.currentTarget.setPointerCapture(e.pointerId); const f = frac(e.clientX); setDrag([f, f]) }}
        onPointerMove={(e) => { if (drag) setDrag([drag[0], frac(e.clientX)]) }} onPointerUp={done} onPointerCancel={() => setDrag(null)}>
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
          {runs.map(([from, to]) => <rect key={from} className="gx-settle" data-testid="ga-settle" x={(x(from) * W) / 100} width={Math.max(((x(to) - x(from)) * W) / 100, 2)} y="0" height={H} />)}
          {focus && focus[1] >= d0 && focus[0] <= d1 && <rect className="gx-focus" data-testid="ga-focus" x={(x(Math.max(focus[0], d0)) * W) / 100} width={Math.max(((x(Math.min(focus[1], d1)) - x(Math.max(focus[0], d0))) * W) / 100, 4)} y="0" height={H} />}
          <path className="gx-grid" d={`M0 ${H / 2}H${W}`} />
          <path className="gx-grid dotted" d={`M0 ${H / 4}H${W}M0 ${(3 * H) / 4}H${W}`} />
          <path className="gx-line dec" d={line('dec_min', 'dec_max')} />
          <path className="gx-line ra" d={line('ra_min', 'ra_max')} />
          {picked && <path className="gx-cursor" d={`M${(x(picked.t_ms) * W) / 100} 0V${H}`} />}
        </svg>
        <span className="gx-y top">{axis('+', lim)}</span><span className="gx-y mid">{axis('', 0)}</span><span className="gx-y bottom">{axis('−', lim)}</span>
        {drag && <span className="gx-dragbox" style={{ left: `${Math.min(...drag) * 100}%`, width: `${Math.abs(drag[1] - drag[0]) * 100}%` }} />}
      </div>
      <div className="gx-xaxis" aria-hidden="true">{ticks.map((ms) => <b key={ms} style={{ left: `${x(ms).toFixed(2)}%` }}>{timeOf(ms)}</b>)}</div>
      <p className="gx-readout hint-text" role="status" data-testid="ga-readout">
        {picked ? t('deepsky.ga_log.mark_read', { time: timeOf(picked.t_ms), text: picked.text }) : canZoomIn ? t('deepsky.ga_log.drag_hint') : ''}
      </p>
    </div>
  )
}
