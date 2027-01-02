// Tonight, every scope (mockup 14-one-monitor): a lane per scope on one time axis under Monitor's panes. A scope this page can run is drawn from its
// plan's check (each target's hours); one it only watches from its run; a silent one is hatched from when it was last heard. Nothing moves from here.
import { useEffect, useState } from 'react'
import { t } from '../i18n'
import { clock } from '../sky/skyCard'
import { targetColour } from '../deepsky/TargetDisc'
import '../deepsky/target.css'
import { scopesOf, useFleet } from './store'
import { lineOf, scopeOf, stateWord } from './Card'
import { barsOf, darkOf, idOf, manageable, marksOf, useNights } from './nights'
import './fleet.css'

/** Only nights near now share the axis: a plan made for another date is not tonight's. */
const NEAR_S = 18 * 3600

export function EveryScope({ tz }: { tz?: string }) {
  const boxes = useFleet(true)
  const scopes = scopesOf(boxes).filter((b) => b.peer?.token !== '')
  const nights = useNights(manageable(scopes))
  const [, setTick] = useState(0)
  useEffect(() => { const h = window.setInterval(() => setTick((n) => n + 1), 30_000); return () => window.clearInterval(h) }, [])
  const now = Date.now() / 1000
  const rows = scopes.map((b) => {
    const night = nights.get(idOf(b))
    const dark = darkOf(night)
    const near = !!dark && Math.abs(dark.a - now) < NEAR_S
    const run = b.glance?.run && (b.glance.run.ended_unix ?? now) > now - NEAR_S ? b.glance.run : null
    // a solar, parked or idle computer has no night to draw: one line (mockup 14)
    const line = lineOf(b, night, now)
    return { b, night, marks: near && !line ? marksOf(night) : [], dark: near && !line ? dark : null, bars: near && !line ? barsOf(night) : [], run: line ? null : run, line }
  })
  const starts = rows.flatMap((r) => [r.dark?.a, r.run?.started_unix, ...r.bars.map((x) => x.a)]).filter((x): x is number => !!x)
  const ends = rows.flatMap((r) => [r.dark?.b, r.run?.waiting_until_unix, ...r.bars.map((x) => x.b)]).filter((x): x is number => !!x)
  const from = starts.length ? Math.min(...starts, now) - 900 : now - 3600
  const to = ends.length ? Math.max(...ends, now) + 900 : now + 8 * 3600
  const pct = (x: number) => Math.min(1, Math.max(0, (x - from) / (to - from))) * 100
  const span = (a: number, b: number) => ({ left: `${pct(a).toFixed(2)}%`, width: `${Math.max(0, pct(b) - pct(a)).toFixed(2)}%` })
  const step = to - from > 8 * 3600 ? 7200 : 3600
  const ticks: number[] = []
  for (let x = Math.ceil(from / 3600) * 3600; x < to; x += step) if (pct(x) > 3 && pct(x) < 96) ticks.push(x)
  return (
    <section className="every-scope" data-testid="every-scope" aria-label={t('fleet.lanes')}>
      <h3>{t('fleet.lanes')}</h3>
      {rows.map(({ b, bars, marks, run, line }) => {
        const silent = !!b.problem && b.problem !== 'unpaired'
        const heard = b.seen ? b.seen / 1000 : now
        return (
          <div className="fleet-lane" key={idOf(b)} data-testid="every-scope-lane" data-box={idOf(b)}>
            <span>{scopeOf(b)}</span>
            {line ? <div className="fleet-axis line" data-testid="every-scope-line"><em className="scope-none">{line === 'parked' ? t('fleet.state_parked') : stateWord(b)}</em></div> : <div className="fleet-axis">
              {bars.map((x) => <b key={`${x.n}-${x.a}`} className="scope-bar" data-colour={targetColour(x.n)} style={span(x.a, x.b)} title={x.name}>{`${x.n} ${x.name}`}</b>)}
              {!bars.length && run && <i className="ran" style={span(run.started_unix, run.ended_unix ?? (silent ? heard : now))} title={run.target ?? run.plan} />}
              {!bars.length && run?.waiting_until_unix ? <i className="hatched" style={span(now, run.waiting_until_unix)} /> : null}
              {marks.map((m, i) => <i key={`${m.kind}${i}`} className={m.kind} data-testid={`every-scope-${m.kind}`} title={m.text} style={{ left: `${pct(m.t)}%` }} />)}
              {silent && <i className="hatched" style={span(heard, Math.max(now, ...bars.map((x) => x.b)))} />}
              {!bars.length && !run && !silent && <em className="scope-none">{t('fleet.lane_nothing')}</em>}
              <i className="now" style={{ left: `${pct(now)}%` }} />
            </div>}
            <small>{silent && b.seen ? t('fleet.not_heard', { time: clock(heard, tz) }) : stateWord(b)}</small>
          </div>
        )
      })}
      {rows.some((r) => r.marks.length) && <p className="hint-text fleet-key" data-testid="every-scope-key">{t('fleet.key_marks')}</p>}
      <div className="fleet-lane" aria-hidden="true"><span /><div className="scope-ticks">{ticks.map((x) => <i key={x} style={{ left: `${pct(x)}%` }}>{clock(x, tz)}</i>)}</div><small /></div>
    </section>
  )
}
