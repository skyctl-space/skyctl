import type { Status } from '../api'
import { t } from '../i18n'
import { GuidePicture } from './devices/GuideCamera'

function GuideLoop({ g }: { g: NonNullable<Status['guide_camera']> }) {
  return (
    <div className="ds-guide-loop" data-testid="ds-guide-loop">
      <GuidePicture g={g} />
      <p className="hint-text">{g.stars != null ? t('deepsky.guiding.stars', { count: g.stars }) : t('deepsky.guiding.stars_none')}</p>
      <p className="hint-text">{g.scale_arcsec_px != null ? t('deepsky.guiding.line', { name: g.name, exposure: g.exposure_s, scale: g.scale_arcsec_px.toFixed(2) }) : t('deepsky.guiding.line_no_scale', { name: g.name, exposure: g.exposure_s })}</p>
    </div>
  )
}

/** The body of a panel that is not built yet: shown only in `#kit` (a panel with no behaviour is `unbuilt` and never placed on a screen). */
export const Soon = ({ line }: { line: string }) => (
  <div className="soon"><p className="soon-tag">{t('deepsky.coming_soon')}</p><p>{t(line)}</p></div>
)

/** Guiding: the guide camera's own picture, read only, or one line when there is none. The star guider's places are not drawn until it exists. */
export const GuidingSoon = ({ status }: { status?: Status | null }) => (
  status?.guide_camera ? <GuideLoop g={status.guide_camera} /> : <p className="hint-text" data-testid="ds-guide-none">{t('deepsky.guiding.no_camera')}</p>
)
