import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, useAction } from './ui'
import { t, rich } from '../i18n'

interface Found { driver: string; id: string; name: string }

/**
 * The filter wheel on the Camera tab: connect one, name the filters and say how many slots it has. The filter buttons are on the picture: once a wheel is connected a Filter wheel
 * button appears in the rail (FilterWheelCard). It never turns by itself.
 */
export function FilterWheelPanel({ status, inList }: { status: Status | null; inList?: boolean }) {
  const w = status?.filter_wheel ?? null
  const { err, run } = useAction()
  const [list, setList] = useState<Found[]>([])
  const [sel, setSel] = useState('')
  const [names, setNames] = useState<string[]>([])
  const [editing, setEditing] = useState(false)
  useEffect(() => { if (w && !editing) setNames(w.filters.map((f, i) => (f === `Slot ${i + 1}` ? '' : f))) }, [w?.filters.join('|'), editing]) // eslint-disable-line react-hooks/exhaustive-deps

  const rescan = () => run(async () => {
    const l = await api<Found[]>('GET', '/filter-wheels')
    setList(l)
    setSel((cur) => (cur && l.some((d) => `${d.driver}|${d.id}` === cur) ? cur : l.length ? (([d]) => `${d.driver}|${d.id}`)([l.find((d) => d.driver !== 'simulator') ?? l[0]]) : ''))
  })
  const missing = !w
  useEffect(() => { if (missing) rescan() }, [missing]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!w) {
    return (
      <div>
        <p className="hint-text">{t('filterwheelpanel.no_filter_wheel_is_connected')}</p>
        <div className="field">
          <label htmlFor="efw-pick">{t('filterwheelpanel.filter_wheel')}</label>
          <select id="efw-pick" value={sel} onChange={(e) => setSel(e.target.value)}>
            {list.length === 0 && <option value="">{t('filterwheelpanel.no_filter_wheels_found')}</option>}
            {list.map((d) => <option key={d.driver + d.id} value={`${d.driver}|${d.id}`}>{d.name} [{d.driver}]</option>)}
          </select>
        </div>
        <div className="btnrow">
          <button type="button" onClick={rescan}>{t('filterwheelpanel.rescan')}</button>
          <button type="button" className="primary grow" disabled={!sel} onClick={() => { const [driver, id] = sel.split('|'); run(() => api('POST', '/filter-wheel/open', { driver, id })) }}>{t('filterwheelpanel.connect_filter_wheel')}</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }

  return (
    <div className="filterwheel">
      {w.driver === 'playerone' && <p className="hint-text" role="note">{t('filterwheelpanel.this_driver_for_the_player')}</p>}
      {w.driver === 'toupcam' && <p className="hint-text" role="note">{t('filterwheelpanel.this_driver_for_the_touptek')}</p>}
      <p className="hint-text" aria-live="polite" title={w.identity ? t('filterwheelpanel.serial_identity_the_filter_names', { identity: w.identity }) : undefined}>
        {w.moving ? <>{t('filterwheelpanel.turning')}{w.target != null ? <>{' '}{rich('filterwheelpanel.to_filters', { filters: w.filters[w.target] })}</> : ''}…</> : <>{rich('filterwheelpanel.in_the_light_path_filter', { filter: w.filter ?? '?', position: (w.position ?? 0) + 1, slots: w.slots })}</>}
      </p>
      {!inList && <p className="hint-text">{t('filterwheelpanel.the_filter_buttons_are_in')}</p>}
      {w.stuck && (
        <div role="alert">
          <p className="hint-text">{t('filterwheelpanel.the_wheel_has_not_said')}</p>
          <div className="btnrow tight">
            <button type="button" className="primary grow" onClick={() => run(async () => { await api('POST', '/filter-wheel/close'); await api('POST', '/filter-wheel/open', { driver: w.driver, id: w.id }) })}>{t('filterwheelpanel.reconnect_filter_wheel')}</button>
          </div>
        </div>
      )}
      {editing ? (
        <div>
          <div className="grid2">
            {Array.from({ length: w.slots }, (_, i) => (
              <div className="field" key={i}>
                <label htmlFor={`efw-name-${i}`}>{t('filterwheelpanel.slot_number', { number: i + 1 })}</label>
                <input id={`efw-name-${i}`} maxLength={24} value={names[i] ?? ''} placeholder={t('filterwheelpanel.slot_number', { number: i + 1 })} onChange={(e) => setNames((n) => { const c = [...n]; c[i] = e.target.value; return c })} />
              </div>
            ))}
          </div>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setEditing(false)}>{t('filterwheelpanel.cancel')}</button>
            <button type="button" className="primary grow" onClick={() => run(async () => { await api('PUT', '/filter-wheel/settings', { names: Array.from({ length: w.slots }, (_, i) => names[i] ?? '') }); setEditing(false) })}>{t('filterwheelpanel.save_names')}</button>
          </div>
        </div>
      ) : (
        <>
          {w.slot_choices.length > 0 && (
            <div className="field">
              <label htmlFor="efw-slots">{t('filterwheelpanel.slots_in_the_wheel')}</label>
              <select id="efw-slots" value={w.slots} disabled={w.moving} onChange={(e) => run(() => api('PUT', '/filter-wheel/settings', { slots: parseInt(e.target.value, 10) }))}>
                {w.slot_choices.map((n) => <option key={n} value={n}>{t('filterwheelpanel.number_slots', { number: n })}</option>)}
              </select>
            </div>
          )}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setEditing(true)}>{t('filterwheelpanel.name_the_filters')}</button>
            {!inList && <button type="button" className="quiet" onClick={() => run(() => api('POST', '/filter-wheel/close'))}>{t('filterwheelpanel.disconnect')}</button>}
          </div>
        </>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
