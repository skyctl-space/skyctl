import { ReactNode, useId } from 'react'
import { t } from '../i18n'

/** The browser only shares its location on a secure page (HTTPS or localhost); the Pi is normally served over plain http://pi.local. */
export const canLocate = () => typeof window !== 'undefined' && !inMacApp() && window.isSecureContext === true && 'geolocation' in navigator

/** The window of the Mac app (desktop/shell marks it): it is never given this computer's location, so the button is greyed there with its reason. A browser on the same Mac, or a phone, is not the app. */
export const inMacApp = () => typeof window !== 'undefined' && (window as { __SKYCTL_SHELL__?: string }).__SKYCTL_SHELL__ === 'macos'

/** Read when used (the language can change), never at load. */
export const needsSecurePage = () => (inMacApp() ? t('sitehelp.mac_app') : t('sitehelp.needs_secure_page'))

/** Asks the browser where it is; a refusal says what to do next, not only what went wrong. */
export function locate(): Promise<{ latitude: number; longitude: number }> {
  return new Promise((resolve, reject) => {
    if (!canLocate()) { reject(new Error(needsSecurePage())); return }
    navigator.geolocation.getCurrentPosition(
      (p) => resolve({ latitude: p.coords.latitude, longitude: p.coords.longitude }),
      (e) => reject(new Error(t('sitehelp.the_phone_did_not_share', { message: e.message }))),
      { timeout: 15000 },
    )
  })
}

/**
 * The two ways to set the site. On a page that cannot ask for the location (plain http) "Type it in" is the main action and the
 * location button is not offered; the line under it says why.
 */
export function SiteChoices({ busy, onUse, onType, label = t('sitehelp.use_my_location') }: { busy: boolean; onUse: () => void; onType?: () => void; label?: string }): ReactNode {
  const secure = canLocate()
  const why = useId()
  return (
    <>
      <div className="btnrow tight">
        {(secure || inMacApp()) && <button type="button" className={`grow ${secure ? 'primary' : ''}`} disabled={busy || !secure} aria-describedby={secure ? undefined : why} onClick={onUse}>{label}</button>}
        {onType && <button type="button" className={`grow ${secure ? '' : 'primary'}`} onClick={onType}>{t('sitehelp.type_it_in')}</button>}
      </div>
      {!secure && <p className="hint-text gate-why" id={why} role="note">{needsSecurePage()}</p>}
    </>
  )
}
