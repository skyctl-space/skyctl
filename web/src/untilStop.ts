import { getSetting } from './settings'
import { t } from './i18n'
import type { StorageInfo } from './api'

/** When a plain recording ends: at a frame count, after some seconds, or when Stop is pressed. */
export type StopAfter = 'frames' | 'seconds' | 'until'

/** What the Record tab's "Stop after" shows. Nothing saved yet: frames, unless only the seconds were ever filled in. */
export const stopAfterOf = (saved: string, frames: string, seconds: string): StopAfter =>
  saved === 'frames' || saved === 'seconds' || saved === 'until' ? saved : !frames.trim() && seconds.trim() ? 'seconds' : 'frames'

export const savedStopAfter = () => stopAfterOf(getSetting('capture.stop_after', ''), getSetting('capture.frames', '100'), getSetting('capture.seconds', ''))

/** A running time: "03:41", "1:02:07". */
export function clockText(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds))
  const p = (n: number) => String(n).padStart(2, '0')
  return s >= 3600 ? `${Math.floor(s / 3600)}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}` : `${p(Math.floor(s / 60))}:${p(s % 60)}`
}

/** How long there is room for, rounded down: "45 s", "57 min", "3 h 20 min". */
export function spanText(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds))
  if (s < 90) return t('untilstop.span_s', { s })
  const m = Math.floor(s / 60)
  return m < 120 ? t('untilstop.span_min', { m }) : t('untilstop.span_h_min', { h: Math.floor(m / 60), m: m % 60 })
}

/** The size of a file: "55.1 GB". */
export const fileSize = (bytes: number) => (bytes >= 1e9 ? t('untilstop.gb', { n: (bytes / 1e9).toFixed(bytes >= 100e9 ? 0 : 1) }) : t('untilstop.mb', { n: Math.round(bytes / 1e6) }))

/** Seconds of recording the drive has room for at this frame size and rate, as the server will judge it (before Start; null when not known). */
export function roomSeconds(drive: StorageInfo | null | undefined, frameBytes: number, fps: number): number | null {
  if (!drive || drive.free == null || !frameBytes || !(fps > 0)) return null
  const keep = (drive.internal ? (drive.reserve_bytes ?? 0) + 1e9 : 0) + 50 * 1048576
  return Math.max(0, drive.free - keep) / ((frameBytes + 8) * fps)
}

/** The two moments the screen speaks up: ten minutes of room left (amber), and two (red). */
export const ROOM_WARN_S = 600
export const ROOM_LOW_S = 120
export const roomTone = (spaceLeft: number | null | undefined): 'warn' | 'bad' | null =>
  spaceLeft == null || spaceLeft > ROOM_WARN_S ? null : spaceLeft > ROOM_LOW_S ? 'warn' : 'bad'
