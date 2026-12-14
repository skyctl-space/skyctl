import { ReactNode } from 'react'
import { t } from '../i18n'

/** The browser only shares its location on a secure page (HTTPS or localhost); the Pi is normally served over plain http://pi.local. */
export const canLocate = () => typeof window !== 'undefined' && window.isSecureContext === true && 'geolocation' in navigator

/** Read when used (the language can change), never at load. */
export const needsSecurePage = () => t('sitehelp.needs_secure_page')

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
  return (
    <>
      <div className="btnrow tight">
        {secure && <button type="button" className="primary grow" disabled={busy} onClick={onUse}>{label}</button>}
        {onType && <button type="button" className={`grow ${secure ? '' : 'primary'}`} onClick={onType}>{t('sitehelp.type_it_in')}</button>}
      </div>
      {!secure && <p className="hint-text" role="note">{needsSecurePage()}</p>}
    </>
  )
}
