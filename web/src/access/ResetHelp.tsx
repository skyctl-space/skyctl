import { rich, t } from '../i18n'
import { useAuth } from './auth'

/**
 * What to do when the password is lost, in plain words (ADR 0066): there is no email and no account, someone has to be at the box. Two ways, and what
 * both do. Shown on the sign-in sheet ("Forgot the password?"), in the wizard's password step and on the Security page.
 */
export function ResetHelp() {
  // the Windows and macOS apps (ADR 0094): no SSH, no sudo and no card to take out; the box says so before anybody has signed in
  const platform = useAuth().hello?.platform
  if (platform === 'macos') {
    return (
      <div data-testid="reset-help">
        <p>{t('access.forgot_intro')}</p>
        <p className="hint-text">{t('macos.forgot_hint')}</p>
        <pre className="auth-cmd" tabIndex={0}>/Applications/SkyCtl.app/Contents/MacOS/skyctl-server --reset-password</pre>
        <p className="hint-text">{t('access.forgot_code_hint')}</p>
        <p className="hint-text">{t('access.forgot_effect')}</p>
      </div>
    )
  }
  if (platform === 'windows') {
    return (
      <div data-testid="reset-help">
        <p>{t('access.forgot_intro')}</p>
        <p className="hint-text">{t('windows.forgot_hint')}</p>
        <pre className="auth-cmd" tabIndex={0}>"%LOCALAPPDATA%\SkyCtl\skyctl-server.exe" --reset-password</pre>
        <p className="hint-text">{t('access.forgot_code_hint')}</p>
        <p className="hint-text">{t('access.forgot_effect')}</p>
      </div>
    )
  }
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
