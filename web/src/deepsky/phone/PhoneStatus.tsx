import { ToneIcon, endsText, type Tone as IconTone } from '../../components/ui'
import { useExposureProgress } from '../../components/LongExposure'
import { t } from '../../i18n'
import type { Status } from '../../api'
import type { PanelCtx } from '../../shell/types'
import { panelById } from '../../shell/registry'
import { runSentence } from '../capture/RunState'
import { useMapLinks } from '../../shell/mapLink'
import { recoveryFor } from '../plan/recovery'
import { activeRun, endedRun, runChipText, waitingLine } from '../plan/run'
import { runBarState } from '../runbar/state'
import { formatTime } from '../../timeofday'
import { PhoneNight } from './PhoneNight'

type Tone = 'ok' | 'warn' | 'bad' | 'info' | 'off'
interface Chip { id: string; label: string; text: string; tone: Tone }
interface Problem { id: string; tone: 'warn' | 'bad'; text: string }

/** The four health chips of the night (camera, mount, guiding, focus): a state is a word and a shape, never a colour alone. */
export function healthChips(status: Status | null): Chip[] {
  const cam = status?.camera
  const camera: Chip = !cam ? { id: 'camera', label: 'deepsky.phone.chip_camera', text: t('deepsky.phone.camera_none'), tone: 'off' }
    : cam.stalled_s != null ? { id: 'camera', label: 'deepsky.phone.chip_camera', text: t('deepsky.phone.camera_stalled'), tone: 'bad' }
    : { id: 'camera', label: 'deepsky.phone.chip_camera', text: cam.temperature_c != null ? t('deepsky.phone.camera_temp', { value: cam.temperature_c.toFixed(1) }) : t('deepsky.phone.camera_ok'), tone: 'ok' }
  const ms = panelById('ds.mount')?.summary?.({ status })
  const mount: Chip = { id: 'mount', label: 'deepsky.phone.chip_mount', text: ms ? t(ms.text.key, ms.text.params) : t('deepsky.mount.none'), tone: ms?.tone ?? 'off' }
  const g = status?.guide
  const guiding: Chip = !status?.guide_camera ? { id: 'guiding', label: 'deepsky.phone.chip_guiding', text: t('deepsky.phone.guiding_none'), tone: 'off' }
    : { id: 'guiding', label: 'deepsky.phone.chip_guiding', text: g?.state === 'guiding' && g.rms_arcsec != null ? t('deepsky.phone.guiding_rms', { value: g.rms_arcsec.toFixed(2) }) : t(`deepsky.guiding.state_${g?.state ?? 'idle'}`),
      tone: g?.state === 'guiding' ? 'ok' : g?.state === 'lost' || g?.state === 'waiting_camera' ? 'warn' : g?.state === 'idle' || !g ? 'off' : 'info' }
  const fs = panelById('ds.focus')?.summary?.({ status })
  const af = status?.star_focus
  const focus: Chip = { id: 'focus', label: 'deepsky.phone.chip_focus', text: !status?.focuser ? t('deepsky.phone.focus_none') : af?.phase === 'running' ? t('deepsky.focus_summary_running') : af?.phase === 'failed' ? t('deepsky.phone.focus_failed') : af?.best_hfr_px != null ? t('deepsky.phone.focus_hfr', { value: af.best_hfr_px.toFixed(1) }) : t('deepsky.phone.focus_ok'),
    tone: !status?.focuser ? 'off' : af?.phase === 'failed' ? 'warn' : af?.phase === 'running' ? 'info' : (fs?.tone ?? 'ok') }
  return [camera, mount, guiding, focus]
}

/** What is wrong, each with what to do about it (a phone shows status and rescue; the fix is a button on the bar or a place to open). */
export function problems(status: Status | null, lost: boolean): Problem[] {
  const out: Problem[] = []
  if (lost) out.push({ id: 'link', tone: 'bad', text: t('deepsky.phone.p_link') })
  if (!status) return out
  const run = activeRun(status)
  const state = runBarState(status, null)
  if (status.camera?.stalled_s != null) out.push({ id: 'camera', tone: 'bad', text: t('deepsky.phone.p_camera_stalled') })
  if (state === 'needs' || recoveryFor(status)?.phase === 'waiting_for_resume') out.push({ id: 'needs', tone: 'warn', text: t('deepsky.phone.p_needs') })
  if (run?.unsafe) out.push({ id: 'unsafe', tone: 'bad', text: t('deepsky.phone.p_unsafe') })
  if (run?.unguided) out.push({ id: 'unguided', tone: 'warn', text: t('deepsky.phone.p_unguided') })
  if (run?.no_stars && state !== 'failed') out.push({ id: 'no_stars', tone: 'warn', text: t('deepsky.phone.p_no_stars') })
  if (run?.hfr_rise && state !== 'failed') out.push({ id: 'hfr', tone: 'warn', text: t('limits.phone_grew', { pct: run.hfr_rise.rise_pct }) })
  if (state === 'failed') out.push({ id: 'failed', tone: 'bad', text: t('deepsky.phone.p_failed') })
  if (run && status.mount && (status.mount.park === 'parked' || status.mount.park === 'parking')) out.push({ id: 'parked', tone: 'warn', text: t('deepsky.phone.p_parked') })
  if (status.usb_trouble) out.push({ id: 'usb', tone: 'warn', text: t('deepsky.phone.p_usb') })
  return out
}

/** The one line for what comes next and when: the wait the run is in, or the target it is on and when the frames end. */
function nextLine(status: Status | null): string | null {
  const run = activeRun(status)
  if (!run) return null
  const wait = waitingLine(run, status?.server_time_unix_ms)
  if (wait) return wait
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const ends = fp?.ends_at_unix != null ? t('deepsky.phone.ends_at', { time: formatTime(new Date(fp.ends_at_unix * 1000)) }) : status?.capture.eta_s != null ? t('deepsky.phone.ends_in', { time: endsText(status.capture.eta_s) }) : null
  return ends ? `${runChipText(run)} · ${ends}` : runChipText(run)
}

/**
 * The phone's status (cohesion review K9, the owner's decision of 2026-12-17: the phone shows status and the rescue set): what the night does now, the next step and
 * its time, the four health chips and the problems, each with what to do. It acts on nothing: Pause, Abort and Stop motion are on the run bar.
 */
export function PhoneStatus({ c }: { c: PanelCtx }) {
  const status = c.status
  const progress = useExposureProgress(status)
  const lost = c.link.state === 'lost'
  const state = runBarState(status ?? null, null)
  const now = status ? runSentence(status, progress) : t('deepsky.idle')
  const next = nextLine(status ?? null)
  const ended = endedRun(status ?? null)
  const list = problems(status ?? null, lost)
  const mapLink = useMapLinks()
  return (
    <div className="phone-status" data-tour="phone-status" data-testid="phone-status" data-state={state}>
      <p className="ps-now" role="status" data-testid="ps-now">{now}</p>
      {mapLink > 0 && <p className="hint-text" role="status" data-testid="ps-map-elsewhere">{t('deepsky.phone.map_elsewhere')}</p>}
      {next && now !== next && <p className="hint-text" data-testid="ps-next"><b>{t('deepsky.phone.next')}</b> {next}</p>}
      {!next && ended && <p className="hint-text" data-testid="ps-ended">{t('deepsky.phone.last_night', { plan: ended.plan_name })}</p>}
      <PhoneNight c={c} />
      <ul className="ps-chips" aria-label={t('deepsky.phone.health')} data-testid="ps-chips">
        {healthChips(status ?? null).map((k) => (
          <li key={k.id} data-chip={k.id} data-tone={k.tone} className={`ps-chip ${k.tone}`}>
            <small>{t(k.label)}</small>
            <span><ToneIcon tone={k.tone as IconTone} size={12} /> {k.text}</span>
          </li>
        ))}
      </ul>
      {list.length > 0 && (
        <ul className="ps-problems" data-testid="ps-problems">
          {list.map((p) => <li key={p.id} data-problem={p.id} role="alert"><ToneIcon tone={p.tone} size={14} /> {p.text}</li>)}
        </ul>
      )}
    </div>
  )
}
