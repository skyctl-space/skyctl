import { t } from '../i18n'

/** The body of a panel that is not built yet: where it lands, and one line on what will be there. */
export const Soon = ({ line }: { line: string }) => (
  <div className="soon"><p className="soon-tag">{t('deepsky.coming_soon')}</p><p>{t(line)}</p></div>
)

/** Guiding uses several stars: the places are the guide picture with the used stars marked, the RMS with the star count, and the graph. No per-star list, no multistar switch. */
export const GuidingSoon = ({ phone }: { phone: boolean }) => (
  <>
    <p className="soon-tag">{t('deepsky.coming_soon')}</p>
    {phone && <p>{t('deepsky.p_guiding_soon')}</p>}
    <div className="guide-places">
      {['guide_frame', 'guide_rms', 'guide_graph'].map((k) => <span key={k}>{t(`deepsky.${k}`)}</span>)}
    </div>
  </>
)

/** Park and home are two different places (a mount may have both): each has its own button, none of them does anything yet. */
export const MountSoon = () => (
  <>
    <Soon line="deepsky.p_mount_soon" />
    <div className="rescue-grid">
      {['mount_home', 'mount_park', 'mount_unpark', 'mount_set_park'].map((k) => <button key={k} type="button" disabled>{t(`deepsky.${k}`)}</button>)}
    </div>
    <p className="hint-text" data-why="">{t('deepsky.mount_parked')}</p>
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
