import { useCallback, useEffect, useState } from 'react'
import { t } from '../i18n'
import { openSettings } from '../boxsettings/route'
import { selectSky } from './route'
import { Problem, tonightRoute, TonightAnswer } from './skyApi'
import { formatTime } from '../timeofday'

/**
 * Tonight for the deep-sky profile (milestone I10, route I4): the objects up long enough in the dark, ranked by the server. A row opens the card and
 * moves nothing. Without a site the server answers `site: null` with a reason key: it is the greyed reason, with the way to fix it. Asked only when the tab is shown.
 */
type Load = { s: 'loading' } | { s: 'ok'; a: TonightAnswer } | { s: 'problem'; p: Problem }

export function TonightList({ tz, onPick = selectSky }: { tz?: string; /** what a row does; inside the Sky sheet it chooses the object there */ onPick?: (id: string) => void }) {
  const [load, setLoad] = useState<Load>({ s: 'loading' })
  const [again, setAgain] = useState(0)
  useEffect(() => {
    const ctl = new AbortController()
    setLoad({ s: 'loading' })
    void tonightRoute(ctl.signal).then((r) => {
      if (ctl.signal.aborted) return
      if (r.ok) setLoad({ s: 'ok', a: r.value })
      else if (r.problem.kind !== 'aborted') setLoad({ s: 'problem', p: r.problem })
    })
    return () => ctl.abort()
  }, [again])
  const retry = useCallback(() => setAgain((n) => n + 1), [])
  const at = (unix: number) => {
    const f = (zone?: string) => formatTime(new Date(unix * 1000), { hour: '2-digit', minute: '2-digit', timeZone: zone })
    try { return f(tz) } catch { return f() }
  }

  if (load.s === 'loading') return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  if (load.s === 'problem') {
    const p = load.p
    const note = p.kind === 'recording' ? [t('sky.waits.title'), t('sky.waits.text')] : p.kind === 'no_data' ? [t('sky.no_data.title'), t('sky.no_data.text')] : p.kind === 'busy' ? [t('sky.busy.title'), t('sky.busy.text', { seconds: p.retryS })] : [t('sky.failed'), '']
    return <div className="needs sky-note" role="status" data-testid="sky-tonight-problem"><b>{note[0]}</b>{note[1] && <p>{note[1]}</p>}<div className="btnrow"><button type="button" onClick={retry}>{t('sky.lists.retry')}</button></div></div>
  }
  const a = load.a
  if (!a.site) {
    return (
      <div className="needs sky-note" role="note" data-testid="sky-tonight-nosite">
        <b>{t('sky.tonight.title')}</b><p>{a.reason_key === 'error.sky.no_site' ? t('srv.error.sky.no_site') : t('sky.solar.no_site')}</p>
        <div className="btnrow"><button type="button" onClick={() => openSettings('site')}>{t('sky.nosite.open')}</button></div>
      </div>
    )
  }
  if (!a.objects.length) return <div className="sky-empty" data-testid="sky-tonight-none"><b>{t('sky.tonight.none_title')}</b><p>{t('sky.tonight.none_text')}</p></div>
  return (
    <div className="sky-tonight" data-testid="sky-tonight">
      <h3 className="sky-h">{t('sky.tonight.title')}</h3>
      <ul className="sky-results">
        {a.objects.map((o) => {
          const bits = [
            o.best_time != null ? t('sky.tonight.best', { time: at(o.best_time) }) : null,
            o.max_alt_deg != null ? t('sky.tonight.alt', { alt: Math.round(o.max_alt_deg) }) : null,
            o.hours_above != null ? t('sky.tonight.hours', { hours: o.hours_above.toFixed(1) }) : null,
          ].filter((x): x is string => !!x)
          const warn = o.warning === 'sky.tonight.moon_near' ? t('sky.tonight.moon_near', { sep: Math.round(o.moon_separation_deg ?? 0) }) : o.warning === 'sky.tonight.too_low' ? t('sky.tonight.too_low') : null
          return (
            <li key={o.id}>
              <button type="button" className="sky-row" onClick={() => onPick(o.id)} data-testid="sky-tonight-row" aria-describedby={warn ? `tw-${o.id}` : undefined}>
                <span className="sky-row-name">{o.name}</span>
                <ul className="sky-dots sky-row-meta">{bits.map((x) => <li key={x}>{x}</li>)}</ul>
                {warn && <span className="sky-note-text" id={`tw-${o.id}`} data-testid="sky-tonight-warning">{warn}</span>}
              </button>
            </li>
          )
        })}
      </ul>
    </div>
  )
}
