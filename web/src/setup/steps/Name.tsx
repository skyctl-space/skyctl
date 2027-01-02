import { useEffect, useId, useState } from 'react'
import { api } from '../../api'
import { ErrorLine, Field, Switch, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { isLoopback, type PhoneBlockedInfo, onDesktop, onMac } from '../../platform'
import { PhoneBlocked } from '../../components/PhoneBlocked'
import { addressAfterRename, hostFromName, isDefaultHost } from '../host'
import type { StepProps } from '../types'

export const NAME_MAX = 40

/** How the box can be reached, for this step and for the Box page: by name, by address, by number. */
export function Reach({ addresses, boxId, desktop, mac, blocked }: { addresses: string[]; boxId: string | undefined; blocked?: PhoneBlockedInfo | null; /** the box is a Windows or Mac app: the box's numbers and name instead of the window's own `localhost` */ desktop?: boolean; mac?: boolean }) {
  if (desktop) {
    const isName = (a: string) => new URL(a).hostname.endsWith('.local')
    return (
      <>
        <PhoneBlocked blocked={blocked} />
        <dl className="settings-facts" data-testid="reach-list">
          {addresses.map((a) => <div key={a}><dt>{t(isName(a) ? 'setup.by_name' : 'setup.by_address')}</dt><dd><a href={a}>{a}</a></dd></div>)}
          {boxId && <div><dt>{t('setup.box_number')}</dt><dd>{boxId}</dd></div>}
        </dl>
        <p className="hint-text">{t(addresses.length ? (mac ? 'macos.reach' : 'windows.reach') : (mac ? 'macos.no_address' : 'windows.no_address'))}</p>
        {addresses.some(isName) && <p className="hint-text">{t(mac ? 'macos.reach_name' : 'windows.reach_name')}</p>}
      </>
    )
  }
  const here = `${window.location.protocol}//${window.location.host}/`
  const byName = addresses.find((a) => a.includes('.local'))
  // an address that opens only on this device (the iPhone app) is not one to write down
  const byAddress = here.includes('.local') || isLoopback(window.location.hostname) ? null : here
  return (
    <>
      <dl className="settings-facts" data-testid="reach-list">
        {byName && <div><dt>{t('setup.by_name')}</dt><dd><a href={byName}>{byName}</a></dd></div>}
        {byAddress && <div><dt>{t('setup.by_address')}</dt><dd><a href={byAddress}>{byAddress}</a></dd></div>}
        {boxId && <div><dt>{t('setup.box_number')}</dt><dd>{boxId}</dd></div>}
      </dl>
      <p className="hint-text">{t('setup.use_the_address')}</p>
    </>
  )
}

/** S1: name the box, and offer the same name as its network name. */
export function Name({ status, box, save, go, progress, rerun }: StepProps) {
  const [name, setName] = useState(status.box?.name ?? box?.name ?? '')
  const [touched, setTouched] = useState(false)
  const host = box?.hostname ?? null
  // on by default only where the host name is the factory one; otherwise the person opts in
  const [useHost, setUseHost] = useState(isDefaultHost(host))
  // Windows and macOS name the computer themselves: offered greyed, with the reason, and never asked of the box
  const desktop = onDesktop(status)
  const mac = onMac(status)
  const whyHost = useId()
  const { err, busy, run } = useAction()
  const [moving, setMoving] = useState<string | null>(null)
  const nameId = useId()
  const empty = name.trim() === ''
  const newHost = hostFromName(name)
  const hostOk = newHost !== '' && newHost !== host
  // the name arrives a moment after the page (the status): take it once, until the person types
  useEffect(() => { if (!touched && status.box?.name) setName(status.box.name) }, [status.box?.name, touched])
  const next = () => run(async () => {
    await save({ name: name.trim() }, 'mode')
    if (useHost && hostOk && !desktop) {
      try {
        const r = await api<{ hostname: string; mdns_name: string }>('PUT', '/box/hostname', { hostname: newHost })
        const to = addressAfterRename(new URL(window.location.href), r.mdns_name)
        if (to) { setMoving(r.mdns_name); window.setTimeout(() => window.location.assign(to), 2500); return }
      } catch (e) {
        setUseHost(false) // the name is saved; the network name can be set later, in Settings
        throw e
      }
    }
    go('mode')
  })
  return (
    <>
      <div className="modal-body" data-testid="setup-name">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.name_title')}</h3>
        <p className="hint-text">{t('setup.name_lead')}</p>
        <Field label={t('setup.name_label')} hint={<span id={`${nameId}-count`}>{t('setup.name_count', { count: name.length })}</span>}>
          {(id) => <input id={id} value={name} maxLength={NAME_MAX} autoComplete="off" aria-describedby={empty ? `${nameId}-why` : `${nameId}-count`} onChange={(e) => { setName(e.target.value); setTouched(true) }} />}
        </Field>
        {empty && <p className="hint-text gate-why" id={`${nameId}-why`} role="note">{t('setup.name_empty')}</p>}
        {host && (
          <Switch checked={useHost && hostOk && !desktop} disabled={!hostOk || desktop} describedBy={desktop ? whyHost : undefined} onChange={setUseHost} label={t('setup.use_as_host')}
            hint={desktop ? undefined : hostOk ? t('setup.host_hint', { host: `${newHost}.local`, old_host: `${host}.local` }) : t('setup.host_same', { host: `${host}.local` })} />
        )}
        {host && desktop && <p className="hint-text gate-why" id={whyHost} role="note">{t(mac ? 'macos.hostname' : 'windows.hostname')}</p>}
        <h4 className="wiz-sub">{t('setup.other_ways')}</h4>
        <Reach addresses={box?.addresses ?? []} boxId={box?.box_id ?? status.box?.id} desktop={desktop} mac={mac} blocked={status.phone_blocked} />
        {moving && <p className="hint-text" role="status">{t('setup.changing_host', { host: moving })}</p>}
        <ErrorLine error={err} />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          {!rerun && <button type="button" onClick={() => go('welcome')}>{t('setup.back')}</button>}
          <span className="grow" />
          <button type="button" className="primary" data-tour="setup-next" disabled={busy || empty || !!moving} aria-describedby={empty ? `${nameId}-why` : undefined} onClick={next}>{t('setup.next')}</button>
        </div>
      </div>
    </>
  )
}
