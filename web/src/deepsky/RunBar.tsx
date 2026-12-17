import { api, reportError, Status } from '../api'
import { ToneIcon, endsText, Tone } from '../components/ui'
import { useExposureProgress } from '../components/LongExposure'
import { span } from './Monitor'
import { t } from '../i18n'

/**
 * The run sentence, on every workspace and at every size (review F: one sentence that never collapses), with the one control that must never be a
 * workspace away: Stop mount (no question asked, never greyed).
 */
export function RunBar({ status }: { status: Status | null }) {
  const progress = useExposureProgress(status)
  const c = status?.capture
  let tone: Tone = 'ok'
  let sentence: string
  if (!status?.camera) { tone = 'warn'; sentence = t('deepsky.run_no_camera') }
  else if (c && c.state !== 'idle') {
    tone = 'rec'
    const done = c.total ? t('deepsky.run_frames', { done: c.done, total: c.total }) : t('deepsky.run_count', { done: c.done })
    sentence = c.paused ? t('deepsky.run_paused', { frames: done }) : c.eta_s != null ? t('deepsky.run_recording_ends', { frames: done, ends: endsText(c.eta_s) }) : t('deepsky.run_recording', { frames: done })
  } else if (progress) { tone = 'rec'; sentence = progress.into >= progress.total ? t('longexposure.waiting_for_the_picture') : t('longexposure.exposing_into_of_total', { into: progress.into.toFixed(0), total: span(progress.total) }) }
  else sentence = t('deepsky.run_ready')
  const stopMount = () => { api('POST', '/mount/stop').catch((e) => reportError(e, t('deepsky.stop_mount'))) }
  return (
    <div className="ds-run" data-testid="ds-run">
      <span className="ds-run-text" role="status"><ToneIcon tone={tone} /> {sentence}</span>
      {status?.mount && <button type="button" className="danger stop ds-stop" data-testid="ds-stop-mount" onClick={stopMount}>{t('deepsky.stop_mount')}</button>}
    </div>
  )
}
