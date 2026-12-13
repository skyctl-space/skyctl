import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, useAction } from './ui'

interface Found { driver: string; id: string; name: string }

/**
 * The filter wheel on the Camera tab: connect one, name the filters and say how many slots it has. The filter buttons are on the picture: once a wheel is connected a Filter wheel
 * button appears in the rail (FilterWheelCard). It never turns by itself.
 */
export function FilterWheelPanel({ status }: { status: Status | null }) {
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
        <p className="hint-text">No filter wheel is connected. A ToupTek EFW is found through the ToupTek library when it is plugged in; if it is not, press Rescan.</p>
        <div className="field">
          <label htmlFor="efw-pick">Filter wheel</label>
          <select id="efw-pick" value={sel} onChange={(e) => setSel(e.target.value)}>
            {list.length === 0 && <option value="">no filter wheels found</option>}
            {list.map((d) => <option key={d.driver + d.id} value={`${d.driver}|${d.id}`}>{d.name} [{d.driver}]</option>)}
          </select>
        </div>
        <div className="btnrow">
          <button type="button" onClick={rescan}>Rescan</button>
          <button type="button" className="primary grow" disabled={!sel} onClick={() => { const [driver, id] = sel.split('|'); run(() => api('POST', '/filter-wheel/open', { driver, id })) }}>Connect filter wheel</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }

  return (
    <div className="filterwheel">
      {w.driver === 'playerone' && <p className="hint-text" role="note">This driver for the Player One filter wheel has not been tried on a real wheel yet. Watch the first turns and tell us how it went.</p>}
      {w.driver === 'toupcam' && <p className="hint-text" role="note">This driver for the ToupTek filter wheel has not been tried on many units yet. Watch the first turns and tell us how it went.</p>}
      <p className="hint-text" aria-live="polite" title={w.identity ? `Serial ${w.identity}: the filter names are kept for this wheel, on any USB port` : undefined}>
        {w.moving ? <>Turning{w.target != null ? <> to <b>{w.filters[w.target]}</b></> : ''}…</> : <>In the light path: <b>{w.filter ?? '?'}</b> (slot {(w.position ?? 0) + 1} of {w.slots})</>}
      </p>
      <p className="hint-text">The filter buttons are in the rail beside the picture (Filter wheel).</p>
      {w.stuck && (
        <div role="alert">
          <p className="hint-text">The wheel has not said it arrived after 15 s. Reconnect it: it turns to find its reference, then the filters can be chosen again.</p>
          <div className="btnrow tight">
            <button type="button" className="primary grow" onClick={() => run(async () => { await api('POST', '/filter-wheel/close'); await api('POST', '/filter-wheel/open', { driver: w.driver, id: w.id }) })}>Reconnect filter wheel</button>
          </div>
        </div>
      )}
      {editing ? (
        <div>
          <div className="grid2">
            {Array.from({ length: w.slots }, (_, i) => (
              <div className="field" key={i}>
                <label htmlFor={`efw-name-${i}`}>Slot {i + 1}</label>
                <input id={`efw-name-${i}`} maxLength={24} value={names[i] ?? ''} placeholder={`Slot ${i + 1}`} onChange={(e) => setNames((n) => { const c = [...n]; c[i] = e.target.value; return c })} />
              </div>
            ))}
          </div>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setEditing(false)}>Cancel</button>
            <button type="button" className="primary grow" onClick={() => run(async () => { await api('PUT', '/filter-wheel/settings', { names: Array.from({ length: w.slots }, (_, i) => names[i] ?? '') }); setEditing(false) })}>Save names</button>
          </div>
        </div>
      ) : (
        <>
          {w.slot_choices.length > 0 && (
            <div className="field">
              <label htmlFor="efw-slots">Slots in the wheel</label>
              <select id="efw-slots" value={w.slots} disabled={w.moving} onChange={(e) => run(() => api('PUT', '/filter-wheel/settings', { slots: parseInt(e.target.value, 10) }))}>
                {w.slot_choices.map((n) => <option key={n} value={n}>{n} slots</option>)}
              </select>
            </div>
          )}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setEditing(true)}>Name the filters…</button>
            <button type="button" className="quiet" onClick={() => run(() => api('POST', '/filter-wheel/close'))}>Disconnect</button>
          </div>
        </>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
