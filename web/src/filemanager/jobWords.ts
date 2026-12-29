import { t } from '../i18n'
import { bytes, clock, duration, etaWords, percent } from './format'
import type { Device, Job, TransferStatus } from './types'

export type Tone = 'run' | 'warn' | 'ok' | 'bad' | 'plain'
export interface Heading { title: string; sub: string; badge: string; tone: Tone }

/** The label of the drive that is not there (or the destination when both are). */
export function goneDrive(j: Pick<TransferStatus, 'from_label' | 'to_label'> & Partial<Pick<Job, 'from' | 'to'>>, devices: Device[] | null): string {
  if (!devices || !j.from || !j.to) return j.to_label
  if (!devices.some((d) => d.id === j.to!.device)) return j.to_label
  if (!devices.some((d) => d.id === j.from!.device)) return j.from_label
  return j.to_label
}

/** The items of a job in words ("2 folders"): the recordings and folders that were chosen, not the stacks and masters that go with them. */
export function itemsOf(j: Job): number {
  return j.units.filter((u) => u.kind !== 'stack' && u.kind !== 'master' && u.kind !== 'logs').length
}
export const whatWords = (n: number, files: number): string => (n > 0 ? t('fm.what_items', { count: n }) : t('fm.what_files', { count: files }))

/** What the job line and the job page's card say about a job (design 2.6, 3.7). */
export function heading(j: TransferStatus | Job, devices: Device[] | null): Heading {
  const move = j.op === 'move'
  const checked = t('fm.sub_checked', { checked: j.files_checked, total: j.files_total })
  const gone = goneDrive(j, devices)
  const full = 'units' in j ? (j as Job) : null
  switch (j.state) {
    case 'running': {
      const parts = [t('fm.sub_bytes', { done: bytes(j.bytes_done), total: bytes(j.bytes_total) }), t('fm.sub_files_checked', { checked: j.files_checked, total: j.files_total })]
      if (j.rate_bytes_s > 0) parts.push(t('fm.sub_rate', { rate: Math.round(j.rate_bytes_s / 1e6) }))
      const eta = etaWords(j.eta_s)
      if (eta) parts.push(eta)
      return { title: t(move ? 'fm.line_moving' : 'fm.line_copying', { to: j.to_label, pct: percent(j) }), sub: parts.join(' · '), badge: t('fm.state_running'), tone: 'run' }
    }
    case 'paused': {
      const why = j.reason_key
      const title = why === 'recording' ? t('fm.line_paused_recording')
        : why === 'device_gone' ? t('fm.line_paused_gone', { drive: gone })
        : why === 'read_only' ? t('fm.line_paused_read_only', { drive: gone })
        : why === 'full' ? t('fm.line_paused_full', { drive: j.to_label })
        : why === 'identity_changed' ? t('fm.line_paused_identity', { drive: gone })
        : t('fm.line_paused')
      return { title, sub: checked, badge: t('fm.state_paused'), tone: why === 'recording' ? 'run' : 'warn' }
    }
    case 'interrupted':
      return { title: t(move ? 'fm.line_interrupted_move' : 'fm.line_interrupted'), sub: t('fm.sub_interrupted', { count: j.files_checked }), badge: t('fm.state_interrupted'), tone: 'warn' }
    case 'done': {
      const n = full ? itemsOf(full) : 0
      const secs = full && full.ended_unix ? full.ended_unix - full.started_unix : 0
      const bits = [j.to_label]
      if (secs) bits.push(duration(secs))
      if (full?.ended_unix) bits.push(t('fm.sub_finished', { time: clock(full.ended_unix) }))
      if (move) bits.push(t('fm.sub_originals_deleted'))
      return { title: t(move ? 'fm.line_done_move' : 'fm.line_done_copy', { what: whatWords(n, j.files_total), size: bytes(j.bytes_total) }), sub: bits.join(' · '), badge: t('fm.state_done'), tone: 'ok' }
    }
    case 'done_with_problems':
      return { title: t('fm.line_problem', { count: full?.problems ?? 1 }), sub: t('fm.sub_problem', { to: j.to_label, from: j.from_label }), badge: t('fm.state_problem'), tone: 'bad' }
    case 'cancelled':
      return { title: t('fm.line_stopped', { to: j.to_label }), sub: t('fm.sub_stopped', { count: j.files_checked }), badge: t('fm.state_stopped'), tone: 'plain' }
    default:
      return { title: t('fm.line_failed'), sub: (full?.error ?? '') || j.from_label, badge: t('fm.state_failed'), tone: 'bad' }
  }
}
