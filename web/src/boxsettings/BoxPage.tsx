import { useCallback, useEffect, useId, useRef, useState } from 'react'
import { api } from '../api'
import { ErrorLine, Field, Segmented, useAction } from '../components/ui'
import { t } from '../i18n'
import { NAME_MAX, Reach } from '../setup/steps/Name'
import { addressAfterRename, hostFromName } from '../setup/host'
import { clockOffsetLine } from '../setup/clockOffset'
import { clockDriftS, phoneZone } from '../setup/steps/Place'
import { openWizard } from '../setup/state'
import type { BoxInfo } from '../setup/types'
import { closeSettings } from './route'
import { BetaBadge } from '../fleet/Beta'
import { betaAsked, DeepSkyBetaAsk } from './DeepSkyBetaAsk'
import { goTo } from '../shell/route'
import type { Ctx } from './registry'
import { onDesktop, onMac } from '../platform'

/**
 * The box (ADR 0060, 0061, 0063): its name, its mode, how to reach it, its time zone and clock, its number, and the first-run setup (Finish setup while
 * it is not done, Run setup again after). Everything the wizard asked can be changed here. A change that a recording would disturb (the network name,
 * the time zone) is greyed with its reason; renaming the box and reading its numbers never are.
 */
export function BoxPage({ c }: { c: Ctx }) {
  const status = c.status
  const [box, setBox] = useState<BoxInfo | null>(null)
  const [name, setName] = useState('')
  const [dirty, setDirty] = useState(false)
  const [saved, setSaved] = useState(false)
  const [host, setHost] = useState('')
  const [hostDirty, setHostDirty] = useState(false)
  // `reload` is made once, so it must read the drafts' state through refs: a closure would always see 'not typed yet' and a late answer would wipe what was typed
  const dirtyRef = useRef(false)
  const hostDirtyRef = useRef(false)
  dirtyRef.current = dirty
  const nameRef = useRef('')
  nameRef.current = name
  hostDirtyRef.current = hostDirty
  const rename = useAction()
  const hostAct = useAction()
  const zone = useAction()
  const clock = useAction()
  const whyRec = useId()
  const whySave = useId()
  const loaded = useAction()
  const change = useAction()
  const [pending, setPending] = useState<string | null>(null)

  const reload = useCallback(() => loaded.run(async () => {
    const b = await api<BoxInfo>('GET', '/box')
    setBox(b)
    setName((cur) => (dirtyRef.current ? cur : b.name))
    setHost((cur) => (hostDirtyRef.current ? cur : b.hostname ?? ''))
  }), []) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { void reload() }, [reload])
  // the name arrives with the status too: show it until the person types
  // only when the status's own name changes: running it when `dirty` turned false (after a save or a discard) put the status's OLDER name back over the
  // draft for as long as the status was late, and a person who typed in that window lost the edit
  useEffect(() => { if (!dirtyRef.current && status?.box?.name) setName(status.box.name) }, [status?.box?.name])

  const recording = c.recording
  // the computer's name, clock and time zone are set in Windows itself
  const desktop = onDesktop(status)
  const mac = onMac(status)
  const saveName = () => rename.run(async () => {
    const sent = name.trim()
    const b = await api<BoxInfo>('PUT', '/box', { name: sent })
    setBox(b)
    // the answer is for what was sent: a person who has typed something else since keeps the new draft (the answer never wipes a newer edit)
    if (nameRef.current.trim() !== sent) return
    setName(b.name); setDirty(false); setSaved(true)
  })
  const saveHost = () => hostAct.run(async () => {
    const r = await api<{ hostname: string; mdns_name: string }>('PUT', '/box/hostname', { hostname: hostFromName(host) })
    setHostDirty(false)
    const to = addressAfterRename(new URL(window.location.href), r.mdns_name)
    if (to) window.setTimeout(() => window.location.assign(to), 2500)
    await reload()
  })
  const phone = phoneZone()
  const boxZone = status?.server_tz?.name ?? null
  const zoneOff = !!phone && !!boxZone && phone !== boxZone
  const drift = status ? clockDriftS(status) : null
  const ntp = status?.clock?.ntp_synchronized
  const step = status?.setup?.step ?? box?.setup.step
  const empty = name.trim() === ''
  const hostName = hostFromName(host)

  const mode = status?.box?.mode ?? box?.mode ?? 'solar'
  // the first switch to Deep sky on this computer is asked once (Beta); later ones, and a computer that is already on Deep sky, are not
  const askBeta = pending === 'deepsky' && !betaAsked(status) && mode !== 'deepsky'
  const saveMode = (m: string) => change.run(async () => { setBox(await api<BoxInfo>('PUT', '/box', m === 'deepsky' ? { mode: m, deepsky_beta_ack: true } : { mode: m })); setPending(null) })

  return (
    <div data-testid="box-page">
      <Field label={t('settings.box_name')} hint={t('setup.name_count', { count: name.length })}>
        {(id) => <input id={id} value={name} maxLength={NAME_MAX} autoComplete="off" data-testid="box-name" onChange={(e) => { setName(e.target.value); setDirty(true); setSaved(false) }} />}
      </Field>
      {empty && <p className="hint-text gate-why" role="note">{t('setup.name_empty')}</p>}
      {!empty && !dirty && !saved && <p className="hint-text gate-why" id={whySave} role="note">{t('settings.box_name_unchanged')}</p>}
      <div className="btnrow tight">
        <button type="button" className="grow" data-testid="box-name-save" disabled={rename.busy || empty || !dirty} aria-describedby={!empty && !dirty && !saved ? whySave : undefined} onClick={saveName}>{t('moretab.save')}</button>
        {dirty && <button type="button" data-testid="box-name-discard" onClick={() => { setName(box?.name ?? status?.box?.name ?? ''); setDirty(false) }}>{t('settings.box_discard')}</button>}
      </div>
      {saved && !dirty && <p className="hint-text" role="status" data-testid="box-name-saved">{t('moretab.saved')}</p>}
      <ErrorLine error={rename.err} />

      <h2 className="subhead">{t('settings.box_mode')}</h2>
      <Segmented value={mode} onChange={(m) => setPending(m === mode ? null : m)} label={t('settings.box_mode')}
        options={[
          { id: 'solar', label: t('settings.mode_solar'), off: recording ? t('settings.box_recording') : undefined },
          { id: 'deepsky', label: t('setup.mode_deepsky'), badge: <BetaBadge />, off: recording ? t('settings.box_recording') : undefined },
        ]} />
      {pending && askBeta && <DeepSkyBetaAsk busy={change.busy || recording} onOk={() => saveMode('deepsky')} onCancel={() => setPending(null)} />}
      {pending && !askBeta && (
        <div className="confirm" role="alertdialog" aria-label={t('settings.box_mode')}>
          <p>{t(pending === 'deepsky' ? 'settings.box_mode_to_deepsky' : 'settings.box_mode_to_solar')}</p>
          <div className="btnrow end">
            <button type="button" onClick={() => setPending(null)}>{t('shell.cancel')}</button>
            <button type="button" className="primary" data-testid="box-mode-change" disabled={change.busy || recording} onClick={() => saveMode(pending)}>{t('settings.box_mode_change')}</button>
          </div>
        </div>
      )}
      <ErrorLine error={change.err} />
      <p className="hint-text">{t('settings.box_mode_hint_offered')}</p>

      <h2 className="subhead">{t('settings.box_reach')}</h2>
      <Reach addresses={box?.addresses ?? []} boxId={undefined} desktop={desktop} mac={mac} blocked={status?.phone_blocked} />
      {box?.hostname !== undefined && box?.hostname !== null && (
        <>
          <Field label={t('settings.box_host')} hint={desktop ? undefined : t('settings.box_host_hint', { host: `${hostName || box.hostname}.local` })}>
            {(id) => <input id={id} value={host} autoComplete="off" autoCapitalize="none" spellCheck={false} data-testid="box-host" disabled={recording || desktop} aria-describedby={recording ? whyRec : undefined} onChange={(e) => { setHost(e.target.value); setHostDirty(true) }} />}
          </Field>
          <button type="button" data-testid="box-host-save" disabled={hostAct.busy || recording || desktop || !hostDirty || hostName === '' || hostName === box.hostname} aria-describedby={recording ? whyRec : undefined} onClick={saveHost}>{t('settings.box_host_save')}</button>
          {desktop && <p className="hint-text gate-why" role="note">{t(mac ? 'macos.hostname' : 'windows.hostname')}</p>}
          <ErrorLine error={hostAct.err} />
        </>
      )}
      {recording && <p className="hint-text gate-why" id={whyRec} role="note">{t('settings.box_recording')}</p>}

      <h2 className="subhead">{t('settings.box_time')}</h2>
      {desktop && <p className="hint-text gate-why" role="note">{t(mac ? 'macos.clock' : 'windows.clock')}</p>}
      <dl className="settings-facts">
        <div><dt>{t('settings.box_zone')}</dt><dd data-testid="box-zone">{boxZone ?? t('settings.box_zone_unknown')}</dd></div>
        <div><dt>{t('settings.box_clock')}</dt><dd>{ntp === true ? t('moretab.synchronised_to_a_time_server') : ntp === false ? t('settings.box_clock_manual') : t('moretab.clock_unknown')}</dd></div>
      </dl>
      {zoneOff && (
        <>
          <p className="hint-text">{t('setup.zone_differs', { box_tz: boxZone ?? '', phone_tz: phone ?? '' })}</p>
          <button type="button" data-testid="box-zone-set" disabled={zone.busy || recording || desktop} aria-describedby={recording ? whyRec : undefined} onClick={() => zone.run(() => api('PUT', '/box/timezone', { tz: phone }))}>{t('setup.zone_use_phone')}</button>
          <ErrorLine error={zone.err} />
        </>
      )}
      {ntp === false && drift !== null && Math.abs(drift) > 2 && (
        <>
          <p className="hint-text">{clockOffsetLine(drift)}</p>
          <button type="button" data-testid="box-clock-set" disabled={clock.busy || recording || desktop} aria-describedby={recording ? whyRec : undefined} onClick={() => clock.run(() => api('PUT', '/box/clock', { unix_ms: Date.now() }))}>{t('setup.clock_use_phone')}</button>
          <ErrorLine error={clock.err} />
        </>
      )}

      <h2 className="subhead">{t('settings.box_this')}</h2>
      <dl className="settings-facts">
        <div><dt>{t('setup.box_number')}</dt><dd data-testid="box-id">{box?.box_id ?? status?.box?.id ?? '…'}</dd></div>
        <div><dt>{t('settings.box_version')}</dt><dd>{status?.version ?? '…'}</dd></div>
      </dl>

      <h2 className="subhead">{t('settings.box_setup')}</h2>
      <p className="hint-text">{step && step !== 'done' ? t('settings.box_setup_unfinished') : t('settings.box_setup_done')}</p>
      {status?.fleet && status.box?.mode === 'deepsky' && (
        <>
          <h2 className="subhead">{t('fleet.settings_title')} <BetaBadge /></h2>
          <p className="hint-text">{t('fleet.settings_hint')}</p>
          <button type="button" data-testid="box-add-scope" onClick={() => { closeSettings(); goTo('#fleet') }}>{t('fleet.add')}</button>
        </>
      )}
      <button type="button" data-testid="box-setup" onClick={() => { closeSettings(); window.setTimeout(openWizard, 200) }}>{step && step !== 'done' ? t('settings.box_finish_setup') : t('settings.box_run_setup')}</button>
    </div>
  )
}
