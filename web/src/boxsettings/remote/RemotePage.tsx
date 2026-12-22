import { useCallback, useEffect, useRef, useState } from 'react'
import { copyText } from '../../clipboard'
import { QrCode } from '../../access/QrCode'
import { Disclosure, ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import type { Ctx, Nav } from '../registry'
import { roleName, whenText } from '../security/SecurityPage'
import { getRemote, putIdentities, tailscaleAction, type Action, type ActionResult, type IdentityRole, type RemoteInfo } from './api'
import { rememberRemote } from './section'

/** What Install runs when the box cannot do it by itself: the same two lines the box shows after a failed install. */
const MANUAL_COMMANDS = ['curl -fsSL https://tailscale.com/install.sh | sh', 'sudo tailscale up --operator=skyctl']

const fmtClock = (s: number): { minutes: number; seconds: string } => ({ minutes: Math.floor(s / 60), seconds: String(s % 60).padStart(2, '0') })

/** A line of a command or an address with its Copy button. When the browser refuses the copy, the text is selected and the page says so. */
export function CopyLine({ text, label, copyLabel }: { text: string; label: string; copyLabel?: string }) {
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle')
  const input = useRef<HTMLInputElement>(null)
  const copy = async (host: HTMLElement) => {
    const ok = await copyText(text, host)
    setState(ok ? 'copied' : 'failed')
    if (!ok) { input.current?.focus(); input.current?.select() }
  }
  return (
    <>
      <div className="remote-copy">
        <input ref={input} readOnly className="token-text" aria-label={label} value={text} onFocus={(e) => e.currentTarget.select()} onClick={(e) => e.currentTarget.select()} />
        <button type="button" className="small" onClick={(e) => void copy(e.currentTarget.parentElement ?? document.body)}>{state === 'copied' ? t('access.copied') : copyLabel ?? t('access.copy')}</button>
      </div>
      {state === 'failed' && <p className="hint-text" role="status">{t('remote.copy_failed')}</p>}
    </>
  )
}

const CONSOLE_URL = 'https://login.tailscale.com/admin/machines'
/** A key that ends within this many days is a warning; further off it is a calm note. */
const KEY_SOON_DAYS = 14
/** Where the one-time HTTPS consent is given in a Tailscale account (the DNS page). */
const HTTPS_CONSENT_URL = 'https://login.tailscale.com/admin/dns'
const HINT_KEY = 'skyctl.secure_hint_dismissed'


/** The phone's share sheet, where the browser has one (a secure page only): the address goes to whatever app the person picks. */
function ShareButton({ address }: { address: string }) {
  if (typeof navigator.share !== 'function') return null
  // a share sheet closed without a choice rejects: nothing to say
  return <button type="button" className="small" onClick={() => { void navigator.share({ url: address }).catch(() => {}) }}>{t('remote.share_address')}</button>
}

/**
 * "Invite a friend": SkyCtl sends nothing, so this is what the owner sends: the Tailscale sharing link (made in Tailscale's console, the box holds no
 * Tailscale API key) and a short message with the address and the friend's steps. The message never carries a password or a pairing code.
 */
function InviteCard({ address }: { address: string | null }) {
  const [state, setState] = useState<'idle' | 'copied' | 'failed'>('idle')
  const message = address ? t('remote.invitation', { address }) : ''
  const copy = async (host: HTMLElement) => setState((await copyText(message, host)) ? 'copied' : 'failed')
  return (
    <section aria-labelledby="rem-share" data-testid="remote-share">
      <h2 className="subhead" id="rem-share">{t('remote.share_title')}</h2>
      <p className="hint-text">{t('remote.share_note')}</p>
      <ol className="remote-steps">
        <li>{t('remote.share_step_1')}</li>
        <li>{t('remote.share_step_2')}</li>
        <li>{t('remote.share_step_3')}</li>
      </ol>
      <a className="btn-link" href={CONSOLE_URL} target="_blank" rel="noopener noreferrer" data-testid="remote-share-link">{t('remote.share_open_console')}</a>
      {address
        ? (
          <div className="btnrow" data-testid="remote-invite">
            <button type="button" className="wide" onClick={(e) => void copy(e.currentTarget.parentElement ?? document.body)}>{state === 'copied' ? t('remote.invite_copied') : t('remote.copy_invite')}</button>
          </div>
        )
        : <p className="hint-text gate-why" role="note">{t('remote.share_serve_first')}</p>}
      {state === 'failed' && (
        <>
          <p className="hint-text" role="status">{t('remote.copy_failed')}</p>
          <textarea readOnly autoFocus className="token-text" rows={8} aria-label={t('remote.invitation_label')} value={message} onFocus={(e) => e.currentTarget.select()} />
        </>
      )}
      <p className="hint-text" data-testid="remote-nothing-sent">{t('remote.nothing_sent')}</p>
    </section>
  )
}

/** A QR code that opens `text` on the phone: behind a button where the theme is a night one (a bright square beside dark-adapted eyes is a choice). */
export function QrBlock({ text, label, id }: { text: string; label: string; id: string }) {
  const night = document.documentElement.dataset.theme !== 'day'
  const [bright, setBright] = useState(!night)
  return bright
    ? <div className="pair-qr" data-testid={`${id}-qr`}><QrCode text={text} size={200} label={label} />{night && <button type="button" onClick={() => setBright(false)}>{t('access.pair_hide_code')}</button>}</div>
    : <button type="button" className="wide" data-testid={`${id}-show-qr`} onClick={() => setBright(true)}>{t('access.pair_show_bright')}</button>
}

/**
 * Settings > Remote access (ADR 0069, the setup track's slice 3): Tailscale as the one way in from away. The page shows where things stand and the
 * ONE next step, in the order the box needs them: a password, Tailscale installed, signed in, HTTPS certificates in the tailnet, served; then who
 * may sign in by their Tailscale login, and how to share the box with a friend without adding them to your tailnet. It reads `GET /api/remote` every
 * few seconds (every two while an install or a sign-in is under way) and never assumes that the box did what it was asked.
 * Install and Sign in are greyed while a recording runs (the box refuses them: they change the network).
 */
export function RemotePage({ c, nav }: { c: Ctx; nav: Nav }) {
  void nav
  const admin = c.role === 'admin'
  const [info, setInfo] = useState<RemoteInfo | null>(null)
  const [denied, setDenied] = useState(false)
  const [busy, setBusy] = useState<Action | null>(null)
  const [fail, setFail] = useState<{ message?: string; commands: string[]; install?: boolean } | null>(null)
  const [signing, setSigning] = useState(false)
  const [loginLink, setLoginLink] = useState<string | null>(null)
  const [elapsed, setElapsed] = useState(0)
  const [lostLink, setLostLink] = useState(false)
  const [askOut, setAskOut] = useState(false)
  const [hintGone, setHintGone] = useState(() => { try { return sessionStorage.getItem(HINT_KEY) === '1' } catch { return false } })
  const alive = useRef(true)
  useEffect(() => { alive.current = true; return () => { alive.current = false } }, [])

  const load = useCallback(async () => {
    try {
      const r = await getRemote()
      if (!alive.current) return
      if (r.info) { setInfo(r.info); setDenied(false); rememberRemote(r.info) } else if (r.status === 401 || r.status === 403) setDenied(true)
    } catch { /* the box did not answer: the next look tries again */ }
  }, [])
  const state = info?.tailscale.state
  const quick = busy === 'install' || signing
  useEffect(() => {
    void load()
    const id = window.setInterval(() => { void load() }, quick ? 2000 : 8000)
    return () => window.clearInterval(id)
  }, [load, quick])
  useEffect(() => {
    if (busy !== 'install') return
    setElapsed(0)
    const id = window.setInterval(() => setElapsed((s) => s + 1), 1000)
    return () => window.clearInterval(id)
  }, [busy])
  // a sign-in that went through ends the "waiting" and the link
  useEffect(() => { if (state === 'running') { setSigning(false); setLoginLink(null) } }, [state])

  const run = async (action: Action) => {
    setBusy(action); setFail(null); setLostLink(false)
    const r: ActionResult = await tailscaleAction(action)
    if (!alive.current) return
    setBusy(null)
    if (action === 'login' && r.ok) {
      const url = typeof r.data.auth_url === 'string' ? r.data.auth_url : null
      setLoginLink(url); setSigning(!!url)
    } else if (!r.ok && r.status === 0) {
      // no answer in time: the box may be at work, the page reads it again and says so
      setLostLink(true)
    } else if (!r.ok) {
      setFail({ message: r.message, commands: r.commands, install: action === 'install' })
    }
    if (action === 'logout' && r.ok) { setAskOut(false); setSigning(false); setLoginLink(null) }
    await load()
  }

  const why = !admin ? t('access.only_admin') : undefined
  if (denied || (!admin && !info)) {
    return (
      <div data-testid="remote-page" data-state="admin-only">
        <p className="hint-text">{t('remote.intro')}</p>
        <p className="hint-text gate-why" role="note" data-testid="remote-admin-only">{t('remote.admin_only')}</p>
      </div>
    )
  }
  if (!info) return <div data-testid="remote-page" data-state="loading"><p className="hint-text" role="status">{t('remote.loading')}</p></div>

  const ts = info.tailscale
  const link = loginLink ?? ts.auth_url
  const recording = c.recording
  const shownState = !info.password_set ? 'needs-password' : ts.state === 'running' ? (ts.serving ? 'serving' : ts.https ? 'connected' : 'https-off') : ts.state === 'not_installed' ? 'not-installed' : ts.state === 'unknown' ? 'trouble' : 'signed-out'
  const address = ts.dns_name ? `https://${ts.dns_name}` : null
  const onSecure = window.location.protocol === 'https:'
  const showHint = !!address && ts.https && ts.serving === true && !onSecure && !hintGone
  const keySoon = !!ts.key_expiry && Date.parse(ts.key_expiry) - Date.now() < KEY_SOON_DAYS * 86_400_000

  return (
    <div data-testid="remote-page" data-state={shownState}>
      <p className="hint-text">{t('remote.intro')}</p>

      {showHint && (
        <div className="needs" role="note" data-testid="remote-secure-hint">
          <p>{t('remote.plain_hint')}</p>
          <div className="btnrow tight">
            <a className="btn-link grow" href={address ?? undefined} data-testid="remote-hint-open">{t('remote.open_secure')}</a>
            <button type="button" className="grow" data-testid="remote-hint-dismiss" onClick={() => { try { sessionStorage.setItem(HINT_KEY, '1') } catch { /* private mode */ } setHintGone(true) }}>{t('remote.plain_hint_dismiss')}</button>
          </div>
        </div>
      )}

      {!info.password_set && (
        <div className="needs" data-testid="remote-needs-password">
          <p><b>{t('remote.needs_password_title')}</b> {t('remote.needs_password')}</p>
          <div className="btnrow"><button type="button" className="primary" data-testid="remote-open-security" onClick={() => c.openSettings('security')}>{t('remote.open_security')}</button></div>
        </div>
      )}

      {info.password_set && ts.state === 'not_installed' && (
        <section aria-labelledby="rem-install" data-testid="remote-install">
          <h2 className="subhead" id="rem-install">{t('remote.install_title')}</h2>
          <p>{t('remote.install_what')}</p>
          <Disclosure title={t('remote.install_commands_title')}>
            <p className="hint-text">{t('remote.install_commands_hint')}</p>
            <ul className="remote-cmds">{MANUAL_COMMANDS.map((cmd) => <li key={cmd}><code>{cmd}</code></li>)}</ul>
          </Disclosure>
          {busy === 'install' ? (
            <div className="setup-result" role="status" data-testid="remote-installing">
              <p><b>{t('remote.installing')}</b></p>
              <progress aria-label={t('remote.installing')} />
              <p className="hint-text">{t('remote.installing_hint', { minutes: 15 })} {t('remote.installing_elapsed', fmtClock(elapsed))}</p>
            </div>
          ) : (
            <>
              <button type="button" className="primary wide" data-testid="remote-install-button" disabled={!admin || recording} aria-describedby={recording ? 'rem-rec' : why ? 'rem-why' : undefined} onClick={() => void run('install')}>{t('remote.install')}</button>
              {recording && <p className="hint-text gate-why" id="rem-rec" role="note">{t('remote.recording_why')}</p>}
            </>
          )}
          {lostLink && <p className="hint-text" role="status" data-testid="remote-install-lost">{t('remote.install_lost')}</p>}
          {fail?.install && (
            <div className="field-err" role="alert" data-testid="remote-install-failed">
              {fail.message && <p>{fail.message}</p>}
              {fail.commands.length > 0 && (
                <>
                  <p>{t('remote.install_failed_commands')}</p>
                  {fail.commands.map((cmd, i) => <CopyLine key={cmd} text={cmd} label={t('remote.command_n', { n: i + 1 })} />)}
                </>
              )}
            </div>
          )}
        </section>
      )}

      {info.password_set && ['needs_login', 'needs_machine_auth', 'stopped', 'starting', 'no_state'].includes(ts.state) && (
        <section aria-labelledby="rem-login" data-testid="remote-login">
          <h2 className="subhead" id="rem-login">{t('remote.login_title')}</h2>
          {ts.state === 'needs_machine_auth'
            ? <p data-testid="remote-machine-auth">{t('remote.machine_auth')}</p>
            : <p>{ts.state === 'needs_login' ? t('remote.login_what') : t('remote.login_not_connected')}</p>}
          {link && ts.state !== 'needs_machine_auth' && (
            <div className="setup-result" data-testid="remote-login-link">
              <p><a href={link} target="_blank" rel="noopener noreferrer" data-testid="remote-login-url">{t('remote.login_open_link')}</a></p>
              <p className="hint-text">{t('remote.login_on_phone')}</p>
              <QrBlock text={link} label={t('remote.login_qr_label')} id="remote-login" />
              <p className="hint-text" role="status">{t('remote.login_waiting')}</p>
            </div>
          )}
          {ts.state !== 'needs_machine_auth' && (
            <>
              <button type="button" className={link ? 'wide' : 'primary wide'} data-testid="remote-login-button" disabled={!admin || busy === 'login' || recording} aria-describedby={recording ? 'rem-rec2' : undefined} onClick={() => void run('login')}>{link ? t('remote.login_new_link') : t('remote.login')}</button>
              {recording && <p className="hint-text gate-why" id="rem-rec2" role="note">{t('remote.recording_why')}</p>}
            </>
          )}
          {fail && !fail.install && fail.message && <p className="field-err" role="alert">{fail.message}</p>}
        </section>
      )}

      {info.password_set && ts.state === 'unknown' && (
        <section data-testid="remote-trouble">
          <h2 className="subhead">{t('remote.trouble_title')}</h2>
          <p>{t('remote.trouble')}</p>
          {ts.error && <p className="hint-text"><code>{ts.error}</code></p>}
          <button type="button" className="wide" onClick={() => void load()}>{t('remote.check_again')}</button>
        </section>
      )}

      {info.password_set && ts.state === 'running' && (
        <section aria-labelledby="rem-conn" data-testid="remote-connected">
          <h2 className="subhead" id="rem-conn">{t('remote.connected_title')}</h2>
          {keySoon && (
            <p className="field-err" role="note" data-testid="remote-key-expiry">
              {t('remote.key_expires_soon', { when: whenText(ts.key_expiry ?? '') })} <a href={CONSOLE_URL} target="_blank" rel="noopener noreferrer">{t('remote.admin_console')}</a>
            </p>
          )}

          {!ts.https && (
            <div className="needs" data-testid="remote-https-off">
              <p><b>{t('remote.https_off_title')}</b> {t('remote.https_off')}</p>
              <p className="hint-text">{t('remote.https_public_name')}</p>
              {ts.dns_name && <p data-testid="remote-https-published">{t('remote.https_published_name', { name: ts.dns_name })}</p>}
              <p className="hint-text" data-testid="remote-https-label">{t('remote.https_label_note')}</p>
              {info.host_rename === false ? (
                <div data-testid="remote-https-cannot-rename">
                  <p className="hint-text">{t('remote.https_rename_cannot')}</p>
                  <ul className="hint-text">
                    <li>{t('remote.https_rename_console')}</li>
                    <li>{t('remote.https_rename_computer')}</li>
                  </ul>
                </div>
              ) : (
                <p className="hint-text">{t('remote.https_neutral_name')}</p>
              )}
              <a className="btn-link" href={HTTPS_CONSENT_URL} target="_blank" rel="noopener noreferrer" data-testid="remote-https-consent">{t('remote.https_consent_button')}</a>
              <div className="btnrow">
                {info.host_rename === false
                  ? <a className="btn-link" href={CONSOLE_URL} target="_blank" rel="noopener noreferrer" data-testid="remote-https-console">{t('remote.admin_console')}</a>
                  : <button type="button" onClick={() => c.openSettings('box')}>{t('remote.https_rename')}</button>}
                <button type="button" onClick={() => void load()}>{t('remote.check_again')}</button>
              </div>
            </div>
          )}

          {ts.https && ts.serving === false && (
            <>
              <p>{t('remote.serve_what')}</p>
              <button type="button" className="primary wide" data-testid="remote-serve" disabled={!admin || busy === 'serve'} onClick={() => void run('serve')}>{t('remote.serve')}</button>
            </>
          )}
          {ts.https && ts.serving === null && <p className="hint-text" role="note" data-testid="remote-serve-unknown">{t('remote.serve_unknown')}</p>}
          {ts.https && ts.serving !== false && address && (
            <div className="setup-result" data-testid="remote-serving">
              {ts.serving && <p><b>{t('remote.serving_title')}</b></p>}
              <p className="hint-text" data-testid="remote-secure-why">{t('remote.secure_why')}</p>
              {onSecure
                ? <p role="status" data-testid="remote-on-secure"><b>{t('remote.on_secure')}</b></p>
                : <a className="btn-link" href={address} data-testid="remote-open-secure">{t('remote.open_secure')}</a>}
              <p className="hint-text">{t('remote.serving_address')}</p>
              <CopyLine text={address} label={t('remote.serving_address_label')} copyLabel={t('remote.copy_link')} />
              <div className="btnrow"><ShareButton address={address} /></div>
              <QrBlock text={address} label={t('remote.serving_qr_label')} id="remote-serving" />
            </div>
          )}
          {fail && !fail.install && fail.message && <p className="field-err" role="alert" data-testid="remote-action-failed">{fail.message}</p>}
        </section>
      )}

      {ts.funnel && (
        <div className="needs bad" role="alert" data-testid="remote-funnel">
          <p><b>{t('remote.funnel_title')}</b> {t('remote.funnel_text')}</p>
          <div className="btnrow"><button type="button" className="danger" disabled={!admin || busy === 'unserve'} onClick={() => void run('unserve')}>{t('remote.funnel_turn_off')}</button></div>
        </div>
      )}

      {info.password_set && ts.state !== 'not_installed' && (
        <InviteCard address={ts.https && ts.serving !== false ? address : null} />
      )}

      {info.password_set && ts.state !== 'not_installed' && (
        <Identities info={info} admin={admin} onSaved={load} />
      )}

      {info.password_set && ts.state !== 'not_installed' && ts.state !== 'needs_login' && (
        <section data-testid="remote-details-section">
          <Disclosure title={t('remote.details_title')}>
            <div data-testid="remote-details">
              {ts.state === 'running' && (
                <>
                  <dl className="settings-facts">
                    {ts.dns_name && <div><dt>{t('remote.tailnet_name')}</dt><dd data-testid="remote-name">{ts.dns_name}</dd></div>}
                    {ts.ips.length > 0 && <div><dt>{t('remote.addresses')}</dt><dd data-testid="remote-ips">{ts.ips.join(', ')}</dd></div>}
                    {ts.login && <div><dt>{t('remote.signed_in_as')}</dt><dd>{ts.login}</dd></div>}
                  </dl>
                  {!keySoon && ts.key_expiry && <p className="hint-text" data-testid="remote-key-expiry">{t('remote.key_expires', { when: whenText(ts.key_expiry) })} <a href={CONSOLE_URL} target="_blank" rel="noopener noreferrer">{t('remote.admin_console')}</a></p>}
                  {!ts.key_expiry && <p className="hint-text">{t('remote.key_no_expiry')}</p>}
                </>
              )}
              <p className="hint-text">{t('remote.rules_text')}</p>
              {ts.serving && (
                <button type="button" className="wide" data-testid="remote-unserve" disabled={!admin || busy === 'unserve'} onClick={() => void run('unserve')}>{t('remote.unserve')}</button>
              )}
              <h3 className="subhead" id="rem-out">{t('remote.logout_title')}</h3>
              <p className="hint-text">{t('remote.logout_what')}</p>
              {!askOut
                ? <button type="button" className="wide" data-testid="remote-logout" disabled={!admin || busy === 'logout'} onClick={() => setAskOut(true)}>{t('remote.logout')}</button>
                : (
                  <div className="confirm" role="alertdialog" aria-label={t('remote.logout')} data-testid="remote-logout-confirm">
                    <p>{t('remote.logout_confirm')}</p>
                    <div className="btnrow tight">
                      <button type="button" className="grow" onClick={() => setAskOut(false)}>{t('access.cancel')}</button>
                      <button type="button" className="danger grow" disabled={busy === 'logout'} onClick={() => void run('logout')}>{t('remote.logout')}</button>
                    </div>
                  </div>
                )}
            </div>
          </Disclosure>
        </section>
      )}
      {why && <p className="hint-text gate-why" id="rem-why" role="note">{why}</p>}
    </div>
  )
}

/** Who may come in over Tailscale, by their Tailscale login: the whole table, saved at once (`PUT /api/remote/identities`). Two roles only. */
function Identities({ info, admin, onSaved }: { info: RemoteInfo; admin: boolean; onSaved: () => Promise<void> }) {
  const saved = info.identities
  const [rows, setRows] = useState<[string, IdentityRole][]>(() => Object.entries(saved))
  const [login, setLogin] = useState('')
  const [role, setRole] = useState<IdentityRole>('device')
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [done, setDone] = useState(false)
  const key = (r: [string, IdentityRole][]) => JSON.stringify([...r].sort((a, b) => a[0].localeCompare(b[0])))
  const dirty = key(rows) !== key(Object.entries(saved))
  // what the box holds changed under an untouched table (another device saved): follow it
  const savedKey = key(Object.entries(saved))
  useEffect(() => { if (!dirty) setRows(Object.entries(saved)) }, [savedKey]) // eslint-disable-line react-hooks/exhaustive-deps
  const owner = info.tailscale.login
  const valid = /^[^@\s]+@[^@\s]+$/.test(login.trim()) && !rows.some(([l]) => l.toLowerCase() === login.trim().toLowerCase())
  const save = async (list: [string, IdentityRole][] = rows) => {
    setBusy(true); setErr(null)
    const r = await putIdentities(Object.fromEntries(list))
    setBusy(false)
    if (!r.ok) { setErr(r.message ?? null); return }
    setDone(true)
    await onSaved()
  }
  // every change is written at once; when the write fails the row stays staged (and the error is written), so nothing is lost
  const change = (next: [string, IdentityRole][]) => { setRows(next); setDone(false); void save(next) }
  return (
    <section aria-labelledby="rem-ids" data-testid="remote-identities">
      <h2 className="subhead" id="rem-ids">{t('remote.logins_title')}</h2>
      <p className="hint-text">{t('remote.logins_hint')}</p>
      <fieldset className="settings-fieldset" disabled={!admin}>
        {rows.length === 0 && <p className="hint-text" data-testid="remote-logins-none">{t('remote.logins_none')}</p>}
        {rows.length === 0 && owner && (
          <button type="button" className="wide" data-testid="remote-offer-owner" onClick={() => change([...rows, [owner, 'admin']])}>{t('remote.login_offer_owner', { login: owner })}</button>
        )}
        <ul className="dev-list">
          {rows.map(([l, r], i) => (
            <li key={l} className="dev-row login-row" data-testid="remote-login-row">
              <strong className="login-name">{l}</strong>
              <select aria-label={t('remote.login_role_of', { login: l })} value={r} onChange={(e) => { const v = e.target.value as IdentityRole; change(rows.map((y, j) => (j === i ? [y[0], v] : y))) }}>
                <option value="device">{roleName('device')}</option>
                <option value="admin">{roleName('admin')}</option>
              </select>
              <button type="button" className="small" onClick={() => change(rows.filter((_, j) => j !== i))}>{t('remote.login_remove')}</button>
              {r === 'admin' && l.toLowerCase() !== (owner ?? '').toLowerCase() && <p className="hint-text login-warn" role="note">{t('remote.admin_warning')}</p>}
            </li>
          ))}
        </ul>
        <div className="login-add">
          <div className="field login-add-login">
            <label htmlFor="rem-login-in">{t('remote.login_add_label')}</label>
            <input id="rem-login-in" type="email" inputMode="email" autoCapitalize="none" autoCorrect="off" spellCheck={false} placeholder="name@example.com" value={login} onChange={(e) => setLogin(e.target.value)} />
          </div>
          <label className="field" htmlFor="rem-role-in">
            <span>{t('remote.login_add_role')}</span>
            <select id="rem-role-in" value={role} onChange={(e) => setRole(e.target.value as IdentityRole)}>
              <option value="device">{roleName('device')}</option>
              <option value="admin">{roleName('admin')}</option>
            </select>
          </label>
        </div>
        {role === 'admin' && <p className="hint-text" role="note">{t('remote.admin_warning')}</p>}
        <button type="button" className="wide" data-testid="remote-login-add" disabled={!valid || busy} aria-describedby={!valid && login ? 'rem-add-why' : undefined} onClick={() => { change([...rows, [login.trim(), role]]); setLogin('') }}>{t('remote.login_add')}</button>
        {login && !valid && <p className="hint-text gate-why" id="rem-add-why" role="note">{t('remote.login_add_why')}</p>}
        <Disclosure title={t('remote.roles_title')}>
          <p><b>{roleName('device')}.</b> {t('access.role_device_text')}</p>
          <p><b>{roleName('admin')}.</b> {t('access.role_admin_text')}</p>
        </Disclosure>
        {dirty && <button type="button" className="primary wide" data-testid="remote-logins-save" disabled={busy} onClick={() => void save()}>{t('remote.logins_save')}</button>}
      </fieldset>
      {done && !dirty && <p className="hint-text" role="status" data-testid="remote-logins-saved">{t('remote.logins_saved')}</p>}
      <ErrorLine error={err} />
    </section>
  )
}
