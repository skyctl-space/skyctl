import { useCallback, useEffect, useRef, useState } from 'react'
import { Disclosure, ErrorLine } from '../../components/ui'
import { Modal } from '../../components/Modal'
import { t, tr } from '../../i18n'
import { formatTime } from '../../timeofday'
import type { Ctx } from '../registry'
import { CopyLine, QrBlock } from '../remote/RemotePage'
import { checkReach, forgetSecure, isIos, getSecure, issueSecure, putSecure, secureAddress, type Reach, type SecureInfo } from './api'
import { rememberSecure } from './section'

const dateText = (iso: string): string => formatTime(new Date(iso), { year: 'numeric', month: 'long', day: 'numeric' })
const whenText = (iso: string): string => formatTime(new Date(iso), { weekday: 'long', month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit' })
/** The certificate ends within this many days: a warning. */
const SOON_DAYS = 21
const BUSY: SecureInfo['state'][] = ['registering', 'waiting_for_clock', 'ordering', 'renewing']

/** Why a name on skyctl.link: one paragraph per key, so each language orders its own words. */
function WhyModal({ onClose }: { onClose: () => void }) {
  return (
    <Modal title={t('secure.why_title')} onClose={onClose} className="secure-why">
      <div className="modal-view">
        <div className="modal-body" data-testid="secure-why">
          <p>{t('secure.why_1')}</p>
          <p>{t('secure.why_2')}</p>
          <p>{t('secure.why_3')}</p>
          <p>{t('secure.why_4')}</p>
          <p>{t('secure.why_5')}</p>
        </div>
        <div className="modal-foot"><div className="btnrow"><button type="button" className="grow" onClick={onClose}>{t('secure.close')}</button></div></div>
      </div>
    </Modal>
  )
}

/**
 * Settings > Secure address (ADR 0085, slice H5): a real https name for the box, so that a phone trusts it and Safari runs the page with its fast engine.
 * It reads `GET /api/secure-address` (every few seconds while the box works, slower at rest), shows where it stands in plain words, the address as text, a
 * copy button and a QR code, and asks whether THIS device can reach the address. No token or key is ever shown (the server sends none). Nothing here
 * redirects: the person opens the address themselves.
 */
export function SecurePage({ c }: { c: Ctx }) {
  const admin = c.role === 'admin'
  const [info, setInfo] = useState<SecureInfo | null>(null)
  const [denied, setDenied] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [askForget, setAskForget] = useState(false)
  const [why, setWhy] = useState(false)
  const [reach, setReach] = useState<Reach | null>(null)
  const [recheck, setRecheck] = useState(0)
  // a box with no name yet: Turn on asks for production unless the person ticked staging here first (the server's own default is staging, so its
  // `production: false` says nothing about what the person wants before the first Turn on)
  const [stagingFirst, setStagingFirst] = useState(false)
  const alive = useRef(true)
  useEffect(() => { alive.current = true; return () => { alive.current = false } }, [])

  const load = useCallback(async () => {
    try {
      const i = await getSecure()
      if (!alive.current) return
      setInfo(i); setDenied(false); rememberSecure(i)
    } catch (e) {
      if (!alive.current) return
      if ((e as { status?: number }).status === 403 || (e as { status?: number }).status === 401) setDenied(true)
    }
  }, [])
  const working = !!info && BUSY.includes(info.state)
  useEffect(() => {
    void load()
    const id = window.setInterval(() => { void load() }, working ? 2500 : 10000)
    return () => window.clearInterval(id)
  }, [load, working])

  const address = info && info.https.listening ? secureAddress(info) : null
  const onSecure = window.location.protocol === 'https:'
  // can this device open it? Asked from the plain page only; on the secure address the person is already there
  useEffect(() => {
    if (!address || onSecure) { setReach(null); return }
    const ctl = new AbortController()
    setReach('checking')
    void checkReach(address, ctl.signal).then((r) => { if (!ctl.signal.aborted) setReach(r) })
    return () => ctl.abort()
  }, [address, onSecure, recheck])

  const act = async (f: () => Promise<SecureInfo>) => {
    setBusy(true); setError(null)
    try { const i = await f(); if (alive.current) { setInfo(i); rememberSecure(i) } } catch (e) { if (alive.current) setError((e as Error).message) }
    if (alive.current) setBusy(false)
  }

  if (denied || (!admin && !info)) return <div data-testid="secure-page" data-state="admin-only"><p className="hint-text">{t('secure.intro')}</p><p className="hint-text gate-why" role="note">{t('access.only_admin')}</p></div>
  if (!info) return <div data-testid="secure-page" data-state="loading"><p className="hint-text" role="status">{t('secure.loading')}</p></div>
  if (!info.available) return <div data-testid="secure-page" data-state="unavailable"><p className="hint-text">{t('secure.intro')}</p><p className="hint-text" role="note">{t('secure.unavailable')}</p></div>

  const why1 = !admin ? t('access.only_admin') : undefined
  const fresh = !info.name
  const freshOff = fresh && !info.enabled
  const expiresSoon = !!info.expires && Date.parse(info.expires) - Date.now() < SOON_DAYS * 86_400_000
  const renewOn = info.expires && info.renew_before_days != null ? new Date(Date.parse(info.expires) - info.renew_before_days * 86_400_000).toISOString() : null
  const stateText = !info.enabled && info.state === 'off' ? t('secure.state_off')
    : info.state === 'registering' ? t('secure.state_registering')
    : info.state === 'waiting_for_clock' ? t('secure.state_waiting_for_clock')
    : info.state === 'ordering' ? t('secure.state_ordering')
    : info.state === 'renewing' ? t('secure.state_renewing')
    : info.state === 'issued' ? (info.https.listening ? t('secure.state_issued') : t('secure.state_issued_not_serving'))
    : info.state === 'error' ? t('secure.state_error')
    : info.state === 'rate_limited' ? t('secure.state_rate_limited')
    : t('secure.state_off')
  const limited = info.enabled && info.state === 'rate_limited'
  const limitOver = !info.retry_at || Date.parse(info.retry_at) <= Date.now()
  const errorText = info.last_error ? tr(info.last_error.key, undefined, info.last_error.text) : null

  return (
    <div data-testid="secure-page" data-state={info.enabled ? info.state : 'off'}>
      <p className="hint-text">{t('secure.intro')}</p>
      <div className="btnrow tight"><button type="button" className="small" data-testid="secure-more" onClick={() => setWhy(true)}>{t('secure.more')}</button></div>
      {why && <WhyModal onClose={() => setWhy(false)} />}

      <section aria-labelledby="sec-state">
        <h2 className="subhead" id="sec-state">{t('secure.state_title')}</h2>
        <p role="status" data-testid="secure-state-text">{stateText}</p>
        {!limited && (info.state === 'error' || (info.enabled && errorText && info.state !== 'issued')) && errorText && <p className="field-err" role="alert" data-testid="secure-last-error" data-key={info.last_error?.key}>{errorText}</p>}
        {info.enabled && info.state === 'error' && <p className="hint-text">{t('secure.error_retry')}</p>}
        {limited && (
          <div className="needs" role="note" data-testid="secure-rate-limited">
            <p>{t('secure.rate_limited_what', { when: info.retry_at ? whenText(info.retry_at) : t('secure.rate_limited_soon') })}</p>
            <ul>
              <li>{t('secure.rate_limited_opt_1')}</li>
              <li>{t('secure.rate_limited_opt_2')}</li>
              <li data-testid="secure-rate-limited-device">{isIos() ? t('secure.rate_limited_opt_3_ios') : t('secure.rate_limited_opt_3')}</li>
            </ul>
          </div>
        )}
        {info.enabled && !info.production && <p className="needs" role="note" data-testid="secure-staging-note">{t('secure.staging_active')}</p>}
        {expiresSoon && <p className="needs" role="note" data-testid="secure-expiry-soon">{t('secure.expiry_soon', { date: dateText(info.expires ?? '') })}</p>}
      </section>

      {info.enabled && address && (
        <section aria-labelledby="sec-addr" data-testid="secure-address">
          <h2 className="subhead" id="sec-addr">{t('secure.address_title')}</h2>
          <CopyLine text={address} label={t('secure.address_label')} />
          <div className="btnrow tight">
            {!onSecure && <a className="btn-link grow" href={address} data-testid="secure-open">{t('secure.open')}</a>}
          </div>
          <p className="hint-text">{t('secure.address_how')}</p>
          <QrBlock text={address} label={t('secure.qr_label')} id="secure" />
          {onSecure
            ? <p className="hint-text" role="status" data-testid="secure-reach" data-reach="here">{t('secure.reach_here')}</p>
            : reach && (
              <div role="status" data-testid="secure-reach" data-reach={reach}>
                {reach === 'checking' && <p className="hint-text">{t('secure.reach_checking')}</p>}
                {reach === 'ok' && <p>{t('secure.reach_ok')}</p>}
                {reach === 'no' && (
                  <div className="needs">
                    <p>{t('secure.reach_no')}</p>
                    <div className="btnrow tight"><button type="button" className="grow" data-testid="secure-recheck" onClick={() => setRecheck((n) => n + 1)}>{t('secure.reach_again')}</button></div>
                  </div>
                )}
              </div>
            )}
          {info.expires && (
            <p className="hint-text" data-testid="secure-renewal">{renewOn ? t('secure.renewal', { date: dateText(info.expires), renew: dateText(renewOn) }) : t('secure.valid_until', { date: dateText(info.expires) })}</p>
          )}
        </section>
      )}

      <section aria-labelledby="sec-ctl">
        <h2 className="subhead" id="sec-ctl">{t('secure.controls_title')}</h2>
        {!info.enabled
          ? <button type="button" className="primary wide" data-testid="secure-on" disabled={!admin || busy} aria-describedby={why1 ? 'sec-why' : undefined} onClick={() => void act(() => putSecure({ enabled: true, ...(fresh ? { production: !stagingFirst } : {}) }))}>{t('secure.turn_on')}</button>
          : (
            <div className="btnrow tight">
              {(info.state === 'error' || limited) && <button type="button" className="grow" data-testid="secure-issue" disabled={!admin || busy || (limited && !limitOver)} aria-describedby={limited && !limitOver ? 'sec-limit-why' : undefined} onClick={() => void act(issueSecure)}>{t('secure.try_now')}</button>}
              <button type="button" className="grow" data-testid="secure-off" disabled={!admin || busy} onClick={() => void act(() => putSecure({ enabled: false }))}>{t('secure.turn_off')}</button>
            </div>
          )}
        {limited && !limitOver && info.retry_at && <p className="hint-text gate-why" id="sec-limit-why" role="note" data-testid="secure-try-wait">{t('secure.try_now_wait', { when: whenText(info.retry_at) })}</p>}
        {why1 && <p className="hint-text gate-why" id="sec-why" role="note">{why1}</p>}
        {!info.enabled && <p className="hint-text">{t('secure.turn_on_note')}</p>}
        <ErrorLine error={error} />

        {(info.name || info.enabled) && !askForget && <div className="btnrow tight"><button type="button" className="danger grow" data-testid="secure-forget" disabled={!admin || busy} onClick={() => setAskForget(true)}>{t('secure.forget')}</button></div>}
        {askForget && (
          <div className="confirm" role="alertdialog" aria-label={t('secure.forget')} data-testid="secure-forget-ask">
            <p>{t('secure.forget_ask')}</p>
            <div className="btnrow tight">
              <button type="button" className="grow" onClick={() => setAskForget(false)}>{t('access.cancel')}</button>
              <button type="button" className="danger grow" data-testid="secure-forget-yes" disabled={busy} onClick={() => void act(forgetSecure).then(() => setAskForget(false))}>{t('secure.forget_yes')}</button>
            </div>
          </div>
        )}
      </section>

      <Disclosure title={t('secure.advanced')}>
        <label className="sky-tick">
          <input type="checkbox" data-testid="secure-staging" checked={freshOff ? stagingFirst : !info.production} disabled={!admin || busy} onChange={(e) => { if (freshOff) setStagingFirst(e.target.checked); else void act(() => putSecure({ production: !e.target.checked })) }} />
          <span>{t('secure.staging_label')}</span>
        </label>
        <p className="hint-text">{t('secure.staging_hint')}</p>
      </Disclosure>
    </div>
  )
}
