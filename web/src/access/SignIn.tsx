import { useEffect, useState } from 'react'
import { Modal } from '../components/Modal'
import { ErrorLine, Switch, useAction } from '../components/ui'
import { t, rich } from '../i18n'
import { authCall, closeSheet, guessDeviceName, refreshAuth, showSheet, signIn, useAuth } from './auth'
import { MIN_PASSWORD, PasswordField } from './PasswordField'
import { ResetHelp } from './ResetHelp'
import { clock, useCountdown } from './useCountdown'

/**
 * The sign-in sheet (B1, B2 of the first-run design): opened over the page by a 401, it keeps the page where it was. Four views of one sheet:
 * the password, "Forgot the password?" (the plain reset instructions: someone at the box), "I have a 6-digit code" (a pairing code from an Admin's
 * phone) and the reset page (the code the box printed, then a new password).
 */
function LockedView() {
  return (
    <>
      <div className="modal-body" data-testid="box-locked">
        <p className="field-err" role="alert">{t('access.box_locked')}</p>
        <p className="hint-text">{t('access.box_locked_more')}</p>
        <ResetHelp />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" className="grow" onClick={closeSheet}>{t('access.not_now')}</button>
          <button type="button" className="primary grow" onClick={() => showSheet('reset')}>{t('access.have_reset_code')}</button>
        </div>
      </div>
    </>
  )
}

export function SignInSheet() {
  const { sheet, hello, claiming, boxLocked } = useAuth()
  if (!sheet || claiming) return null
  const name = hello?.name ?? ''
  const title = sheet.why === 'needed' ? t('access.signin_title', { box_name: name })
    : sheet.why === 'forgot' ? t('access.forgot_title')
    : sheet.why === 'code' ? t('access.code_title')
    : t('access.reset_title')
  return (
    <Modal title={title} onClose={closeSheet} className="auth-modal">
      <div className="modal-view" data-testid="signin-sheet" data-view={sheet.why}>
        {sheet.why === 'needed' && (boxLocked ? <LockedView /> : <PasswordView />)}
        {sheet.why === 'forgot' && <ForgotView />}
        {sheet.why === 'code' && <CodeView />}
        {sheet.why === 'reset' && <ResetView />}
      </div>
    </Modal>
  )
}

function PasswordView() {
  const [password, setPassword] = useState('')
  const [remember, setRemember] = useState(true)
  const [wrong, setWrong] = useState<null | { triesLeft: number | null }>(null)
  const [until, setUntil] = useState<number | null>(null)
  const [pace, setPace] = useState(false) // the wait is the box's pace for everyone, not this phone's own
  const [fail, setFail] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const left = useCountdown(until)
  const locked = until != null && left > 0
  useEffect(() => { if (until != null && left === 0) setUntil(null) }, [until, left])
  const submit = async () => {
    if (!password || busy || locked) return
    setBusy(true); setFail(null)
    const r = await signIn(password, remember)
    setBusy(false)
    if (r.ok) return
    if (r.kind === 'wrong') { setWrong({ triesLeft: r.triesLeft }); setPassword('') }
    else if (r.kind === 'locked') { setUntil(Date.now() + r.waitS * 1000); setPace(r.throttled); setWrong(null) }
    else if (r.kind === 'error') setFail(t('access.signin_failed', { reason: r.message }))
  }
  return (
    <>
      <form className="modal-body" onSubmit={(e) => { e.preventDefault(); void submit() }}>
        <PasswordField label={t('access.password')} value={password} onChange={setPassword} autoComplete="current-password" disabled={locked} invalid={!!wrong} describedBy={locked ? 'signin-locked' : wrong ? 'signin-wrong' : undefined} />
        {wrong && !locked && <p className="field-err" id="signin-wrong" role="alert">{wrong.triesLeft != null ? t('access.wrong_tries_left', { count: wrong.triesLeft }) : t('access.wrong')}</p>}
        {locked && (
          <div id="signin-locked" role="alert" data-testid="signin-locked">
            {pace
              ? <p className="field-err" data-testid="signin-throttled">{t('access.throttled', clock(left))}</p>
              : <><p className="field-err">{t('access.locked', clock(left))}</p><p className="hint-text">{t('access.locked_more')}</p></>}
          </div>
        )}
        <ErrorLine error={fail} />
        <Switch checked={remember} onChange={setRemember} label={t('access.remember')} hint={t('access.remember_hint')} />
        <p className="hint-text" role="note">{t('access.not_encrypted_typing')}</p>
        <div className="btnrow wrap">
          <button type="button" className="linklike" onClick={() => showSheet('forgot')}>{t('access.forgot')}</button>
          <button type="button" className="linklike" onClick={() => showSheet('code')}>{t('access.have_code')}</button>
        </div>
      </form>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" className="grow" onClick={closeSheet}>{t('access.not_now')}</button>
          <button type="button" className="primary grow" disabled={!password || busy || locked} aria-describedby={locked ? 'signin-locked' : undefined} onClick={() => void submit()}>{busy ? t('access.signing_in') : t('access.signin')}</button>
        </div>
      </div>
    </>
  )
}

/** Someone at the box can reset the password: two ways, written out (nothing is emailed, there is no account). */
function ForgotView() {
  return (
    <>
      <div className="modal-body" data-testid="forgot-view">
        <ResetHelp />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" className="grow" onClick={() => showSheet('needed')}>{t('access.back')}</button>
          <button type="button" className="primary grow" onClick={() => showSheet('reset')}>{t('access.have_reset_code')}</button>
        </div>
      </div>
    </>
  )
}

/** A 6-digit code from an Admin's Add a device page: this browser becomes a device. */
function CodeView() {
  const [code, setCode] = useState('')
  const [name, setName] = useState(guessDeviceName())
  const [err, setErr] = useState<string | null>(null)
  const [until, setUntil] = useState<number | null>(null)
  const [pace, setPace] = useState(false)
  const left = useCountdown(until)
  const act = useAction()
  const locked = until != null && left > 0
  const digits = code.replace(/\D/g, '')
  const go = () => act.run(async () => {
    setErr(null)
    const r = await authCall('POST', '/auth/pair', { code: digits, label: name.trim() || guessDeviceName() })
    if (r.ok) { await refreshAuth(); closeSheet(); window.dispatchEvent(new Event('skyctl:signed-in')); return }
    if (r.status === 429) { setUntil(Date.now() + (r.retryAfterS ?? 60) * 1000); setPace(r.key === 'error.access.throttled'); return }
    setErr(r.data && (r.data as { state?: string }).state === 'expired' ? t('access.code_expired') : t('access.code_wrong'))
  })
  return (
    <>
      <div className="modal-body" data-testid="code-view">
        <p className="hint-text">{t('access.code_intro')}</p>
        <div className="field">
          <label htmlFor="pair-code">{t('access.code_label')}</label>
          <input id="pair-code" inputMode="numeric" autoComplete="one-time-code" maxLength={7} className="pair-code-input" value={code} aria-invalid={!!err || undefined} aria-describedby={err ? 'pair-code-err' : undefined} onChange={(e) => setCode(e.target.value)} />
        </div>
        <div className="field">
          <label htmlFor="pair-name">{t('access.name_this_device')}</label>
          <input id="pair-name" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} />
        </div>
        {err && <p className="field-err" id="pair-code-err" role="alert">{err}</p>}
        {locked && <p className="field-err" role="alert">{pace ? t('access.throttled', clock(left)) : t('access.code_locked', clock(left))}</p>}
        <ErrorLine error={act.err} />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" className="grow" onClick={() => showSheet('needed')}>{t('access.back')}</button>
          <button type="button" className="primary grow" disabled={digits.length !== 6 || act.busy || locked} onClick={go}>{t('access.connect')}</button>
        </div>
      </div>
    </>
  )
}

/** B4: the code the box printed (or that the boot-folder file made), then a new password. */
function ResetView() {
  const [code, setCode] = useState('')
  const [pw, setPw] = useState('')
  const [err, setErr] = useState<string | null>(null)
  const act = useAction()
  const go = () => act.run(async () => {
    setErr(null)
    const r = await authCall('PUT', '/auth/password', { new: pw, reset_code: code.trim() })
    if (r.ok) {
      const s = await signIn(pw, true)
      if (!s.ok) { await refreshAuth(); showSheet('needed') }
      return
    }
    setErr(r.status === 429 ? t('access.reset_locked') : r.status === 400 && r.error ? r.error : t('access.reset_wrong'))
  })
  return (
    <>
      <div className="modal-body" data-testid="reset-view">
        <p className="hint-text">{t('access.reset_intro')}</p>
        <div className="field">
          <label htmlFor="reset-code">{t('access.reset_code')}</label>
          <input id="reset-code" value={code} autoComplete="off" autoCapitalize="off" spellCheck={false} aria-invalid={!!err || undefined} aria-describedby={err ? 'reset-err' : undefined} onChange={(e) => setCode(e.target.value)} />
        </div>
        <PasswordField label={t('access.new_password')} value={pw} onChange={setPw} autoComplete="new-password" strength />
        {err && <p className="field-err" id="reset-err" role="alert">{err}</p>}
        <ErrorLine error={act.err} />
        <div className="more-note">
          <h3 className="modal-sub">{t('access.reset_what')}</h3>
          <p>{t('access.reset_what_text')}</p>
        </div>
        <p className="hint-text">{rich('access.reset_no_code')}</p>
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" className="grow" onClick={() => showSheet('forgot')}>{t('access.back')}</button>
          <button type="button" className="primary grow" disabled={!code.trim() || [...pw].length < MIN_PASSWORD || act.busy} aria-describedby={[...pw].length < MIN_PASSWORD ? 'reset-why' : undefined} onClick={go}>{t('access.reset_do')}</button>
        </div>
        {[...pw].length < MIN_PASSWORD && <p className="hint-text gate-why" id="reset-why" role="note">{t('access.at_least', { count: MIN_PASSWORD })}</p>}
      </div>
    </>
  )
}
