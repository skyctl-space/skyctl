import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, useAction } from './ui'
import { t } from '../i18n'

interface Found { driver: string; id: string; name: string }

export const CAP: Record<string, string> = { get closed() { return t('flatcoverpanel.closed') }, get open() { return t('flatcoverpanel.open') }, get moving() { return t('flatcoverpanel.moving') }, get stuck() { return t('flatcoverpanel.stuck_it_did_not_get') }, get unknown() { return t('flatcoverpanel.unknown') } }

/**
 * The flat cover on the Camera tab: connect one and see where its cap is. The cap and light buttons are on the picture: once a cover is connected a Flat
 * cover button appears in the rail (FlatCoverCard). Nothing moves by itself.
 */
export function FlatCoverPanel({ status }: { status: Status | null }) {
  const c = status?.flat_cover ?? null
  const { err, run } = useAction()
  const [list, setList] = useState<Found[]>([])
  const [sel, setSel] = useState('')

  const rescan = () => run(async () => {
    const l = await api<Found[]>('GET', '/flat-covers')
    setList(l)
    setSel((cur) => (cur && l.some((d) => `${d.driver}|${d.id}` === cur) ? cur : l.length ? (([d]) => `${d.driver}|${d.id}`)([l.find((d) => d.driver !== 'simulator') ?? l[0]]) : ''))
  })
  const missing = !c
  useEffect(() => { if (missing) rescan() }, [missing]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!c) {
    return (
      <div>
        <p className="hint-text">{t('flatcoverpanel.no_flat_cover_is_connected')}</p>
        <div className="field">
          <label htmlFor="cover-pick">{t('flatcoverpanel.flat_cover')}</label>
          <select id="cover-pick" value={sel} onChange={(e) => setSel(e.target.value)}>
            {list.length === 0 && <option value="">{t('flatcoverpanel.no_flat_covers_found')}</option>}
            {list.map((d) => <option key={d.driver + d.id} value={`${d.driver}|${d.id}`}>{d.name} [{d.driver}]</option>)}
          </select>
        </div>
        <div className="btnrow">
          <button type="button" onClick={rescan}>{t('flatcoverpanel.rescan')}</button>
          <button type="button" className="primary grow" disabled={!sel} onClick={() => { const [driver, id] = sel.split('|'); run(() => api('POST', '/flat-cover/connect', { driver, id })) }}>{t('flatcoverpanel.connect_flat_cover')}</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }

  const moving = c.cap === 'moving' || c.target_open != null
  return (
    <div className="flatcover">
      {c.driver === 'gemini' && <p className="hint-text" role="note">{t('flatcoverpanel.this_driver_for_the_gemini')}</p>}
      <p className="hint-text" aria-live="polite">
        {t('flatcoverpanel.cap')}{' '}<b>{moving && c.target_open != null ? (c.target_open ? t('flatcoverpanel.opening') : t('flatcoverpanel.closing')) : CAP[c.cap] ?? c.cap}</b>
        {c.has_light && <> {' '}{t('flatcoverpanel.light')}{' '}<b>{c.light_on ? 'on' : 'off'}</b>{c.brightness != null ? <> {' '}{t('flatcoverpanel.brightness_of_brightness_max', { brightness: c.brightness, brightness_max: c.brightness_max })}</> : null}</>}
      </p>
      <p className="hint-text">{t('flatcoverpanel.the_cap_and_light_buttons')}</p>
      <div className="btnrow tight">
        <button type="button" className="quiet" onClick={() => run(() => api('POST', '/flat-cover/disconnect'))}>{t('flatcoverpanel.disconnect')}</button>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}
