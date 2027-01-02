import { BetaBadge } from '../fleet/Beta'
import { useFleet } from '../fleet/store'
import { useCallback, useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine } from '../components/ui'
import { t } from '../i18n'
import { hostToShare } from '../platform'
import { useAuth } from './auth'
import { QrCode } from './QrCode'
import { clock, useCountdown } from './useCountdown'

interface Pairing { id: string; code: string; qr_url: string; expires_at: number | string }
type PairState = 'waiting' | 'used' | 'expired' | 'burned'

/** `expires_at` as a clock value in ms: the box may send an ISO text, Unix seconds or Unix ms. */
function expiryMs(v: number | string): number {
  if (typeof v === 'string') { const p = Date.parse(v); return Number.isFinite(p) ? p : Date.now() + 5 * 60_000 }
  return v < 1e12 ? v * 1000 : v
}
/** "123456" as "123 456": six digits are read in two groups. */
const grouped = (code: string): string => code.replace(/^(\d{3})(\d{3})$/, '$1 $2')

/**
 * One pairing code (ADR 0065) for the Add a device page and the wizard's phone step: the six digits first, the QR code behind a button where the
 * theme is a night one (a bright square beside a person's dark-adapted eyes is a choice, not a surprise), the countdown, the live "device connected"
 * and `New code`. The grant is always a `device`: there is no choice of role. With several boxes (ADR 0093) the admin says whether the code is for
 * another box's page, and then what that page may do here: watch, or watch and run this box's nights. The code is never put in the page's address or in a log.
 */
export function PairPanel({ status, onSetPassword, large }: { status?: Status | null; /** no password yet: the way to set one (a code has nothing to pair with) */ onSetPassword?: () => void; /** the wizard on a computer: the QR code is shown at once and bigger */ large?: boolean }) {
  const { open, hasPassword, hello } = useAuth()
  // the choice of who the code is for is asked only once this box knows another box (with one box the code is for this computer)
  const severalBoxes = useFleet(!!status?.fleet).some((b) => b.peer !== null)
  const [pairing, setPairing] = useState<Pairing | null>(null)
  const [state, setState] = useState<PairState>('waiting')
  const [device, setDevice] = useState<string | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const night = document.documentElement.dataset.theme !== 'day'
  const [bright, setBright] = useState(!night || !!large)
  const live = useRef<Pairing | null>(null)
  // null: a device that signs in here
  const [page, setPage] = useState<'watch' | 'manage' | null>(null)
  const ends = pairing ? expiryMs(pairing.expires_at) : null
  const left = useCountdown(ends)

  const cancel = useCallback((p: Pairing | null) => { if (p) api('DELETE', `/auth/pairing/${encodeURIComponent(p.id)}`).catch(() => {}) }, [])
  // only the newest code is shown: the code on screen is always of the kind that is ticked
  const asked = useRef(0)
  const make = useCallback(async (forPage: 'watch' | 'manage' | null) => {
    const mine = ++asked.current
    setBusy(true); setErr(null); setPairing(null)
    try {
      const old = live.current
      if (old) cancel(old)
      const p = await api<Pairing>('POST', '/auth/pairing', { label: t('access.new_device_label'), ...(forPage ? { page_rights: forPage } : {}) })
      if (mine !== asked.current) { cancel(p); return }
      live.current = p
      setPairing(p); setState('waiting'); setDevice(null)
    } catch (e) {
      if (mine === asked.current) setErr((e as Error).message)
    } finally {
      if (mine === asked.current) setBusy(false)
    }
  }, [cancel])

  useEffect(() => {
    if (!hasPassword) return // nothing to pair with while the box is open (or not yet known)
    void make(page)
    return () => { asked.current++; cancel(live.current); live.current = null }
  }, [hasPassword]) // eslint-disable-line react-hooks/exhaustive-deps

  // the live "device connected": the status says when the box has the state, polling is the fallback (every 2 s)
  const fromStatus = status?.pairing && pairing && status.pairing.id === pairing.id ? status.pairing.state : null
  useEffect(() => { if (fromStatus && fromStatus !== 'waiting') setState(fromStatus) }, [fromStatus])
  useEffect(() => {
    if (!pairing || state !== 'waiting') return
    const id = window.setInterval(() => {
      api<{ state: PairState; device?: { label?: string } | string }>('GET', `/auth/pairing/${encodeURIComponent(pairing.id)}`)
        .then((r) => { if (r.state !== 'waiting') { setState(r.state); const d = r.device; setDevice(typeof d === 'string' ? d : d?.label ?? null) } })
        .catch(() => {})
    }, 2000)
    return () => window.clearInterval(id)
  }, [pairing?.id, state]) // eslint-disable-line react-hooks/exhaustive-deps
  // the status says a device connected without saying which: ask once for its name
  useEffect(() => {
    if (!pairing || state !== 'used' || device) return
    api<{ device?: { label?: string } | string }>('GET', `/auth/pairing/${encodeURIComponent(pairing.id)}`)
      .then((r) => { const d = r.device; setDevice(typeof d === 'string' ? d : d?.label ?? null) })
      .catch(() => {})
  }, [pairing?.id, state, device]) // eslint-disable-line react-hooks/exhaustive-deps
  // a code that ran out says so even when the box was not asked
  const shown: PairState = state === 'waiting' && pairing && left === 0 ? 'expired' : state

  if (open) {
    return (
      <div data-testid="pair-open">
        <p className="hint-text" role="note">{t('access.pair_no_password')}</p>
        {onSetPassword && <button type="button" className="wide" onClick={onSetPassword}>{t('access.set_a_password')}</button>}
      </div>
    )
  }
  const dead = shown !== 'waiting'
  // the Windows app's window is `localhost`: the box puts its number in the code, and the words below say the same; so does the iPhone app's page
  const host = (hello?.platform === 'windows' || hello?.platform === 'macos') && pairing ? new URL(pairing.qr_url).host : hostToShare(pairing?.qr_url)
  return (
    <div className="pair-panel" data-testid="pair-panel" data-state={shown}>
      <ErrorLine error={err} />
      {status?.fleet && severalBoxes && (
        <fieldset className="pair-for" data-testid="pair-for">
          <legend>{t('access.pair_for')} <BetaBadge /></legend>
          {([[null, 'access.pair_for_device', 'access.pair_for_device_hint'], ['watch', 'access.pair_for_watch', 'access.pair_for_watch_hint'], ['manage', 'access.pair_for_manage', 'access.pair_for_manage_hint']] as const).map(([v, label, hint]) => (
            <label key={label}>
              <input type="radio" name="pair-for" data-testid={`pair-for-${v ?? 'device'}`} checked={page === v} onChange={() => { setPage(v); void make(v) }} />
              <span><b>{t(label)}</b><small>{t(hint)}</small></span>
            </label>
          ))}
        </fieldset>
      )}
      {pairing && shown === 'used' && (
        <div className="setup-result" role="status" data-testid="pair-used">
          <p>{device ? t('access.pair_connected_named', { device }) : t('access.pair_connected')}</p>
        </div>
      )}
      {pairing && shown !== 'used' && (
        <>
          <p className="hint-text">{t('access.pair_scan_or_type')}</p>
          <p className={`pair-digits${dead ? ' dead' : ''}`} aria-label={t('access.pair_digits_label')} data-testid="pair-digits">{grouped(pairing.code)}</p>
          <p className="hint-text">{t('access.pair_or_open', { host })}</p>
          {bright
            ? <div className={`pair-qr${dead ? ' dead' : ''}`}><QrCode text={pairing.qr_url} size={large ? 260 : 220} label={t('access.pair_qr_label')} />{!large && night && <button type="button" onClick={() => setBright(false)}>{t('access.pair_hide_code')}</button>}</div>
            : <button type="button" className="wide" data-testid="pair-show-qr" onClick={() => setBright(true)}>{t('access.pair_show_bright')}</button>}
          {shown === 'waiting' && <p className="hint-text" role="status" data-testid="pair-waiting">{t('access.pair_waiting')} {t('access.pair_works_for', clock(left))}</p>}
          {shown === 'expired' && <p className="field-err" role="alert" data-testid="pair-expired">{t('access.pair_expired')}</p>}
          {shown === 'burned' && <p className="field-err" role="alert">{t('access.pair_burned')}</p>}
        </>
      )}
      <div className="btnrow">
        <button type="button" className={dead ? 'primary' : ''} disabled={busy} onClick={() => void make(page)}>{shown === 'used' ? t('access.pair_another') : t('access.pair_new_code')}</button>
      </div>
    </div>
  )
}
