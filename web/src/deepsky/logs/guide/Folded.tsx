import type { ReactNode } from 'react'
import { t } from '../../../i18n'
import { formatTime } from '../../../timeofday'
import { LaneIcon } from '../icons'
import { timeOf } from '../Story'
import type { GEvent, GStretch, Ref } from './model'

const HOUR = 3600_000
const hhmm = (ms: number) => formatTime(new Date(ms), { hour: '2-digit', minute: '2-digit' })

/** The words of a stretch's time range: "Guiding 19:02 – 22:38", or "… – now" while it is still being written. */
export const rangeText = (s: GStretch): string => (s.open || s.end_ms == null
  ? t('deepsky.ga_log.pop_title_open', { from: hhmm(s.start_ms) })
  : t('deepsky.ga_log.pop_title', { from: hhmm(s.start_ms), to: hhmm(s.end_ms) }))

/** The timeline folded to its Guiding lane while a stretch is read (visual mockup 02-over-time): the stretches of the night, the one being read is the bracket. */
export function Folded({ stretches, sel, pick, shown, events, now, tools, title }: {
  stretches: { file: string; id: string; s: GStretch }[]; sel: Ref; pick: (r: Ref) => void
  /** the part of the stretch on the plot (the zoom), else null */
  shown: [number, number] | null; events: GEvent[]; now: number; tools: ReactNode; title: string
}) {
  const end = (s: GStretch) => s.end_ms ?? (s.open ? now : s.start_ms)
  const a = Math.floor(Math.min(...stretches.map((x) => x.s.start_ms)) / HOUR) * HOUR
  const b = Math.max(Math.ceil(Math.max(...stretches.map((x) => end(x.s))) / HOUR) * HOUR, a + HOUR)
  const at = (ms: number) => Math.min(Math.max((ms - a) / (b - a), 0), 1) * 100
  const span = (from: number, to: number) => ({ left: `${at(from).toFixed(2)}%`, width: `${Math.max(at(to) - at(from), 0.5).toFixed(2)}%` })
  const step = (b - a) / HOUR > 10 ? 2 : 1
  const ticks: number[] = []
  for (let x = a; x <= b; x += step * HOUR) ticks.push(x)
  const cur = stretches.find((x) => x.file === sel.file && x.id === sel.id)
  return (
    <section className="lg-card lg-timeline lg-folded" data-testid="ga-folded" aria-label={t('deepsky.ga_log.folded_aria')}>
      <header className="lg-head"><h3>{title}</h3>{tools}</header>
      <div className="lg-lanes">
        <div className="lg-lane" data-lane="guiding"><span className="lg-lane-name"><LaneIcon lane="guiding" />{t('deepsky.logs.lane_guiding')}</span>
          <div className="lg-track">
            {stretches.map((x) => {
              const on = x.file === sel.file && x.id === sel.id
              const label = rangeText(x.s)
              return <button key={`${x.file}-${x.id}`} type="button" className={`lg-stretch${x.s.rms_arcsec != null && x.s.rms_arcsec > 1 ? ' high' : ''}`} data-testid="ga-band" data-stretch={x.id} aria-current={on ? 'true' : undefined} style={span(x.s.start_ms, end(x.s))} title={label} aria-label={label} onClick={() => pick({ file: x.file, id: x.id })} />
            })}
            {cur && <span className="gx-bracket" data-testid="ga-bracket" style={span(cur.s.start_ms, end(cur.s))}><i className="h l" /><i className="h r" /></span>}
            {cur && shown && <span className="gx-shown" data-testid="ga-shown" style={span(shown[0], shown[1])} />}
            {cur && events.filter((e) => e.kind === 'dither').map((e) => <span key={e.t_ms} className="gx-dither" style={{ left: `${at(e.t_ms).toFixed(2)}%` }} aria-hidden="true">◇</span>)}
          </div>
        </div>
        <div className="lg-axis"><span /><div className="lg-track">{ticks.map((x) => <b key={x} style={{ left: `${at(x).toFixed(2)}%` }}>{timeOf(x)}</b>)}</div></div>
        {stretches.some((x) => x.s.open) && now >= a && now <= b && (
          <div className="lg-over" aria-hidden="true"><span /><div className="lg-track"><span className="lg-now" style={{ left: `${at(now)}%` }} /></div></div>
        )}
      </div>
    </section>
  )
}
