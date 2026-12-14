import { api, Status } from '../api'
import { ErrorLine, Switch, useAction } from './ui'
import { useSetting } from '../settings'
import { t, rich } from '../i18n'

const mb = (b: number) => t('sessionlog.b_mb', { b: (b / 1e6).toFixed(1) })

/** Opt-in session log: what the tracker and guider saw, once a second, plus small frames, for building regression tests. */
export function SessionLog({ status }: { status: Status | null }) {
  const [every, setEvery] = useSetting('log.frame_every', '10')
  const { err, run } = useAction()
  const l = status?.session_log
  return (
    <div>
      <Switch label={t('sessionlog.save_the_frame_when_tracking')} checked={l?.lost_frames ?? true} onChange={(on) => run(() => api('PUT', '/debug/lost-frames', { enabled: on }))}
        hint={`On by default. Keeps the picture and a note (exposure, gain, lane, mask, last Sun position) in logs/<date>/lost on the capture drive, at most one every 10 s. ${l?.lost_saved ? t('sessionlog.lost_saved_saved_since_the', { lost_saved: l.lost_saved }) : t('sessionlog.none_saved_yet')}`} />
      <Switch label={t('sessionlog.record_a_session_log')} checked={!!l?.enabled} onChange={(on) => run(() => api('PUT', '/session-log', { enabled: on, frame_every_s: every === '0' ? null : parseFloat(every) }))}
        hint={l?.enabled ? t('sessionlog.lines_lines_frames_frames_bytes', { lines: l.lines, frames: l.frames, bytes: mb(l.bytes), file: l.file }) : t('sessionlog.off_when_on_one_line')} />
      <label className="field"><span className="hint-text">{t('sessionlog.save_a_small_picture_every')}</span>
        <select value={every} disabled={!!l?.enabled} onChange={(e) => setEvery(e.target.value)}>
          <option value="0">{t('sessionlog.never')}</option><option value="5">5 s</option><option value="10">10 s</option><option value="30">30 s</option><option value="60">60 s</option>
        </select></label>
      <p className="hint-text">{rich('sessionlog.nothing_identifying_is_logged_no')}</p>
      <ErrorLine error={err} />
    </div>
  )
}
