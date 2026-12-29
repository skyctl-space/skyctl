import { t } from '../i18n'
import type { Status } from '../api'
import { bytes, jobActive, percent } from './format'
import { heading } from './jobWords'
import type { Device, Job, TransferStatus } from './types'
import { recordingMinutes } from '../components/Storage'

/** The fixed line under the Files header (46 px in every state): the capture drive when idle, the running job otherwise. It never comes and goes, so nothing below it moves. */
export function JobLine({ job, st, capture, status, devices, note, onOpenJob }: {
  job: Job | null; st: TransferStatus | null | undefined; capture: Device | undefined; status: Status | null; devices: Device[] | null
  /** what an eject just said (it takes the line for a moment) */
  note: { title: string; sub: string } | null
  onOpenJob: () => void
}) {
  const j = job ?? st ?? null
  const rec = !!status && status.capture.state !== 'idle'
  if (note) {
    return <div className="fmx-job" role="status" data-testid="fm-jobline" data-state="note"><div className="fmx-t"><b>{note.title}</b><span>{note.sub}</span></div><span className="fmx-badge ok">{t('fm.badge_ejected')}</span></div>
  }
  if (j) {
    const h = heading(j, devices)
    return (
      <button type="button" className="fmx-job act" data-testid="fm-jobline" data-state={j.state} aria-label={t('fm.job_open', { title: h.title })} onClick={onOpenJob}>
        <div className="fmx-t"><b>{h.title}</b><span>{h.sub}</span></div>
        <span className={`fmx-badge ${h.tone === 'plain' ? '' : h.tone}`}>{h.badge}</span>
        {jobActive(j) ? <span className="fmx-bar fmx-jbar"><i style={{ width: `${percent(j)}%` }} /></span> : null}
      </button>
    )
  }
  const cam = status?.camera
  const mins = capture && status ? recordingMinutes(capture, status).minutes : null
  const free = bytes(capture?.free)
  const sub = rec ? t('fm.idle_writing', { rate: Math.round(status!.capture.disk_mb_s), free }) : mins != null && cam ? t('fm.idle_free_minutes', { free, minutes: Math.round(mins), fps: Math.round(cam.fps) }) : t('fm.idle_free', { free })
  return (
    <div className="fmx-job" role="status" data-testid="fm-jobline" data-state={rec ? 'recording' : 'idle'}>
      <div className="fmx-t"><b>{t('fm.capture_drive_is', { name: capture?.label ?? '…' })}</b><span>{sub}</span></div>
      <span className={`fmx-badge ${rec ? 'bad' : 'run'}`}>{rec ? t('fm.state_recording') : t('fm.state_idle')}</span>
    </div>
  )
}
