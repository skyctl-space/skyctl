import { roomTone } from './untilStop'
import { Status, StorageInfo } from './api'
import type { Hold } from './hold'
import { t } from './i18n'
import { spanText } from './components/MountPosition'
import type { Tone } from './components/ui'

/** The five readouts of the vitals strip (ADR 0078, section 2): what the session needs at a glance, in one place. Pure, so it can be tested. */
export type VitalId = 'guide' | 'buffer' | 'drops' | 'free' | 'flip'
export interface Vital {
  id: VitalId
  label: string
  value: string
  tone: Tone
  /** the tab that fixes it */
  tab: 'track' | 'record' | 'aim'
  /** set when the cell does not apply: it stays in place, greyed, and a tap says this */
  why?: string
}

export function vitalsFor(status: Status, storage: StorageInfo | null | undefined, hold: Hold): Vital[] {
  const c = status.capture
  const g = status.guiding
  const m = status.mount
  const recording = c.state !== 'idle' && c.state !== 'flats'
  const out: Vital[] = []

  // Guide
  if (!m) out.push({ id: 'guide', label: t('vitals.guide'), value: '–', tone: 'off', tab: 'track', why: t('vitals.guide_needs_mount') })
  else if (g.state === 'guiding') {
    const px = hold.errorPx != null ? t('vitals.px', { value: hold.errorPx.toFixed(1) }) : '–'
    if (hold.state === 'dead_reckoning') out.push({ id: 'guide', label: t('vitals.guide'), value: t('vitals.by_drift'), tone: 'warn', tab: 'track' })
    else if (hold.state === 'paused') out.push({ id: 'guide', label: t('vitals.guide'), value: t('vitals.paused'), tone: 'warn', tab: 'track' })
    else if (hold.state === 'lost') out.push({ id: 'guide', label: t('vitals.guide'), value: t('vitals.lost'), tone: 'bad', tab: 'track' })
    else out.push({ id: 'guide', label: t('vitals.guide'), value: px, tone: hold.state === 'off_target' ? 'warn' : 'ok', tab: 'track' })
  } else if (g.state === 'calibrating') out.push({ id: 'guide', label: t('vitals.guide'), value: t('vitals.calibrating'), tone: 'info', tab: 'track' })
  else if (status.tracking?.lost) out.push({ id: 'guide', label: t('vitals.guide'), value: t('vitals.lost'), tone: 'bad', tab: 'track' })
  else out.push({ id: 'guide', label: t('vitals.guide'), value: t('vitals.off'), tone: 'off', tab: 'track' })

  // Buffer and Drops: only while a recording runs
  const pct = c.buffer_capacity ? Math.round((c.buffer_queued / c.buffer_capacity) * 100) : 0
  const dropped = c.dropped ?? 0
  if (recording) {
    out.push({ id: 'buffer', label: t('vitals.buffer'), value: t('vitals.percent', { value: pct }), tone: pct >= 85 ? (dropped > 0 ? 'bad' : 'warn') : 'ok', tab: 'record' })
    out.push({ id: 'drops', label: t('vitals.drops'), value: String(dropped), tone: dropped > 0 ? 'bad' : 'ok', tab: 'record' })
  } else {
    out.push({ id: 'buffer', label: t('vitals.buffer'), value: t('vitals.idle'), tone: 'off', tab: 'record' })
    out.push({ id: 'drops', label: t('vitals.drops'), value: '–', tone: 'off', tab: 'record' })
  }

  // Free
  if (!storage) out.push({ id: 'free', label: t('vitals.free'), value: '–', tone: 'off', tab: 'record' })
  else if (!storage.available || storage.free == null) out.push({ id: 'free', label: t('vitals.free'), value: '–', tone: 'bad', tab: 'record' })
  else {
    const gb = storage.free / 1e9
    out.push({ id: 'free', label: t('vitals.free'), value: gb >= 1000 ? t('vitals.tb', { value: (gb / 1000).toFixed(1) }) : t('vitals.gb', { value: gb >= 10 ? Math.round(gb) : gb.toFixed(1) }), tone: (c.until_stopped ? roomTone(c.space_left_s) : null) ?? (gb < 5 ? 'bad' : gb < 20 ? 'warn' : 'ok'), tab: 'record' })
  }

  // Flip
  const af = status.auto_flip
  const min = m?.pointing?.minutes_to_meridian ?? null
  if (!m) out.push({ id: 'flip', label: t('vitals.flip'), value: '–', tone: 'off', tab: 'aim', why: t('vitals.flip_needs_mount') })
  else if (min == null) out.push({ id: 'flip', label: t('vitals.flip'), value: '–', tone: 'off', tab: 'aim', why: t('vitals.flip_no_meridian') })
  else if (!af?.enabled || af.stage === 'off') out.push({ id: 'flip', label: t('vitals.flip'), value: '–', tone: 'off', tab: 'aim', why: t('vitals.flip_is_off') })
  else if (af.stage === 'flipping') out.push({ id: 'flip', label: t('vitals.flip'), value: t('vitals.flipping'), tone: 'info', tab: 'aim' })
  else if (af.stage === 'done') out.push({ id: 'flip', label: t('vitals.flip'), value: t('vitals.flip_done'), tone: 'ok', tab: 'aim' }) // the flip is over: being past the meridian is then where it should be, not a warning
  else if (af.stage === 'late') out.push({ id: 'flip', label: t('vitals.flip'), value: t('vitals.late'), tone: 'warn', tab: 'aim' })
  else out.push({ id: 'flip', label: t('vitals.flip'), value: min >= 0 ? spanText(min) : t('vitals.past', { value: spanText(min) }), tone: min >= 0 ? 'info' : 'warn', tab: 'aim' })
  return out
}
