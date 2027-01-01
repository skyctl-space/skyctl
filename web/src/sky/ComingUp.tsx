import { useEffect, useState } from 'react'
import { fmtDate, t } from '../i18n'
import { ProfileId } from '../profile'
import { describe, EventRow, orderEvents, SkyEvent } from './eventWords'

/** The events of the next eight weeks (`GET /api/sky/events`), read once when the list opens. `null` while it loads, `[]` with no site or no answer. */
export function useEvents(days = 56): SkyEvent[] | null {
  const [events, setEvents] = useState<SkyEvent[] | null>(null)
  useEffect(() => {
    const ctl = new AbortController()
    fetch(`/api/sky/events?days=${days}`, { signal: ctl.signal })
      .then((r) => (r.ok ? r.json() : { events: [] }))
      .then((j: { events?: SkyEvent[] }) => { if (!ctl.signal.aborted) setEvents(j.events ?? []) })
      .catch(() => { if (!ctl.signal.aborted) setEvents([]) })
    return () => ctl.abort()
  }, [days])
  return events
}

const dayOf = (unix: number, tz?: string) => {
  const at = new Date(unix * 1000)
  const f = (zone?: string) => ({ d: fmtDate(at, { timeZone: zone, day: 'numeric', month: 'short' }), w: fmtDate(at, { timeZone: zone, weekday: 'short' }) })
  try { return f(tz) } catch { return f() }
}

/**
 * Coming up (#1389): eight rows, the profile orders them and none is left out of the data (ADR 0021). A row is a button: what it does is the caller's
 * (the night picker sets the plan's night; the Sky sheet moves the map's time). `disabled` greys every row with its reason written above.
 */
export function ComingUp({ events, profile, tz, onPick, rowsOf, disabledWhy, onMap = false, testid = 'coming-up' }: {
  events: SkyEvent[] | null; profile: ProfileId; tz?: string; onPick: (row: EventRow) => void; rowsOf?: (r: EventRow) => boolean; disabledWhy?: string | null; /** a tap moves the map's time (the Sky sheet) rather than the plan's night */ onMap?: boolean; testid?: string
}) {
  const rows = orderEvents(profile, events ?? []).map((e) => describe(e, tz)).filter((r) => (rowsOf ? rowsOf(r) : true))
  return (
    <section className="cu" data-testid={testid} aria-label={t('coming.title')}>
      <h4 className="cu-head">{t('coming.title')}</h4>
      <p className="hint-text cu-sub">{t(onMap ? 'coming.subtitle_map' : 'coming.subtitle')}</p>
      {events === null && <p className="hint-text" role="status">{t('coming.loading')}</p>}
      {events !== null && rows.length === 0 && <p className="hint-text" data-testid="coming-none">{t('coming.none')}</p>}
      {disabledWhy && <p className="hint-text" data-why="">{disabledWhy}</p>}
      <ul className="cu-list">
        {rows.map((r) => {
          const { d, w } = dayOf(r.t, tz)
          return (
            <li key={r.key}>
              <button type="button" className={`cu-row${r.dim ? ' dim' : ''}`} data-testid="coming-row" data-kind={r.kind} data-night={r.night} data-t={r.t} disabled={!!disabledWhy} onClick={() => onPick(r)}>
                <span className="cu-date"><b>{d}</b><small>{w}</small></span>
                <i className="cu-ic" data-k={r.kind} aria-hidden="true" />
                <span className="cu-what"><b>{r.title}</b><small>{r.sub}</small></span>
              </button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
