// Tonight on a card (mockups 02 and 03): the dark hours as the axis, each target as a bar on it, the flips and autofocus runs as marks, and a line for
// now. Drawn from the plan's check of a computer this page can run (its own `GET /api/plans/:id/check`); a computer that is only watched has no plan
// to read, so its card keeps the numbered bars of its run. Nothing here moves anything.
import { t } from '../i18n'
import { targetColour } from '../deepsky/TargetDisc'
import { serverTime } from '../timeofday'
import '../deepsky/target.css'
import type { Glance } from './client'
import { barsOf, darkOf, type ScopeNight } from './nights'

/** Only a night near now is tonight's: a plan made for another date has no place on a card. */
const NEAR_S = 18 * 3600

/** Is there a night to draw for this one, near now? */
export function hasNight(night: ScopeNight | undefined, now: number): boolean {
  const dark = darkOf(night)
  return !!dark && barsOf(night).length > 0 && Math.abs(dark.a - now) < NEAR_S && dark.b > now - NEAR_S
}

export function NightAxis({ night, run, now }: { night: ScopeNight; run: Glance['run']; now: number }) {
  const dark = darkOf(night)!
  const bars = barsOf(night)
  const lines = night.check?.timeline ?? []
  const a = Math.min(dark.a, ...bars.map((x) => x.a))
  const b = Math.max(dark.b, ...bars.map((x) => x.b))
  const pct = (x: number) => Math.min(1, Math.max(0, (x - a) / (b - a))) * 100
  const span = (from: number, to: number) => ({ left: `${pct(from).toFixed(2)}%`, width: `${Math.max(0, pct(to) - pct(from)).toFixed(2)}%` })
  const local = (x: number) => lines.find((l) => l.t === x)?.t_local
  const ends = [night.check?.dark?.start.t_local, night.check?.dark?.end.t_local].map((x) => (x ? serverTime(x) : ''))
  const waiting = run?.waiting_until_unix && run.waiting_until_unix > now ? run.waiting_until_unix : null
  return (
    <div className="fleet-night" data-testid="fleet-night" role="img" aria-label={t('fleet.night_axis')}>
      <div className="fleet-night-axis">
        <i className="dark" style={span(dark.a, dark.b)} />
        {bars.map((x) => <b key={`${x.n}-${x.a}`} className="scope-bar" data-colour={targetColour(x.n)} style={span(x.a, x.b)} title={x.name}>{`${x.n} ${x.name}`}</b>)}
        {waiting && <i className="hatched" data-testid="fleet-night-hold" style={span(now, waiting)} />}
        {lines.filter((l) => l.kind === 'autofocus').map((l) => <i key={`af${l.t}`} className="af" data-testid="fleet-night-af" style={{ left: `${pct(l.t)}%` }} />)}
        {lines.filter((l) => l.kind === 'flip').map((l) => <i key={`fl${l.t}`} className="flip" data-testid="fleet-night-flip" title={t('fleet.mark_flip', { time: serverTime(local(l.t) ?? '') })} style={{ left: `${pct(l.t)}%` }} />)}
        {now >= a && now <= b && <i className="now" data-testid="fleet-night-now" style={{ left: `${pct(now)}%` }} />}
      </div>
      <div className="fleet-night-hours" aria-hidden="true"><span>{ends[0]}</span><span>{ends[1]}</span></div>
    </div>
  )
}
