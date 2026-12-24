import { api, Status } from '../api'
import { ErrorLine, Switch, useAction } from './ui'
import { FrameCount, useFrameCount } from './FrameCount'
import { defaultDarkFrames, rawFrameBytes, takeSeconds } from '../calframes'
import { durationText } from '../calline'
import { t } from '../i18n'

/** Dark frames: cap on, same exposure and gain as the Sun frames. The master dark is subtracted from the live view. */
export function Darks({ status }: { status: Status | null }) {
  const exp = status?.camera?.controls.find((c) => c.id === 'exposure_us')?.value ?? null
  const auto = defaultDarkFrames(exp, rawFrameBytes(status?.camera))
  const frames = useFrameCount('capture.dark_frames', auto.count)
  const { err, busy, run } = useAction()
  const d = status?.darks
  const idle = status?.capture.state === 'idle'
  if (!status?.camera) return <p className="hint-text">{t('darks.open_a_camera_first')}</p>
  return (
    <div>
      <Switch label={t('darks.subtract_the_dark_in_the')} checked={!!d?.applied} disabled={!d?.available} onChange={(on) => run(() => api('PUT', '/darks/applied', { enabled: on }))}
        hint={d?.available ? `Master dark: ${d.name}. Taken at ${d.exposure_us != null ? t('darks.exposure_us_ms', { exposure_us: (d.exposure_us / 1000).toFixed(2) }) : '?'}, gain ${d.gain ?? '?'}. Recordings stay raw.` : t('darks.no_master_dark_yet')} />
      {d?.available && !d.matches_camera && <div className="warn" role="status">{t('darks.this_dark_was_taken_with')}{' '}{d.differs.join(', ') || 'setting'}{t('darks.so_it_will_not_match')}</div>}
      <p className="hint-text">{t('darks.put_the_cap_on_the')}</p>
      <FrameCount label={t('darks.dark_frames')} frames={frames} byExposure capped={auto.capped && frames.count === auto.count} />
      {exp != null && <p className="hint-text">{t('calline.dark_note', { count: frames.count, duration: durationText(takeSeconds(frames.count, exp, status.camera.fps)) })}</p>}
      <button type="button" className="wide" disabled={busy || !idle} onClick={() => run(() => api('POST', '/capture/darks', { frames: frames.count }))}>{t('darks.capture_darks_cap_on')}</button>
      <ErrorLine error={err} />
    </div>
  )
}
