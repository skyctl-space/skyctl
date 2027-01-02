import { api, Status } from '../api'
import { ErrorLine, Field, NumInput, Switch, useAction } from './ui'
import { t, parseNumber } from '../i18n'

/**
 * More, Sequences: whether a sequence (bursts, lanes, a long recording) that a camera drop or an app restart cut off starts again by itself
 * (issue #299), and how old it may be. Never moves the mount: tracking and guiding come back by the path they already have.
 */
export function SequenceSettings({ status }: { status: Status | null }) {
  const { busy, err, run } = useAction()
  const a = status?.capture.auto_resume
  const last = status?.capture.last_resume
  return (
    <div>
      <Switch label={t('sequencesettings.resume_an_interrupted_sequence_by')} checked={!!a?.enabled} disabled={busy || !a}
        onChange={(v) => run(async () => { await api('PUT', '/capture/auto-resume', { enabled: v }) })}
        hint={t('sequencesettings.after_a_camera_drop_or')} />
      <Field label={t('sequencesettings.resume_only_within_minutes')} hint={t('sequencesettings.a_sequence_last_seen_running')}>
        {(id) => <NumInput id={id} inputMode="numeric" min={1} max={240} step={1} value={a?.window_min ?? 15} onValue={() => {}} disabled={!a?.enabled}
          onBlur={(e) => { const n = Math.trunc(parseNumber(e.currentTarget.value)); if (n >= 1 && n <= 240 && n !== a?.window_min) run(async () => { await api('PUT', '/capture/auto-resume', { window_min: n }) }) }} />}
      </Field>
      <p className="hint-text">{t('sequencesettings.at_most_6_resumes_an')}</p>
      {last && <p className="hint-text" role="status">{t('sequencesettings.last_resume_burst_burst_after', { burst: last.burst })}{' '}{last.after === 'camera_drop' ? t('sequencesettings.a_camera_drop') : last.after === 'flip' ? t('sequencesettings.a_meridian_flip') : t('sequencesettings.a_restart')}{' '}{t('sequencesettings.gap_s_s_gap', { gap_s: Math.round(last.gap_s) })}</p>}
      <ErrorLine error={err} />
    </div>
  )
}
