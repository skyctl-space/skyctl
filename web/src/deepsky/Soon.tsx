import { t } from '../i18n'

/** The body of a panel that is not built yet: shown only in `#kit` (a panel with no behaviour is `unbuilt` and never placed on a screen). */
export const Soon = ({ line }: { line: string }) => (
  <div className="soon"><p className="soon-tag">{t('deepsky.coming_soon')}</p><p>{t(line)}</p></div>
)
