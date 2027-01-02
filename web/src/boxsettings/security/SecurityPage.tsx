import { useCallback, useEffect, useState } from 'react'
import { api } from '../../api'
import { authCall, canCopy, onPlainHttp, refreshAuth, signOut, useAuth, type Me } from '../../access/auth'
import { MIN_PASSWORD, PasswordField } from '../../access/PasswordField'
import { ResetHelp } from '../../access/ResetHelp'
import { Disclosure, ErrorLine, Segmented, Switch, ToneIcon, useAction } from '../../components/ui'
import { Badge } from '../../components/Badge'
import { t } from '../../i18n'
import type { Ctx, Nav } from '../registry'
import { AddDevicePage } from './AddDevice'
import { formatTime } from '../../timeofday'

/** A device or a token as the box lists it (never a secret). */
interface Entry { id: string; kind: string; label: string; role: string; created?: number | string; last_seen?: number | string; last_address?: string; current?: boolean; origin?: string; expires?: number | string | null }
interface AuditEvent { seq: number; t: string; event: string; actor?: { label?: string; role?: string } | null; address?: string; detail?: Record<string, unknown> | null }

/** A time the box sent as ISO text, Unix seconds or Unix ms, in the person's own format. */
export function whenText(v: number | string | undefined | null): string {
  if (v == null) return ''
  const ms = typeof v === 'string' ? Date.parse(v) : v < 1e12 ? v * 1000 : v
  return Number.isFinite(ms) ? formatTime(new Date(ms), { year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }) : ''
}

/** The devices and tokens, read once for the page (an Admin's only: a device may not list them). */
function useAccessList(admin: boolean, open: boolean) {
  const [list, setList] = useState<Entry[] | null>(null)
  const load = useCallback(() => { if (admin && !open) api<Entry[]>('GET', '/auth/sessions').then((l) => setList(Array.isArray(l) ? l : [])).catch(() => setList([])) }, [admin, open])
  useEffect(() => { load() }, [load])
  useEffect(() => { window.addEventListener('skyctl:signed-in', load); return () => window.removeEventListener('skyctl:signed-in', load) }, [load])
  return { list, load }
}

/**
 * Settings > Security (ADR 0064 to 0067), in the order of the review of 2027-01-02: first where the computer stands (a badge: no password, with the
 * form to set one as the action, or protected), then the devices with access (this one first, the others, the tokens, Add a device at the foot),
 * Change password… and New token… as buttons that open their forms, and folded away the roles, the reset help and the security log. Only an Admin
 * can change any of it: a paired device sees the page with those controls greyed, the reason said once at the top (ADR 0021), never hidden; its own
 * Sign out stays.
 */
export function SecurityPage({ c, nav }: { c: Ctx; nav: Nav }) {
  const { role, open, me, hello } = useAuth()
  const admin = role === 'admin'
  const { list, load } = useAccessList(admin, open)
  const [setDone, setSetDone] = useState<string | null>(null)
  if (nav.task === 'add-device') return <AddDevicePage nav={nav} admin={admin} status={c.status} />
  const why = !admin ? t('access.only_admin') : undefined
  return (
    <div data-testid="security-page">
      <section className="sec-status" aria-labelledby="sec-state" data-testid="sec-status" data-state={open ? 'open' : 'password'} data-tour="settings-password">
        <p className="sec-status-line" id="sec-state">
          {open
            ? <Badge tone="warn" icon={<ToneIcon tone="warn" />}>{t('access.badge_open')}</Badge>
            : <Badge tone="ok" icon={<ToneIcon tone="ok" />}>{t('access.badge_protected')}</Badge>}
          <span data-testid="password-state">{open ? t('access.no_password_yet') : t('access.status_protected')}</span>
        </p>
        <p className="hint-text" role="note" data-testid="http-truth">{onPlainHttp() ? t('access.not_encrypted') : t('access.encrypted')}</p>
        {why && <p className="hint-text gate-why" id="sec-why" role="note" data-testid="sec-why">{why}</p>}
        {open && (
          <fieldset className="settings-fieldset" disabled={!admin} aria-describedby={why ? 'sec-why' : undefined}>
            <PasswordBlock open onDone={(text) => { setSetDone(text ?? null); load() }} />
          </fieldset>
        )}
        {!open && setDone && <p className="hint-text" role="status" data-testid="password-done">{setDone}</p>}
      </section>

      <Devices admin={admin} open={open} me={me} list={list} load={load} why={why} onAdd={() => nav.go('add-device')} />

      {!open && <PasswordSection admin={admin} why={why} onDone={load} />}

      <Tokens admin={admin} open={open} onMade={load} />

      <Disclosure title={t('access.roles')}>
        <div className="sec-roles" data-testid="sec-roles">
          <p><b>{roleName('admin')}.</b> {t('access.role_admin_text')}</p>
          <p><b>{roleName('device')}.</b> {t('access.role_device_text')}</p>
          {hello && open && <p className="hint-text">{t('access.role_open')}</p>}
        </div>
      </Disclosure>
      <Disclosure title={t('access.if_you_forget')}><ResetHelp /></Disclosure>
      <AuditLog admin={admin} />
    </div>
  )
}

export const roleName = (r: string): string => (r === 'admin' ? t('access.role_admin') : t('access.role_device'))

/** How a device got its access, in words. */
const kindText = (k: string): string => (k === 'pair' ? t('access.kind_paired') : k === 'login' ? t('access.kind_password') : '')

function SignOutThis() {
  const act = useAction()
  return (
    <>
      <button type="button" className="small" data-testid="sign-out" disabled={act.busy} onClick={() => act.run(() => signOut())}>{t('access.sign_out')}</button>
      <ErrorLine error={act.err} />
    </>
  )
}

/** The row of the device in use: from the list for an Admin, from `/auth/me` for a device (which may not read the list). */
function ThisDeviceRow({ label, role, detail }: { label: string; role: string; detail?: string }) {
  return (
    <li className="acc-row" data-testid="device-row" data-current="true">
      <div className="acc-main">
        <strong>{label || t('access.unnamed')}</strong>
        <Badge tone="info">{t('access.this_device_tag')}</Badge>
        <Badge>{roleName(role)}</Badge>
        {detail && <span className="hint-text">{detail}</span>}
      </div>
      <SignOutThis />
    </li>
  )
}

const seenText = (d: Entry): string => [kindText(d.kind), d.last_address, d.last_seen ? t('access.last_seen', { when: whenText(d.last_seen) }) : ''].filter(Boolean).join(' · ')

/**
 * The devices with access: this one first (its own Sign out), the others (Sign out asks once), then the tokens (Revoke asks once), and Add a
 * device at the foot. Sign out every other device takes them all at once, one request each (there is no route for all of them).
 */
function Devices({ admin, open, me, list, load, why, onAdd }: { admin: boolean; open: boolean; me: Me | null; list: Entry[] | null; load: () => void; why?: string; onAdd: () => void }) {
  const [ask, setAsk] = useState<string | null>(null)
  const act = useAction()
  const all = list ?? []
  const current = all.find((e) => e.current && e.kind !== 'token')
  const others = all.filter((e) => !e.current && e.kind !== 'token')
  const tokens = all.filter((e) => e.kind === 'token')
  const signedIn = !open && me && me.kind !== 'open'
  const signOutOthers = () => act.run(async () => {
    for (const d of others) await api('DELETE', `/auth/sessions/${encodeURIComponent(d.id)}`)
    setAsk(null); load()
  })
  return (
    <section aria-labelledby="sec-dev" data-testid="devices">
      <h2 className="subhead" id="sec-dev">{t('access.devices_with_access')}</h2>
      {open && <p className="hint-text">{t('access.devices_none_open')}</p>}
      <ul className="dev-list">
        {signedIn && (current
          ? <ThisDeviceRow label={current.label} role={current.role} detail={seenText(current)} />
          : <ThisDeviceRow label={me.label} role={me.role} />)}
        {others.map((d) => (
          <li key={d.id} className="acc-row" data-testid="device-row">
            <div className="acc-main">
              <strong>{d.label || t('access.unnamed')}</strong>
              <Badge>{roleName(d.role)}</Badge>
              <span className="hint-text">{seenText(d)}</span>
            </div>
            {ask !== d.id && <button type="button" className="small" onClick={() => setAsk(d.id)}>{t('access.sign_out')}</button>}
            {ask === d.id && (
              <div className="confirm" role="alertdialog" aria-label={t('access.sign_out_named', { name: d.label })}>
                <p>{t('access.sign_out_named', { name: d.label })} {t('access.sign_out_hint')}</p>
                <div className="btnrow tight">
                  <button type="button" className="grow" onClick={() => setAsk(null)}>{t('access.cancel')}</button>
                  <button type="button" className="danger grow" disabled={act.busy} onClick={() => act.run(async () => { await api('DELETE', `/auth/sessions/${encodeURIComponent(d.id)}`); setAsk(null); load() })}>{t('access.sign_out')}</button>
                </div>
              </div>
            )}
          </li>
        ))}
        {tokens.map((k) => <TokenRow key={k.id} k={k} ask={ask} setAsk={setAsk} act={act} load={load} />)}
      </ul>
      {!admin && !open && <p className="hint-text" data-testid="devices-admin-only">{t('access.devices_admin_only')}</p>}
      {admin && !open && list && others.length === 0 && tokens.length === 0 && <p className="hint-text">{t('access.devices_none')}</p>}
      {admin && others.length >= 2 && ask !== '*' && (
        <button type="button" className="wide" data-testid="sign-out-others" onClick={() => setAsk('*')}>{t('access.sign_out_others')}</button>
      )}
      {ask === '*' && (
        <div className="confirm" role="alertdialog" aria-label={t('access.sign_out_others_ask', { count: others.length })} data-testid="sign-out-others-confirm">
          <p>{t('access.sign_out_others_ask', { count: others.length })} {t('access.sign_out_others_hint')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(null)}>{t('access.cancel')}</button>
            <button type="button" className="danger grow" disabled={act.busy} onClick={() => void signOutOthers()}>{t('access.sign_out_others_do')}</button>
          </div>
        </div>
      )}
      <ErrorLine error={act.err} />
      <div className="sec-add" data-tour="settings-add-device">
        <button type="button" className="wide" data-testid="add-device-open" disabled={!admin || open} aria-describedby={open ? 'add-open' : why ? 'sec-why' : undefined} onClick={onAdd}>{t('access.add_a_device')}</button>
        {open ? <p className="hint-text gate-why" id="add-open" role="note">{t('access.set_password_first')}</p> : <p className="hint-text">{t('access.add_a_device_hint')}</p>}
      </div>
    </section>
  )
}

function TokenRow({ k, ask, setAsk, act, load }: { k: Entry; ask: string | null; setAsk: (id: string | null) => void; act: ReturnType<typeof useAction>; load: () => void }) {
  const used = k.last_seen ? t('access.last_seen', { when: whenText(k.last_seen) }) : t('access.never_used')
  const ends = k.expires ? t('access.token_expires_on', { when: whenText(k.expires) }) : t('access.token_no_expiry')
  return (
    <li className="acc-row" data-testid="token-row">
      <div className="acc-main">
        <strong>{k.label}</strong>
        <Badge>{t('access.token_tag')}</Badge>
        <span className="hint-text">{[used, ends].join(' · ')}</span>
        {k.origin && <span className="hint-text" data-testid="token-origin">{t('access.token_for_page', { origin: k.origin })}</span>}
      </div>
      {ask !== k.id && <button type="button" className="small" onClick={() => setAsk(k.id)}>{t('access.revoke')}</button>}
      {ask === k.id && (
        <div className="confirm" role="alertdialog" aria-label={t('access.revoke_named', { name: k.label })}>
          <p>{t('access.revoke_named', { name: k.label })} {t('access.revoke_hint')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(null)}>{t('access.cancel')}</button>
            <button type="button" className="danger grow" disabled={act.busy} onClick={() => act.run(async () => { await api('DELETE', `/auth/sessions/${encodeURIComponent(k.id)}`); setAsk(null); load() })}>{t('access.revoke')}</button>
          </div>
        </div>
      )}
    </li>
  )
}

/** Password, once one is set: Change password… opens the form; a device sees the button greyed (the reason is the page's, at the top). */
function PasswordSection({ admin, why, onDone }: { admin: boolean; why?: string; onDone: () => void }) {
  const [form, setForm] = useState(false)
  const [done, setDone] = useState<string | null>(null)
  return (
    <section aria-labelledby="sec-pw">
      <h2 className="subhead" id="sec-pw">{t('access.password')}</h2>
      {!form && (
        <>
          <button type="button" className="wide" data-testid="password-change-open" disabled={!admin} aria-describedby={why ? 'sec-why' : undefined} onClick={() => { setDone(null); setForm(true) }}>{t('access.change_password_open')}</button>
          {done && <p className="hint-text" role="status" data-testid="password-done">{done}</p>}
        </>
      )}
      {form && admin && <PasswordBlock open={false} onCancel={() => setForm(false)} onDone={(text) => { setForm(false); setDone(text ?? null); onDone() }} />}
    </section>
  )
}

/**
 * Set the first password, or change it. The words say what a change does to the other devices before the person confirms. The server checks the
 * current password only with the change itself (there is no route that checks it alone), so a wrong one is said after the confirmation.
 */
function PasswordBlock({ open, onCancel, onDone }: { open: boolean; onCancel?: () => void; onDone?: (text?: string) => void }) {
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const [ask, setAsk] = useState(false)
  const [bad, setBad] = useState<string | null>(null)
  const act = useAction()
  const short = [...next].length < MIN_PASSWORD
  const missing = !open && !current
  const save = () => act.run(async () => {
    setBad(null)
    const r = await authCall('PUT', '/auth/password', open ? { new: next } : { new: next, current })
    if (r.ok) {
      const rv = (r.data as { revoked?: { sessions?: number; tokens?: number } }).revoked
      const counts = !open && rv && typeof rv.sessions === 'number' && typeof rv.tokens === 'number' ? { sessions: rv.sessions, tokens: rv.tokens } : null
      const text = open ? t('access.password_set_done') : counts ? t('access.password_changed_counts', counts) : t('access.password_changed_done')
      setCurrent(''); setNext(''); setAsk(false)
      await refreshAuth() // the one who set it holds a session already: nothing asks again
      onDone?.(text)
      return
    }
    setAsk(false)
    if (r.status === 401 || r.status === 403) { setBad(t('access.current_wrong')); return }
    throw new Error(t('access.password_not_saved', { reason: r.error ?? String(r.status) }))
  })
  const whyId = short || missing ? 'pw-why' : undefined
  return (
    <div className="sec-form" data-testid="password-block" data-mode={open ? 'open' : 'password'}>
      <p className="hint-text">{open ? t('access.set_hint') : t('access.change_hint')}</p>
      {!open && <PasswordField label={t('access.current_password')} value={current} onChange={setCurrent} autoComplete="current-password" invalid={!!bad} describedBy={bad ? 'pw-current-err' : undefined} />}
      {bad && <p className="field-err" id="pw-current-err" role="alert">{bad}</p>}
      <PasswordField label={open ? t('access.password') : t('access.new_password')} value={next} onChange={setNext} autoComplete="new-password" strength />
      {onPlainHttp() && <p className="hint-text" role="note">{t('access.not_encrypted_typing')}</p>}
      {!ask ? (
        <div className="btnrow tight">
          {onCancel && <button type="button" className="grow" onClick={onCancel}>{t('access.cancel')}</button>}
          <button type="button" className="primary grow" disabled={short || missing || act.busy} aria-describedby={whyId} data-testid="password-save" onClick={() => (open ? void save() : setAsk(true))}>{open ? t('access.set_password') : t('access.change_password')}</button>
        </div>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={t('access.change_password')} data-testid="password-confirm">
          <p>{t('access.change_signs_out')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>{t('access.cancel')}</button>
            <button type="button" className="danger grow" disabled={act.busy} onClick={() => void save()}>{t('access.change_and_sign_out')}</button>
          </div>
        </div>
      )}
      {!ask && whyId && <p className="hint-text gate-why" id="pw-why" role="note">{missing ? t('access.change_why', { count: MIN_PASSWORD }) : t('access.at_least', { count: MIN_PASSWORD })}</p>}
      <ErrorLine error={act.err} />
    </div>
  )
}

const EXPIRY = [{ id: '30', days: 30 }, { id: '90', days: 90 }, { id: '365', days: 365 }, { id: 'never', days: null }] as const

/** Tokens for scripts and the MCP server: always a `device`, shown once; New token… opens the name and expiry form. They are listed with the devices. */
function Tokens({ admin, open, onMade }: { admin: boolean; open: boolean; onMade: () => void }) {
  const [form, setForm] = useState(false)
  const [label, setLabel] = useState('')
  const [expires, setExpires] = useState<'30' | '90' | '365' | 'never'>('90')
  const [made, setMade] = useState<{ token: string; label: string } | null>(null)
  const [copied, setCopied] = useState(false)
  const act = useAction()
  const create = () => act.run(async () => {
    const days = EXPIRY.find((x) => x.id === expires)?.days ?? null
    const r = await api<{ id: string; token: string }>('POST', '/auth/tokens', days == null ? { label: label.trim() } : { label: label.trim(), expires_days: days })
    setMade({ token: r.token, label: label.trim() }); setCopied(false); setLabel(''); setForm(false); onMade()
  })
  const offWhy = !admin ? t('access.token_admin_only') : open ? t('access.set_password_first') : null
  return (
    <section aria-labelledby="sec-tok" data-testid="tokens" data-tour="settings-tokens">
      <h2 className="subhead" id="sec-tok">{t('access.tokens')}</h2>
      <p className="hint-text">{t('access.tokens_hint')}</p>
      {made && (
        <div className="setup-result token-once" role="status" data-testid="token-once">
          <p><strong>{t('access.token_copy_now')}</strong></p>
          <p className="hint-text">{t('access.token_once')}</p>
          <input readOnly aria-label={t('access.token_value', { label: made.label })} value={made.token} className="token-text" data-testid="token-value" onFocus={(e) => e.currentTarget.select()} onClick={(e) => e.currentTarget.select()} />
          {canCopy()
            ? <button type="button" onClick={() => { void navigator.clipboard.writeText(made.token).then(() => setCopied(true)) }}>{copied ? t('access.copied') : t('access.copy')}</button>
            : <p className="hint-text" data-testid="token-select-hint">{t('access.token_select')}</p>}
          <button type="button" className="primary" onClick={() => setMade(null)}>{t('access.token_done')}</button>
        </div>
      )}
      {!form ? (
        <>
          <button type="button" className="wide" data-testid="token-new" disabled={!!offWhy} aria-describedby={offWhy ? 'tok-off' : undefined} onClick={() => setForm(true)}>{t('access.new_token_open')}</button>
          {offWhy && <p className="hint-text gate-why" id="tok-off" role="note" data-testid="token-off-why">{offWhy}</p>}
        </>
      ) : (
        <div className="sec-form" data-testid="token-form">
          <div className="field">
            <label htmlFor="tok-label">{t('access.token_name')}</label>
            <input id="tok-label" value={label} maxLength={40} onChange={(e) => setLabel(e.target.value)} />
          </div>
          <div className="field">
            <span className="field-label" id="tok-exp-label">{t('access.token_expires_after')}</span>
            <Segmented label={t('access.token_expires_after')} value={expires} onChange={setExpires} options={[
              { id: '30', label: t('access.expires_days', { count: 30 }) }, { id: '90', label: t('access.expires_days', { count: 90 }) },
              { id: '365', label: t('access.expires_days', { count: 365 }) }, { id: 'never', label: t('access.expires_never') }]} />
          </div>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setForm(false)}>{t('access.cancel')}</button>
            <button type="button" className="primary grow" disabled={!label.trim() || act.busy} aria-describedby={!label.trim() ? 'tok-why' : undefined} data-testid="token-create" onClick={create}>{t('access.new_token')}</button>
          </div>
          {!label.trim() && <p className="hint-text gate-why" id="tok-why" role="note">{t('access.token_name_first')}</p>}
        </div>
      )}
      <ErrorLine error={act.err} />
    </section>
  )
}

/** The words of each security record (ADR 0053: never the raw code); a record this page does not know reads as a security change. */
const LOG_KEYS: Record<string, string> = {
  'security.login': 'access.log_login',
  'security.login_failed': 'access.log_login_failed',
  'security.logout': 'access.log_logout',
  'security.address_blocked': 'access.log_address_blocked',
  'security.many_failed_logins': 'access.log_many_failed_logins',
  'security.pair_used': 'access.log_pair_used',
  'security.pair_failed': 'access.log_pair_failed',
  'security.pairing_made': 'access.log_pairing_made',
  'security.pairing_cancelled': 'access.log_pairing_cancelled',
  'security.password_set': 'access.log_password_set',
  'security.password_changed': 'access.log_password_changed',
  'security.password_imported': 'access.log_password_imported',
  'security.password_removed': 'access.log_password_removed',
  'security.reset_by_code': 'access.log_reset_by_code',
  'security.reset_by_file': 'access.log_reset_by_file',
  'security.reset_code_issued': 'access.log_reset_code_issued',
  'security.session_revoked': 'access.log_session_revoked',
  'security.token_made': 'access.log_token_made',
  'security.token_revoked': 'access.log_token_revoked',
  'security.allowed_origins_changed': 'access.log_allowed_origins_changed',
  'security.fleet_peer_added': 'access.log_fleet_peer_added',
  'security.fleet_peer_removed': 'access.log_fleet_peer_removed',
  'security.notify_changed': 'access.log_notify_changed',
  'security.notify_tested': 'access.log_notify_tested',
  'security.secure_address_enabled': 'access.log_secure_address_enabled',
  'security.secure_address_disabled': 'access.log_secure_address_disabled',
  'security.secure_address_forgotten': 'access.log_secure_address_forgotten',
  'security.secure_address_issue_requested': 'access.log_secure_address_issue_requested',
  'security.secure_address_production_set': 'access.log_secure_address_production_set',
  'security.tailnet_identities_changed': 'access.log_tailnet_identities_changed',
  'security.wifi_applied': 'access.log_wifi_applied',
  'security.wifi_kept': 'access.log_wifi_kept',
  'security.wifi_reverted': 'access.log_wifi_reverted',
  'security.wifi_hotspot_on': 'access.log_wifi_hotspot_on',
  'security.wifi_hotspot_off': 'access.log_wifi_hotspot_off',
  'security.wifi_hotspot_extended': 'access.log_wifi_hotspot_extended',
  'security.wifi_password_changed': 'access.log_wifi_password_changed',
  'security.wifi_password_revealed': 'access.log_wifi_password_revealed',
  'security.wifi_country_set': 'access.log_wifi_country_set',
  'security.wifi_adopted': 'access.log_wifi_adopted',
  'security.wifi_unblocked': 'access.log_wifi_unblocked',
}
/** The records a person opens the log to see first: failures and blocks. */
const LOG_FAILED = new Set(['security.login_failed', 'security.pair_failed', 'security.address_blocked', 'security.many_failed_logins'])

export function logText(e: AuditEvent): string {
  const d = e.detail ?? {}
  if (e.event === 'request') {
    return t('access.log_request', { method: String(d.method ?? ''), path: String(d.path ?? ''), status: String(d.status ?? '') })
  }
  if (e.event === 'security.pair_used' && typeof d.label === 'string' && d.label) return t('access.log_pair_used_named', { label: d.label })
  const key = LOG_KEYS[e.event]
  return key ? t(key) : t('access.log_other')
}

/** The security log: sign-ins, failures and every security change (the newest 50), newest first; the ordinary requests only behind a switch. */
export function AuditLog({ admin }: { admin: boolean }) {
  const [open, setOpen] = useState(false)
  const [all, setAll] = useState(false)
  const [events, setEvents] = useState<AuditEvent[] | null>(null)
  const [err, setErr] = useState<string | null>(null)
  useEffect(() => {
    if (!open || !admin) return
    // the newest 300 (ask where the log ends, then for what follows): enough to find the last 50 security records among the requests
    api<{ head?: number }>('GET', '/audit?limit=1')
      .then((h) => api<{ events?: AuditEvent[] }>('GET', `/audit?since=${Math.max(0, (h.head ?? 0) - 300)}&limit=300`))
      .then((r) => { setEvents((r.events ?? []).slice().reverse()); setErr(null) })
      .catch((e: Error) => setErr(e.message))
  }, [open, admin])
  const shown = (events ?? []).filter((e) => all || e.event !== 'request').slice(0, 50)
  return (
    <Disclosure title={t('access.log')} open={open} onToggle={setOpen} tour="settings-audit">
      {!admin ? <p className="hint-text gate-why" role="note">{t('access.log_admin_only')}</p> : (
        <>
          <Switch checked={all} onChange={setAll} label={t('access.log_show_requests')} />
          <ErrorLine error={err} />
          {events && shown.length === 0 && <p className="hint-text">{t('access.log_empty')}</p>}
          <ul className="audit-list" data-testid="audit-list">
            {shown.map((e) => (
              <li key={e.seq} data-event={e.event} className={LOG_FAILED.has(e.event) ? 'failed' : undefined}>
                {LOG_FAILED.has(e.event) && <ToneIcon tone="warn" />}
                <span className="audit-what">{logText(e)}</span>
                <span className="hint-text">{[whenText(e.t), e.actor?.label, e.address].filter(Boolean).join(' · ')}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </Disclosure>
  )
}
