import { rich, t } from '../i18n'

/**
 * What to do when the password is lost, in plain words (ADR 0066): there is no email and no account, someone has to be at the box. Two ways, and what
 * both do. Shown on the sign-in sheet ("Forgot the password?"), in the wizard's password step and on the Security page.
 */
export function ResetHelp() {
  return (
    <div data-testid="reset-help">
      <p>{t('access.forgot_intro')}</p>
      <h3 className="modal-sub">{t('access.forgot_with_keyboard')}</h3>
      <p className="hint-text">{t('access.forgot_with_keyboard_hint')}</p>
      <pre className="auth-cmd" tabIndex={0}>sudo skyctl-server --reset-password</pre>
      <p className="hint-text">{t('access.forgot_code_hint')}</p>
      <h3 className="modal-sub">{t('access.forgot_with_card')}</h3>
      <p className="hint-text">{rich('access.forgot_with_card_hint')}</p>
      <p className="hint-text">{t('access.forgot_effect')}</p>
    </div>
  )
}
