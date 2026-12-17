import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { openCard } from '../pictureCard'
import { ErrorLine, useAction } from './ui'
import { Term } from './Term'
import { t, rich } from '../i18n'

interface Found { driver: string; id: string; name: string }

/**
 * The rotator on the Camera tab: find one, connect, disconnect, reconnect, and give it a name. This is the place for detection; once a rotator is
 * connected a Rotator button appears in the rail beside the picture and opens its dial. Nothing turns from here, and a rotator that is unplugged
 * is found again by itself (by its serial number).
 */
/** `inline`: the dial is shown next to this panel (the deep-sky screen), so no button opens the card. */
export function RotatorPanel({ status, inline }: { status: Status | null; inline?: boolean }) {
  const r = status?.rotator ?? null
  const { err, run } = useAction()
  const [list, setList] = useState<Found[]>([])
  const [sel, setSel] = useState('')
  const [label, setLabel] = useState('')
  const [scanned, setScanned] = useState(false)
  useEffect(() => { setLabel(r?.label ?? '') }, [r?.identity, r?.label]) // eslint-disable-line react-hooks/exhaustive-deps

  const rescan = () => run(async () => {
    const l = await api<Found[]>('GET', '/rotators')
    setList(l)
    setScanned(true)
    setSel((cur) => (cur && l.some((d) => `${d.driver}|${d.id}` === cur) ? cur : l.length ? (([d]) => `${d.driver}|${d.id}`)([l.find((d) => d.driver !== 'simulator') ?? l[0]]) : ''))
  })
  const missing = !r
  useEffect(() => { if (missing) rescan() }, [missing]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!r) {
    return (
      <div>
        <p className="hint-text">A <Term id="rotator">{t('rotatorpanel.rotator')}</Term>{' '}{t('rotatorpanel.a_zwo_caa_camera_angle')}</p>
        <div className="field">
          <label htmlFor="rot-pick">{t('rotatorpanel.rotator_2')}</label>
          <select id="rot-pick" value={sel} onChange={(e) => setSel(e.target.value)}>
            {list.length === 0 && <option value="">{scanned ? t('rotatorpanel.no_rotators_found') : t('rotatorpanel.looking')}</option>}
            {list.map((d) => <option key={d.driver + d.id} value={`${d.driver}|${d.id}`}>{d.name} [{d.driver}]</option>)}
          </select>
        </div>
        {scanned && list.length === 0 && <p className="hint-text" role="note">{t('rotatorpanel.none_found_plug_it_in')}</p>}
        <div className="btnrow">
          <button type="button" onClick={rescan}>{t('rotatorpanel.rescan')}</button>
          <button type="button" className="primary grow" disabled={!sel} onClick={() => { const [driver, id] = sel.split('|'); run(() => api('POST', '/rotator/open', { driver, id })) }}>{t('rotatorpanel.connect_rotator')}</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }

  return (
    <div className="rotator-panel">
      <p className="hint-text" aria-live="polite" title={r.identity ? t('rotatorpanel.serial_identity_the_sky_angle', { identity: r.identity }) : undefined}>
        {r.name}{r.firmware ? <>{' '}{t('rotatorpanel.firmware_firmware', { firmware: r.firmware })}</> : null}: {r.moving ? <>{t('rotatorpanel.turning')}{r.target_deg != null ? <>{' '}{t('rotatorpanel.to_target_deg', { target_deg: r.target_deg.toFixed(1) })}</> : ''}…</> : <>{rich('rotatorpanel.at_sky_pa_deg_sky', { sky_pa_deg: r.sky_pa_deg.toFixed(1), angle_deg: r.angle_deg.toFixed(1) })}</>}
      </p>
      {r.stuck && (
        <div role="alert">
          <p className="hint-text">{t('rotatorpanel.the_rotator_has_not_said')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => run(() => api('POST', '/rotator/halt'))}>{t('rotatorpanel.halt_rotator')}</button>
            <button type="button" className="primary grow" onClick={() => run(async () => { await api('POST', '/rotator/close'); await api('POST', '/rotator/open', { driver: r.driver, id: r.id }) })}>{t('rotatorpanel.reconnect_rotator')}</button>
          </div>
        </div>
      )}
      <div className="field">
        <label htmlFor="rot-label">{t('rotatorpanel.name')}</label>
        <input id="rot-label" maxLength={24} value={label} placeholder={r.name} onChange={(e) => setLabel(e.target.value)} onBlur={() => { if ((r.label ?? '') !== label.trim()) run(() => api('PUT', '/rotator/settings', { label })) }} />
      </div>
      <div className="btnrow tight">
        {!inline && <button type="button" className="grow" onClick={() => openCard('rotator')}>{t('rotatorpanel.open_the_dial')}</button>}
        <button type="button" className="quiet" onClick={() => run(() => api('POST', '/rotator/close'))}>{t('rotatorpanel.disconnect')}</button>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}
