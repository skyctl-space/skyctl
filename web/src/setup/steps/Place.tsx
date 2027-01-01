import { useEffect, useId, useState } from 'react'
import { api, Status } from '../../api'
import { canLocate, inMacApp, locate, needsSecurePage } from '../../components/SiteHelp'
import { ErrorLine, Field, useAction } from '../../components/ui'
import { isSheet } from '../../boxsettings/route'
import { fmtNumber, t } from '../../i18n'
import { formatDm, parseCoord } from '../coords'
import { hopUrl, pageReachable } from '../location'
import type { StepProps } from '../types'
import { onDesktop, onMac } from '../../platform'
import { SkyDarkness } from '../../boxsettings/SkyDarkness'

/** What the phone's own clock says the time zone is (null where the browser does not say). */
export const phoneZone = (): string | null => { try { return Intl.DateTimeFormat().resolvedOptions().timeZone || null } catch { return null } }

/** How far the box's clock is from this phone's, in seconds, from the status's own clock reading; null when the status has none. */
export function clockDriftS(status: Status, now: number = Date.now()): number | null {
  return typeof status.server_time_unix_ms === 'number' && status.server_time_unix_ms > 0 ? (status.server_time_unix_ms - now) / 1000 : null
}

/** The time zone and clock lines: offered only when the box's zone differs from this phone's, or its clock is wrong and nothing keeps it right. */
export function TimeLines({ status }: { status: Status }) {
  const recording = status.capture.state !== 'idle'
  const phone = phoneZone()
  const box = status.server_tz?.name ?? null
  const drift = clockDriftS(status)
  const unsynced = status.clock?.ntp_synchronized === false
  const zoneOff = !!phone && !!box && phone !== box
  const clockOff = unsynced && drift !== null && Math.abs(drift) > 2
  const zone = useAction()
  const clock = useAction()
  const why = useId()
  const desktop = onDesktop(status)
  if (!zoneOff && !clockOff) return null
  return (
    <div data-testid="setup-time">
      {desktop && <p className="hint-text gate-why" role="note">{t(onMac(status) ? 'macos.clock' : 'windows.clock')}</p>}
      {zoneOff && (
        <div className="wiz-time" data-testid="setup-zone">
          <p>{t('setup.zone_differs', { box_tz: box ?? '', phone_tz: phone ?? '' })}</p>
          <button type="button" disabled={zone.busy || recording || desktop} aria-describedby={recording ? why : undefined} onClick={() => zone.run(() => api('PUT', '/box/timezone', { tz: phone }))}>{t('setup.zone_use_phone')}</button>
          {recording && <p className="hint-text gate-why" id={why} role="note">{t('setup.zone_recording')}</p>}
          <ErrorLine error={zone.err} />
        </div>
      )}
      {clockOff && (
        <div className="wiz-time" data-testid="setup-clock">
          <p>{t('setup.clock_differs', { seconds: fmtNumber(Math.round(Math.abs(drift ?? 0))) })}</p>
          <button type="button" disabled={clock.busy || recording || desktop} aria-describedby={recording ? why : undefined} onClick={() => clock.run(() => api('PUT', '/box/clock', { unix_ms: Date.now() }))}>{t('setup.clock_use_phone')}</button>
          <ErrorLine error={clock.err} />
        </div>
      )}
    </div>
  )
}

interface Candidate { latitude: number; longitude: number; accuracy: number | null }

/** S3: where you observe. The phone's position through the hop (or in place on a secure page), typed numbers, or later. */
export function Place({ status, rerun, save, go, progress, ret, onRetDone }: StepProps) {
  const [view, setView] = useState<'choose' | 'type' | 'confirm'>('choose')
  const [cand, setCand] = useState<Candidate | null>(null)
  const [lat, setLat] = useState('')
  const [lon, setLon] = useState('')
  const [fieldErr, setFieldErr] = useState<{ lat?: string; lon?: string }>({})
  const [reach, setReach] = useState<boolean | null>(null)
  const secure = canLocate()
  const macApp = inMacApp() // no way from this window: neither here nor through the location page (that is for a phone)
  const { err, busy, run } = useAction()
  const whyReach = useId(), whyNext = useId()
  const site = status.site
  const sheet = isSheet()

  useEffect(() => {
    if (secure || macApp) return
    let off = false
    pageReachable().then((ok) => { if (!off) setReach(ok) })
    return () => { off = true }
  }, [secure, macApp])

  // the phone came back from the location page: the box checks the nonce, then the person confirms the numbers (a URL alone never sets the site)
  useEffect(() => {
    if (!ret) return
    run(async () => {
      try {
        const r = await api<{ ok: boolean }>('POST', '/site/handshake/check', { nonce: ret.nonce })
        if (!r.ok) throw new Error(t('setup.hop_invalid'))
        setCand({ latitude: ret.latitude, longitude: ret.longitude, accuracy: ret.accuracy })
        setView('confirm')
      } finally {
        onRetDone()
      }
    })
  }, [ret]) // eslint-disable-line react-hooks/exhaustive-deps

  const hop = () => run(async () => {
    const h = await api<{ nonce: string; return_urls: string[] }>('POST', '/site/handshake')
    window.location.assign(hopUrl({ nonce: h.nonce, returnUrls: h.return_urls, boxName: status.box?.name ?? '' }))
  })
  const here = () => run(async () => {
    const p = await locate()
    setCand({ latitude: p.latitude, longitude: p.longitude, accuracy: null })
    setView('confirm')
  })
  const apply = (c: Candidate) => run(async () => {
    await api('PUT', '/site', { latitude: c.latitude, longitude: c.longitude })
    setCand(null)
    setView('choose')
  })
  const typed = () => {
    const a = parseCoord(lat, 'lat'), b = parseCoord(lon, 'lon')
    const e: { lat?: string; lon?: string } = {}
    if ('error' in a) e.lat = t(a.error)
    if ('error' in b) e.lon = t(b.error)
    setFieldErr(e)
    if ('value' in a && 'value' in b) void apply({ latitude: a.value, longitude: b.value, accuracy: null })
  }
  const finish = () => run(async () => { await save({}, 'password'); go('password') })
  const hopOff = reach === false

  if (view === 'confirm' && cand) {
    return (
      <>
        <div className="modal-body" data-testid="setup-confirm">
          {progress}
          <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.confirm_title')}</h3>
          <dl className="settings-facts">
            <div><dt>{t('setup.latitude')}</dt><dd data-testid="cand-lat">{cand.latitude.toFixed(4)} · {formatDm(cand.latitude, 'lat')}</dd></div>
            <div><dt>{t('setup.longitude')}</dt><dd data-testid="cand-lon">{cand.longitude.toFixed(4)} · {formatDm(cand.longitude, 'lon')}</dd></div>
            {cand.accuracy !== null && <div><dt>{t('setup.accuracy')}</dt><dd>{t('setup.accuracy_value', { meters: fmtNumber(Math.round(cand.accuracy)) })}</dd></div>}
          </dl>
          <p className="hint-text">{t('setup.confirm_note')}</p>
          <ErrorLine error={err} />
        </div>
        <div className="modal-foot">
          <div className="btnrow">
            <button type="button" onClick={() => { setCand(null); setView('choose') }}>{t('setup.cancel')}</button>
            <span className="grow" />
            <button type="button" className="primary" disabled={busy} onClick={() => apply(cand)}>{t('setup.use_this_site')}</button>
          </div>
        </div>
      </>
    )
  }

  if (view === 'type') {
    return (
      <>
        <div className="modal-body" data-testid="setup-type">
          {progress}
          <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.type_title')}</h3>
          <p className="hint-text">{t('setup.type_help')}</p>
          <Field label={t('setup.latitude_n')} hint={fieldErr.lat ? undefined : t('setup.type_example')}>
            {(id) => <input id={id} inputMode="text" autoComplete="off" value={lat} aria-invalid={!!fieldErr.lat} onChange={(e) => { setLat(e.target.value); setFieldErr({ ...fieldErr, lat: undefined }) }} />}
          </Field>
          {fieldErr.lat && <div className="err" role="alert">{fieldErr.lat}</div>}
          <Field label={t('setup.longitude_e')}>
            {(id) => <input id={id} inputMode="text" autoComplete="off" value={lon} aria-invalid={!!fieldErr.lon} onChange={(e) => { setLon(e.target.value); setFieldErr({ ...fieldErr, lon: undefined }) }} />}
          </Field>
          {fieldErr.lon && <div className="err" role="alert">{fieldErr.lon}</div>}
          <ErrorLine error={err} />
        </div>
        <div className="modal-foot">
          <div className="btnrow">
            <button type="button" onClick={() => setView('choose')}>{t('setup.back')}</button>
            <span className="grow" />
            <button type="button" className="primary" disabled={busy} onClick={typed}>{t('setup.use_these_numbers')}</button>
          </div>
        </div>
      </>
    )
  }

  const needSite = !site && !rerun
  return (
    <>
      <div className="modal-body" data-testid="setup-place">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.place_title')}</h3>
        <p className="hint-text">{t(status.box?.mode === 'deepsky' ? 'setup.place_lead_ds' : 'setup.place_lead')}</p>
        {site && <p className="wiz-site" role="status" data-testid="setup-site">{t('setup.site_now', { latitude: site.latitude.toFixed(4), longitude: site.longitude.toFixed(4) })}</p>}
        <h4 className="wiz-sub">{t('setup.way_phone')}</h4>
        {!macApp && <p className="hint-text">{secure ? t('setup.way_phone_secure') : t('setup.way_phone_hop')}</p>}
        <button type="button" data-testid="setup-use-phone" disabled={busy || macApp || (!secure && hopOff)} aria-describedby={macApp || (!secure && hopOff) ? whyReach : undefined} onClick={secure ? here : hop}>{t('setup.use_phone_location')}</button>
        {macApp && <p className="hint-text gate-why" id={whyReach} role="note">{needsSecurePage()}</p>}
        {!macApp && !secure && hopOff && <p className="hint-text gate-why" id={whyReach} role="note">{t('setup.phone_cannot_reach')}</p>}
        {!sheet && !macApp && <p className="hint-text">{t('setup.desktop_far')}</p>}
        <h4 className="wiz-sub">{t('setup.way_type')}</h4>
        <p className="hint-text">{t('setup.way_type_hint')}</p>
        <button type="button" data-testid="setup-type-it" onClick={() => setView('type')}>{t('setup.type_it')}</button>
        <h4 className="wiz-sub">{t('setup.way_later')}</h4>
        <p className="hint-text">{t('setup.way_later_hint')}</p>
        <p className="hint-text">{t('setup.privacy')}</p>
        {site && <div data-testid="setup-darkness"><SkyDarkness compact /><p className="hint-text">{t('setup.sky_darkness_optional')}</p></div>}
        <TimeLines status={status} />
        <ErrorLine error={err} />
      </div>
      <div className="modal-foot">
        {needSite && <p className="hint-text gate-why" id={whyNext} role="note">{t('setup.next_needs_site')}</p>}
        <div className="btnrow">
          <button type="button" onClick={() => go('mode')}>{t('setup.back')}</button>
          <span className="grow" />
          <button type="button" className="quiet" data-tour="setup-skip" disabled={busy} onClick={finish}>{t('setup.skip')}</button>
          <button type="button" className="primary" data-tour="setup-next" disabled={busy || needSite} aria-describedby={needSite ? whyNext : undefined} onClick={finish}>{t('setup.next')}</button>
        </div>
      </div>
    </>
  )
}
