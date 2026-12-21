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

/** The body of a panel that is not built yet: where it lands, and one line on what will be there. */
export const Soon = ({ line }: { line: string }) => (
  <div className="soon"><p className="soon-tag">{t('deepsky.coming_soon')}</p><p>{t(line)}</p></div>
)

/** Guiding uses several stars: the places are the guide picture with the used stars marked, the RMS with the star count, and the graph. No per-star list, no multistar switch. */
export const GuidingSoon = ({ phone, status }: { phone: boolean; status?: Status | null }) => (
  <>
    {/* G4: the guide camera's own picture, read only; everything else waits for the star guider (G5 and later) */}
    {status?.guide_camera ? <GuideLoop g={status.guide_camera} /> : <p className="hint-text" data-testid="ds-guide-none">{t('deepsky.guiding.no_camera')}</p>}
    <p className="soon-tag">{t('deepsky.coming_soon')}</p>
    {phone && <p>{t('deepsky.p_guiding_soon')}</p>}
    <div className="guide-places">
      {['guide_frame', 'guide_rms', 'guide_graph'].map((k) => <span key={k}>{t(`deepsky.${k}`)}</span>)}
    </div>
  </>
)

/** The tree's three areas (our design, architecture 2.11): what runs at the start, the targets with their conditions and triggers, the end of the night. */
const AREAS = [
  ['seq_start', ['seq_unpark', 'seq_wait_dark', 'seq_cool']],
  ['seq_targets', ['seq_target', 'seq_acquire', 'seq_guide', 'seq_exposures', 'seq_conditions', 'seq_triggers']],
  ['seq_end', ['seq_warm', 'seq_park_or_home']],
] as const

export const SequenceSoon = () => (
  <>
    <p className="soon-tag">{t('deepsky.coming_soon')}</p>
    {AREAS.map(([area, steps]) => (
      <section key={area} className="seq-area" aria-label={t(`deepsky.${area}`)}>
        <h3>{t(`deepsky.${area}`)}</h3>
        <ul>{steps.map((k) => <li key={k}>{t(`deepsky.${k}`)}</li>)}</ul>
      </section>
    ))}
  </>
)

/** The inspector of the selected row: its settings, what happens on an error, and why it runs or is skipped. */
export const StepSoon = () => (
  <>
    <p className="soon-tag">{t('deepsky.coming_soon')}</p>
    {['seq_settings', 'seq_on_error', 'seq_why'].map((k) => (
      <section key={k} className="seq-area" aria-label={t(`deepsky.${k}`)}>
        <h3>{t(`deepsky.${k}`)}</h3>
        <p>{t(`deepsky.${k}_soon`)}</p>
      </section>
    ))}
  </>
)
