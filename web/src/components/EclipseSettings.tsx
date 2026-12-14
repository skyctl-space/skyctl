import { api, Status } from '../api'
import { ErrorLine, Segmented, Switch, useAction } from './ui'
import { EclipseChecklist } from './EclipseChecklist'
import { RehearsalPanel } from './RehearsalPanel'
import { t, rich } from '../i18n'

type Mode = 'auto' | 'off' | 'force'

/**
 * Eclipse mode and the eclipse trace. In Auto the Moon is fitted whenever the Sun is in view and drawn once three fits agree; Off never fits it; Force
 * draws from the first fit and works with any profile but the planets (a filter, a partial Moon, a test). The trace is a session log with a picture
 * every 5 s and key frames kept at full resolution, started by itself when an eclipse is possible: an eclipse happens once, and a post-mortem needs the
 * numbers and the pictures of what the software saw and believed.
 */
export function EclipseSettings({ status }: { status: Status | null }) {
  const { err, run } = useAction()
  const e = status?.eclipse_settings
  const now = status?.eclipse
  const mode: Mode = (e?.mode as Mode) ?? 'auto'
  const set = (body: { mode?: Mode; trace?: boolean }) => run(() => api('PUT', '/eclipse', body))
  return (
    <div>
      <EclipseChecklist status={status} />
      <RehearsalPanel status={status} />
      <h3>{t('eclipsesettings.settings')}</h3>
      <p className="hint-text">
        {now ? `An eclipse is ${now.state === 'possible' ? t('eclipsesettings.possible_now') : now.state === 'carried' ? t('eclipsesettings.on_the_moon_is_being') : now.state === 'annular' ? t('eclipsesettings.on_annular_the_moon_is') : t('eclipsesettings.on_the_moon_is_measured')}.` : t('eclipsesettings.no_eclipse_is_going_on')}{' '}
        {t('eclipsesettings.the_ephemeris_needs_the_site')}</p>
      <Segmented<Mode> label={t('eclipsesettings.eclipse_mode')} value={mode} onChange={(m) => set({ mode: m })} options={[
        { id: 'auto', label: t('eclipsesettings.auto') },
        { id: 'off', label: t('eclipsesettings.off') },
        { id: 'force', label: t('eclipsesettings.force') },
      ]} />
      <p className="hint-text">
        {mode === 'auto' && t('eclipsesettings.auto_the_moon_is_fitted')}
        {mode === 'off' && t('eclipsesettings.off_the_moon_is_never')}
        {mode === 'force' && t('eclipsesettings.force_the_moon_is_drawn')}
      </p>
      <Switch label={t('eclipsesettings.collect_a_debug_trace_for')} checked={e?.trace ?? true} onChange={(on) => set({ trace: on })}
        hint={e?.trace_running
          ? `Collecting now: a session log with a picture every 5 s and ${e.keyframes} key frame${e.keyframes === 1 ? '' : 's'} kept at full resolution.`
          : t('eclipsesettings.on_by_default_when_an')} />
      <div className="hint-text">
        <p>{rich('eclipsesettings.after_an_eclipse_keep_the')}</p>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}
