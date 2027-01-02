import { useCallback, useEffect, useState } from 'react'
import { api } from '../../api'
import { authCall, canCopy, onPlainHttp, refreshAuth, signOut, useAuth } from '../../access/auth'
import { MIN_PASSWORD, PasswordField } from '../../access/PasswordField'
import { ResetHelp } from '../../access/ResetHelp'
import { Disclosure, ErrorLine, Segmented, useAction } from '../../components/ui'
import { Badge } from '../../components/Badge'
import { t } from '../../i18n'
import type { Ctx, Nav } from '../registry'
import { AddDevicePage } from './AddDevice'
import { formatTime } from '../../timeofday'

/** A device or a token as the box lists it (never a secret). */
interface Entry { id: string; kind: string; label: string; role: string; created?: number | string; last_seen?: number | string; last_address?: string; current?: boolean; origin?: string }
interface AuditEvent { seq: number; t: string; event: string; actor?: { label?: string; role?: string } | null; address?: string }

/** A time the box sent as ISO text, Unix seconds or Unix ms, in the person's own format. */
export function whenText(v: number | string | undefined): string {
  if (v == null) return ''
  const ms = typeof v === 'string' ? Date.parse(v) : v < 1e12 ? v * 1000 : v
  return Number.isFinite(ms) ? formatTime(new Date(ms), { year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }) : ''
}

/**
 * Settings > Security (ADR 0064 to 0067): the password (set, change), the devices that have access and Sign out for each, Add a device, tokens for
 * scripts, the plain truth about plain HTTP, the two roles written once and the security log. Only an Admin can change any of it: a paired device
 * sees the page with those controls greyed and the reason written under them (ADR 0021), never hidden; its own Sign out stays.
 */
export function SecurityPage({ c, nav }: { c: Ctx; nav: Nav }) {
  const { role, open, me, hello } = useAuth()
  const admin = role === 'admin'
  if (nav.task === 'add-device') return <AddDevicePage nav={nav} admin={admin} status={c.status} />
  const why = !admin ? t('access.only_admin') : undefined
  return (
    <div data-testid="security-page">
      <section aria-labelledby="sec-pw" data-tour="settings-password">
        <h2 className="subhead" id="sec-pw">{t('access.password')}</h2>
        <fieldset className="settings-fieldset" disabled={!admin} aria-describedby={why ? 'sec-why' : undefined}>
          <PasswordBlock open={open} />
        </fieldset>
        {why && <p className="hint-text gate-why" id="sec-why" role="note">{why}</p>}
      </section>

      <section aria-labelledby="sec-net">
        <h2 className="subhead" id="sec-net">{t('access.this_network')}</h2>
        <p className="hint-text" role="note" data-testid="http-truth">{onPlainHttp() ? t('access.not_encrypted') : t('access.encrypted')}</p>
      </section>

      {!open && me && (
        <section aria-labelledby="sec-me">
          <h2 className="subhead" id="sec-me">{t('access.this_device')}</h2>
          <p>{me.label ? t('access.signed_in_as', { label: me.label, role: roleName(me.role) }) : t('access.signed_in_role', { role: roleName(me.role) })}</p>
          <SignOutThis />
        </section>
      )}

      <fieldset className="settings-fieldset" disabled={!admin} aria-describedby={why ? 'sec-why2' : undefined}>
        <Devices admin={admin} open={open} />
        <section aria-labelledby="sec-add" data-tour="settings-add-device">
          <h2 className="subhead" id="sec-add">{t('access.add_a_device')}</h2>
          <p className="hint-text">{t('access.add_a_device_hint')}</p>
          <button type="button" className="wide" data-testid="add-device-open" disabled={!admin || open} aria-describedby={open ? 'add-open' : undefined} onClick={() => nav.go('add-device')}>{t('access.add_a_device')}</button>
          {open && <p className="hint-text gate-why" id="add-open" role="note">{t('access.set_password_first')}</p>}
        </section>
        <Tokens admin={admin} open={open} />
      </fieldset>
      {why && <p className="hint-text gate-why" id="sec-why2" role="note">{why}</p>}

      <section aria-labelledby="sec-roles">
        <h2 className="subhead" id="sec-roles">{t('access.roles')}</h2>
        <dl className="settings-facts roles">
          <div><dt>{t('access.role_admin')}</dt><dd>{t('access.role_admin_text')}</dd></div>
          <div><dt>{t('access.role_device')}</dt><dd>{t('access.role_device_text')}</dd></div>
        </dl>
        {hello && open && <p className="hint-text">{t('access.role_open')}</p>}
      </section>

      <Disclosure title={t('access.if_you_forget')}><ResetHelp /></Disclosure>
      <AuditLog admin={admin} />
    </div>
  )
}

export const roleName = (r: string): string => (r === 'admin' ? t('access.role_admin') : t('access.role_device'))

function SignOutThis() {
  const act = useAction()
  return (
    <>
      <button type="button" data-testid="sign-out" disabled={act.busy} onClick={() => act.run(() => signOut())}>{t('access.sign_out')}</button>
      <ErrorLine error={act.err} />
    </>
  )
}

/** Set the first password, or change it. The words say what a change does to the other devices before the person confirms. */
function PasswordBlock({ open }: { open: boolean }) {
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const [ask, setAsk] = useState(false)
  const [done, setDone] = useState<null | 'set' | 'changed'>(null)
  const [counts, setCounts] = useState<null | { sessions: number; tokens: number }>(null)
  const [bad, setBad] = useState<string | null>(null)
  const act = useAction()
  const short = [...next].length < MIN_PASSWORD
  const save = () => act.run(async () => {
    setBad(null)
    const r = await authCall('PUT', '/auth/password', open ? { new: next } : { new: next, current })
    if (r.ok) {
      const rv = (r.data as { revoked?: { sessions?: number; tokens?: number } }).revoked
      setCounts(!open && rv && typeof rv.sessions === 'number' && typeof rv.tokens === 'number' ? { sessions: rv.sessions, tokens: rv.tokens } : null)
      setDone(open ? 'set' : 'changed'); setCurrent(''); setNext(''); setAsk(false)
      await refreshAuth() // the one who set it holds a session already: nothing asks again
      return
    }
    setAsk(false)
    if (r.status === 401 || r.status === 403) { setBad(t('access.current_wrong')); return }
    throw new Error(t('access.password_not_saved', { reason: r.error ?? String(r.status) }))
  })
  return (
    <div data-testid="password-block" data-mode={open ? 'open' : 'password'}>
      <p data-testid="password-state">{open ? t('access.no_password_yet') : t('access.password_is_set')}</p>
      {open && <p className="hint-text">{t('access.set_hint')}</p>}
      {!open && <p className="hint-text">{t('access.change_hint')}</p>}
      {!open && <PasswordField label={t('access.current_password')} value={current} onChange={setCurrent} autoComplete="current-password" invalid={!!bad} describedBy={bad ? 'pw-current-err' : undefined} />}
      {bad && <p className="field-err" id="pw-current-err" role="alert">{bad}</p>}
      <PasswordField label={open ? t('access.password') : t('access.new_password')} value={next} onChange={setNext} autoComplete="new-password" strength />
      {onPlainHttp() && <p className="hint-text" role="note">{t('access.not_encrypted_typing')}</p>}
      {!ask ? (
        <button type="button" className="primary wide" disabled={short || (!open && !current) || act.busy} aria-describedby={short ? 'pw-why' : undefined} data-testid="password-save" onClick={() => (open ? void save() : setAsk(true))}>{open ? t('access.set_password') : t('access.change_password')}</button>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={t('access.change_password')} data-testid="password-confirm">
          <p>{t('access.change_signs_out')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>{t('access.cancel')}</button>
            <button type="button" className="danger grow" disabled={act.busy} onClick={() => void save()}>{t('access.change_and_sign_out')}</button>
          </div>
        </div>
      )}
      {short && next.length === 0 ? null : short && <p className="hint-text gate-why" id="pw-why" role="note">{t('access.at_least', { count: MIN_PASSWORD })}</p>}
      {done && <p className="hint-text" role="status" data-testid="password-done">{done === 'set' ? t('access.password_set_done') : counts ? t('access.password_changed_counts', counts) : t('access.password_changed_done')}</p>}
      <ErrorLine error={act.err} />
    </div>
  )
}

/** The devices with access (paired phones and browsers that signed in), each with Sign out; the one you are using has none. */
function Devices({ admin, open }: { admin: boolean; open: boolean }) {
  const [list, setList] = useState<Entry[] | null>(null)
  const [ask, setAsk] = useState<string | null>(null)
  const act = useAction()
  const load = useCallback(() => { if (admin && !open) api<Entry[]>('GET', '/auth/sessions').then((l) => setList(Array.isArray(l) ? l : [])).catch(() => setList([])) }, [admin, open])
  useEffect(() => { load() }, [load])
  useEffect(() => { window.addEventListener('skyctl:signed-in', load); return () => window.removeEventListener('skyctl:signed-in', load) }, [load])
  const devices = (list ?? []).filter((e) => e.kind !== 'token')
  return (
    <section aria-labelledby="sec-dev" data-testid="devices">
      <h2 className="subhead" id="sec-dev">{t('access.devices_with_access')}</h2>
      {open && <p className="hint-text">{t('access.devices_none_open')}</p>}
      {!open && list && devices.length === 0 && <p className="hint-text">{t('access.devices_none')}</p>}
      <ul className="dev-list">
        {devices.map((d) => (
          <li key={d.id} className="acc-row" data-testid="device-row">
            <div className="acc-main">
              <strong>{d.label || t('access.unnamed')}</strong>
              {d.current && <Badge tone="info">{t('access.this_device_tag')}</Badge>}
              <Badge>{roleName(d.role)}</Badge>
              <span className="hint-text">{[d.last_address, d.last_seen ? t('access.last_seen', { when: whenText(d.last_seen) }) : ''].filter(Boolean).join(' · ')}</span>
            </div>
            {!d.current && ask !== d.id && <button type="button" className="small" onClick={() => setAsk(d.id)}>{t('access.sign_out')}</button>}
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
      </ul>
      <ErrorLine error={act.err} />
    </section>
  )
}

const EXPIRY = [{ id: '30', days: 30 }, { id: '90', days: 90 }, { id: '365', days: 365 }, { id: 'never', days: null }] as const

/** Tokens for scripts and the MCP server: always a `device`, shown once, revoked here. */
function Tokens({ admin, open }: { admin: boolean; open: boolean }) {
  const [list, setList] = useState<Entry[]>([])
  const [label, setLabel] = useState('')
  const [expires, setExpires] = useState<'30' | '90' | '365' | 'never'>('90')
  const [made, setMade] = useState<{ token: string; label: string } | null>(null)
  const [copied, setCopied] = useState(false)
  const [ask, setAsk] = useState<string | null>(null)
  const act = useAction()
  const load = useCallback(() => { if (admin) api<Entry[]>('GET', '/auth/sessions').then((l) => setList((Array.isArray(l) ? l : []).filter((e) => e.kind === 'token'))).catch(() => {}) }, [admin])
  useEffect(() => { load() }, [load])
  const create = () => act.run(async () => {
    const days = EXPIRY.find((x) => x.id === expires)?.days ?? null
    const r = await api<{ id: string; token: string }>('POST', '/auth/tokens', days == null ? { label: label.trim() } : { label: label.trim(), expires_days: days })
    setMade({ token: r.token, label: label.trim() }); setCopied(false); setLabel(''); load()
  })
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
      <div className="field">
        <label htmlFor="tok-label">{t('access.token_name')}</label>
        <input id="tok-label" value={label} maxLength={40} onChange={(e) => setLabel(e.target.value)} />
      </div>
      <Segmented label={t('access.token_expires')} value={expires} onChange={setExpires} options={[
        { id: '30', label: t('access.expires_days', { count: 30 }) }, { id: '90', label: t('access.expires_days', { count: 90 }) },
        { id: '365', label: t('access.expires_days', { count: 365 }) }, { id: 'never', label: t('access.expires_never') }]} />
      <button type="button" className="wide" disabled={!label.trim() || act.busy || open} aria-describedby={open ? 'tok-open' : !label.trim() ? 'tok-why' : undefined} data-testid="token-create" onClick={create}>{t('access.new_token')}</button>
      {open && <p className="hint-text gate-why" id="tok-open" role="note">{t('access.set_password_first')}</p>}
      {!open && !label.trim() && <p className="hint-text gate-why" id="tok-why" role="note">{t('access.token_name_first')}</p>}
      <ErrorLine error={act.err} />
      <ul className="dev-list">
        {list.map((k) => (
          <li key={k.id} className="acc-row" data-testid="token-row">
            <div className="acc-main"><strong>{k.label}</strong><Badge>{roleName(k.role)}</Badge><span className="hint-text">{k.last_seen ? t('access.last_seen', { when: whenText(k.last_seen) }) : t('access.never_used')}</span>{k.origin && <span className="hint-text" data-testid="token-origin">{t('access.token_for_page', { origin: k.origin })}</span>}</div>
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
        ))}
      </ul>
    </section>
  )
}

/** The security log: who signed in, who failed, who changed what (the last 50 records, newest first). */
export function AuditLog({ admin }: { admin: boolean }) {
  const [open, setOpen] = useState(false)
  const [events, setEvents] = useState<AuditEvent[] | null>(null)
  const [err, setErr] = useState<string | null>(null)
  useEffect(() => {
    if (!open || !admin) return
    // the newest 50: ask where the log ends (one record), then for what follows the 50th from the end
    api<{ head?: number }>('GET', '/audit?limit=1')
      .then((h) => api<{ events?: AuditEvent[] }>('GET', `/audit?since=${Math.max(0, (h.head ?? 0) - 50)}&limit=50`))
      .then((r) => { setEvents((r.events ?? []).slice(-50).reverse()); setErr(null) })
      .catch((e: Error) => setErr(e.message))
  }, [open, admin])
  return (
    <Disclosure title={t('access.log')} open={open} onToggle={setOpen} tour="settings-audit">
      {!admin ? <p className="hint-text gate-why" role="note">{t('access.only_admin')}</p> : (
        <>
          <ErrorLine error={err} />
          {events && events.length === 0 && <p className="hint-text">{t('access.log_empty')}</p>}
          <ul className="audit-list" data-testid="audit-list">
            {(events ?? []).map((e) => (
              <li key={e.seq}><span className="hint-text">{whenText(e.t)}</span> <code>{e.event}</code>{e.actor?.label ? ` · ${e.actor.label}` : ''}{e.address ? ` · ${e.address}` : ''}</li>
            ))}
          </ul>
        </>
      )}
    </Disclosure>
  )
}
