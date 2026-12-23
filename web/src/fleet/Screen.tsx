// All scopes (mockups 02 and 03): a card per scope, what needs a person first; on a wide screen, one lane per scope on one time axis; and the
// alerts of every box. Nothing moves from here (ADR 0093).
import { useState } from 'react'
import { t, tr } from '../i18n'
import { AddScope, pendingAdd } from './AddScope'
import { Box, byNeed, useFleet } from './store'
import { Card, scopeOf, stateTone, stateWord } from './Card'
import './fleet.css'

/** Tonight, every scope: the run of each box on one time axis; what is waited for is hatched, a silent box is hatched from when it was last heard. */
function Lanes({ boxes }: { boxes: Box[] }) {
  const now = Date.now() / 1000
  const runs = boxes.flatMap((b) => (b.glance?.run ? [b.glance.run] : []))
  if (!runs.length) return null
  const from = Math.min(now - 3600, ...runs.map((r) => r.started_unix))
  const to = Math.max(now + 1800, ...runs.map((r) => r.waiting_until_unix ?? 0))
  const at = (u: number) => `${(Math.min(1, Math.max(0, (u - from) / (to - from))) * 100).toFixed(2)}%`
  const span = (a: number, b: number) => ({ left: at(a), width: `calc(${at(b)} - ${at(a)})` })
  return (
    <section className="fleet-lanes" aria-label={t('fleet.lanes')}>
      <h3>{t('fleet.lanes')}</h3>
      {boxes.map((b) => {
        const r = b.glance?.run
        const heard = b.seen ? b.seen / 1000 : from
        const end = r?.ended_unix ?? (b.problem ? heard : now)
        return (
          <div className="fleet-lane" key={b.peer?.box_id ?? 'home'}>
            <span>{scopeOf(b)}</span>
            <div className="fleet-axis">
              {r && <i className="ran" style={span(r.started_unix, end)} title={r.plan} />}
              {r?.waiting_until_unix ? <i className="hatched" style={span(now, r.waiting_until_unix)} /> : null}
              {b.problem && <i className="hatched" style={span(heard, now)} />}
              {stateTone(b) === 'need' && <i className="mark" style={{ left: at(now) }} />}
              <i className="now" style={{ left: at(now) }} />
            </div>
            <small>{stateWord(b)}</small>
          </div>
        )
      })}
    </section>
  )
}

export function FleetScreen() {
  const boxes = useFleet(true, true)
  const [adding, setAdding] = useState(() => !!pendingAdd())
  const list = byNeed(boxes)
  return (
    <div className="fleet-screen" data-testid="fleet-screen" data-scrolls="">
      <div className="fleet-cards">
        {list.map((b) => <Card key={b.peer?.box_id ?? 'home'} box={b} />)}
        <button type="button" className="fleet-add" data-testid="fleet-add-open" onClick={() => setAdding(true)}>{t('fleet.add')}</button>
      </div>
      <Lanes boxes={list} />
      {adding && <AddScope onClose={() => setAdding(false)} />}
    </div>
  )
}

/** The alerts of every box, each naming its scope. */
export function FleetAlerts() {
  const boxes = useFleet(true)
  const rows = byNeed(boxes).flatMap((b) => [
    ...(b.problem ? [{ b, level: 'warning', text: t(`fleet.problem_${b.problem}`) }] : []),
    ...(b.glance?.alerts ?? []).map((a) => ({ b, level: a.level, text: tr(a.key, a.params, a.text) })),
  ])
  return (
    <ul className="fleet-alerts" data-testid="fleet-alerts" data-scrolls="">
      {rows.length === 0 && <li className="hint-text">{t('fleet.no_alerts')}</li>}
      {rows.map((r, i) => <li key={i} className={r.level}><b>{scopeOf(r.b)}</b> {r.text}</li>)}
    </ul>
  )
}
