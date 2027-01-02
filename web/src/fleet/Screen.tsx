// All scopes (mockups 02 and 03): a card per scope, what needs a person first; on a wide screen, one lane per scope on one time axis; and the
// alerts of every box. Nothing moves from here (ADR 0093).
import { useState } from 'react'
import { t, tr } from '../i18n'
import { AddScope, pendingAdd } from './AddScope'
import { Box, byNeed, scopesElsewhere, scopesOf, useFleet } from './store'
import { BetaBadge } from './Beta'
import { Card, Line, lineOf, problemText, scopeOf, stateTone, stateWord } from './Card'
import { idOf, manageable, useNights } from './nights'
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
        const silent = !!b.problem && b.problem !== 'unpaired'
        const end = r?.ended_unix ?? (silent ? heard : now)
        return (
          <div className="fleet-lane" key={b.peer?.box_id ?? 'home'}>
            <span>{scopeOf(b)}</span>
            <div className="fleet-axis">
              {r && <i className="ran" style={span(r.started_unix, end)} title={r.plan} />}
              {r?.waiting_until_unix ? <i className="hatched" style={span(now, r.waiting_until_unix)} /> : null}
              {silent && <i className="hatched" style={span(heard, now)} />}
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
  // `at`: a box that is already in the list, for which this browser only needs a key
  const [adding, setAdding] = useState<{ at?: string } | null>(() => (pendingAdd() ? {} : null))
  const all = byNeed(scopesOf(boxes))
  // the same computer at another address has the keys, not this page (they belong to one page address): say where, with a link
  const elsewhere = scopesElsewhere(all)
  const shown = elsewhere ? all.filter((b) => !(b.peer && elsewhere.ids.has(b.peer.box_id))) : all
  // a computer with no night to draw is one line, below the cards (mockup 02's "Other scopes")
  const nights = useNights(manageable(shown).filter((b) => !!b.glance))
  const now = Date.now() / 1000
  const kinds = new Map(shown.map((b) => [idOf(b), lineOf(b, nights.get(idOf(b)), now)] as const))
  const list = shown.filter((b) => !kinds.get(idOf(b)))
  const lines = shown.filter((b) => kinds.get(idOf(b)))
  return (
    <div className="fleet-screen" data-testid="fleet-screen" data-scrolls="">
      {elsewhere && (
        <p className="fleet-elsewhere" data-testid="fleet-elsewhere" role="note">
          {t('fleet.elsewhere', { address: elsewhere.address.replace(/^https?:\/\//, '') })} <a href={`${elsewhere.address}/#fleet`} data-testid="fleet-elsewhere-link">{t('fleet.elsewhere_go')}</a>
        </p>
      )}
      <div className="fleet-cards">
        {list.map((b) => <Card key={b.peer?.box_id ?? 'home'} box={b} onPair={(at) => setAdding({ at })} />)}
        <button type="button" className="fleet-add" data-testid="fleet-add-open" onClick={() => setAdding({})}>{t('fleet.add')} <BetaBadge /></button>
      </div>
      {lines.length > 0 && (
        <section className="fleet-others" data-testid="fleet-others" aria-label={t('fleet.others')}>
          <h3>{t('fleet.others')}</h3>
          <ul className="fleet-lines">{lines.map((b) => <Line key={idOf(b)} box={b} kind={kinds.get(idOf(b))!} />)}</ul>
        </section>
      )}
      <Lanes boxes={list} />
      {adding && <AddScope at={adding.at} onClose={() => setAdding(null)} />}
    </div>
  )
}

/** The alerts of every box, each naming its scope. */
export function FleetAlerts() {
  const boxes = useFleet(true)
  const rows = byNeed(boxes).flatMap((b) => [
    ...(b.problem && b.problem !== 'unpaired' ? [{ b, level: 'warning', text: problemText(b.problem, scopeOf(b)) }] : []),
    ...(b.glance?.alerts ?? []).map((a) => ({ b, level: a.level, text: tr(a.key, a.params, a.text) })),
  ])
  return (
    <ul className="fleet-alerts" data-testid="fleet-alerts" data-scrolls="">
      {rows.length === 0 && <li className="hint-text">{t('fleet.no_alerts')}</li>}
      {rows.map((r, i) => <li key={i} className={r.level}><b>{scopeOf(r.b)}</b> {r.text}</li>)}
    </ul>
  )
}
