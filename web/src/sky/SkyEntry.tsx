import { t } from '../i18n'
import { openSky } from './route'

/**
 * The way in (decision Q3 of the sky plan): one quiet row at the foot of the Go to card and of the Aim tab's Go to row. A text row with a chevron under a
 * hairline, lighter than the rows above it. There is no tab and no rail button for the sky.
 */
export function SkyEntry({ beforeOpen }: { beforeOpen?: () => void }) {
  return (
    <button type="button" className="sky-entry" data-tour="sky-open" data-testid="sky-entry" onClick={() => { beforeOpen?.(); openSky() }}>
      <span>{t('sky.entry')}</span>
      <svg viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M4 2l4 4-4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
    </button>
  )
}
