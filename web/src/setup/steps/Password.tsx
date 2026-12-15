import { useState } from 'react'
import { authCall, onPlainHttp, refreshAuth, useAuth } from '../../access/auth'
import { MIN_PASSWORD, PasswordField } from '../../access/PasswordField'
import { ResetHelp } from '../../access/ResetHelp'
import { Disclosure, ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import type { StepProps } from '../types'

/**
 * Wizard step 4 of 5, "Protect this box" (S4, A3, A3b, A3c). A password now, or Skip with its cost said first (an inline confirm, not a dialog of the
 * browser). One field with Show / Hide: a visible password beats a typo-checked hidden one on a phone. After it is saved the page already holds a
 * session (the setter is signed in), so nothing asks for the password again. A box that already has a password (Run setup again) says so and goes on.
 */
export function PasswordStep({ save, go, progress }: StepProps) {
  const { hasPassword } = useAuth()
  const open = !hasPassword // a box that has not answered yet shows the form: the answer is only ever "set" or "open"
  const [pw, setPw] = useState('')
  const [skip, setSkip] = useState(false)
  const act = useAction()
  const short = [...pw].length < MIN_PASSWORD
  const next = () => act.run(async () => { await save({}, 'phone'); go('phone') })
  const set = () => act.run(async () => {
    const r = await authCall('PUT', '/auth/password', { new: pw })
    if (!r.ok) throw new Error(t('access.password_not_saved', { reason: r.error ?? String(r.status) }))
    await refreshAuth()
    await save({}, 'phone')
    go('phone')
  })
  return (
    <>
      <div className="modal-body" data-testid="setup-password">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('access.step_title')}</h3>
        {open ? (
          <>
            <p>{t('access.step_intro')}</p>
            <PasswordField label={t('access.password')} value={pw} onChange={setPw} autoComplete="new-password" strength describedBy={short ? 'step-pw-why' : undefined} />
            {onPlainHttp() && <p className="hint-text" role="note">{t('access.step_http')}</p>}
            <Disclosure title={t('access.if_you_forget')}><ResetHelp /></Disclosure>
          </>
        ) : <p role="status" data-testid="step-password-set">{t('access.password_is_set')}</p>}
        <ErrorLine error={act.err} />
        {skip && (
          <div className="confirm" role="alertdialog" aria-label={t('access.skip_title')} data-testid="skip-confirm">
            <p><strong>{t('access.skip_title')}</strong></p>
            <p>{t('access.skip_text')}</p>
            <div className="btnrow tight">
              <button type="button" className="primary grow" onClick={() => setSkip(false)}>{t('access.set_a_password')}</button>
              <button type="button" className="grow" data-testid="skip-anyway" disabled={act.busy} onClick={next}>{t('access.skip_anyway')}</button>
            </div>
          </div>
        )}
      </div>
      <div className="modal-foot">
        {open && short && <p className="hint-text gate-why" id="step-pw-why" role="note">{t('access.at_least', { count: MIN_PASSWORD })}</p>}
        <div className="btnrow">
          <button type="button" onClick={() => go('location')}>{t('setup.back')}</button>
          <span className="grow" />
          {open && !skip && <button type="button" className="quiet" data-tour="setup-skip" disabled={act.busy} onClick={() => setSkip(true)}>{t('access.skip_for_now')}</button>}
          {open
            ? <button type="button" className="primary" data-tour="setup-next" disabled={short || act.busy} aria-describedby={short ? 'step-pw-why' : undefined} onClick={set}>{t('access.set_password')}</button>
            : <button type="button" className="primary" data-tour="setup-next" disabled={act.busy} onClick={next}>{t('setup.next')}</button>}
        </div>
      </div>
    </>
  )
}
