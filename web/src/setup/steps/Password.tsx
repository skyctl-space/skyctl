import { useState } from 'react'
import { authCall, onPlainHttp, refreshAuth } from '../../access/auth'
import { MIN_PASSWORD, PasswordField } from '../../access/PasswordField'
import { ResetHelp } from '../../access/ResetHelp'
import { Disclosure, ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'

/** What the wizard gives a step: the buttons are the wizard's, the step says what it does and when Next is allowed. */
export interface StepProps { onNext: () => void; onBack: () => void }

/**
 * Wizard step 4 of 5, "Protect this box" (S4, A3, A3b, A3c). A password now, or Skip with its cost said first (an inline confirm, not a dialog of the
 * browser). One field with Show / Hide: a visible password beats a typo-checked hidden one on a phone. After it is saved the page already holds a
 * session (the setter is signed in), so nothing asks for the password again.
 */
export function PasswordStep({ onNext, onBack }: StepProps) {
  const [pw, setPw] = useState('')
  const [skip, setSkip] = useState(false)
  const act = useAction()
  const short = [...pw].length < MIN_PASSWORD
  const save = () => act.run(async () => {
    const r = await authCall('PUT', '/auth/password', { new: pw })
    if (!r.ok) throw new Error(t('access.password_not_saved', { reason: r.error ?? String(r.status) }))
    await refreshAuth()
    onNext()
  })
  return (
    <div data-testid="setup-password" data-tour="setup-password">
      <h2>{t('access.step_title')}</h2>
      <p>{t('access.step_intro')}</p>
      <PasswordField label={t('access.password')} value={pw} onChange={setPw} autoComplete="new-password" strength describedBy={short ? 'step-pw-why' : undefined} />
      {onPlainHttp() && <p className="hint-text" role="note">{t('access.step_http')}</p>}
      <Disclosure title={t('access.if_you_forget')}><ResetHelp /></Disclosure>
      <ErrorLine error={act.err} />
      {skip && (
        <div className="confirm" role="alertdialog" aria-label={t('access.skip_title')} data-testid="skip-confirm">
          <p><strong>{t('access.skip_title')}</strong></p>
          <p>{t('access.skip_text')}</p>
          <div className="btnrow tight">
            <button type="button" className="primary grow" onClick={() => setSkip(false)}>{t('access.set_a_password')}</button>
            <button type="button" className="grow" data-testid="skip-anyway" onClick={onNext}>{t('access.skip_anyway')}</button>
          </div>
        </div>
      )}
      <div className="btnrow end">
        <button type="button" onClick={onBack}>{t('access.back')}</button>
        <span className="btnrow tight">
          {!skip && <button type="button" data-tour="setup-skip" onClick={() => setSkip(true)}>{t('access.skip_for_now')}</button>}
          <button type="button" className="primary" disabled={short || act.busy} aria-describedby={short ? 'step-pw-why' : undefined} data-tour="setup-next" onClick={save}>{t('access.set_password')}</button>
        </span>
      </div>
      {short && <p className="hint-text gate-why" id="step-pw-why" role="note">{t('access.at_least', { count: MIN_PASSWORD })}</p>}
    </div>
  )
}
