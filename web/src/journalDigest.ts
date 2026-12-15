import type { JournalEvent } from './journal'

/**
 * What happened while the page was away, as a few sentences (the owner's complaint of 2026-12-15: a list of raw events is useless). Pure: no
 * i18n, no React. A line is a key of en.json (`awaydigest.*`; a plural is `key_one` / `key_other` with `count`) and its parameters; the page
 * writes it. An event kind with no sentence here is ignored (never shown raw), and the noise (frame gaps, memory, ...) is counted in nothing.
 */
export type DigestSeverity = 'error' | 'warn' | 'info'
export interface DigestLine {
  /** The sentence's key (without the plural suffix); the page picks `_one` / `_other` by `params.count`. */
  key: string
  params: Record<string, string | number>
  severity: DigestSeverity
  /** A notice the server raised: its own key, parameters and English text (the page writes it with the language's text for the key, else the English). */
  notice?: { key?: string; params?: Record<string, unknown>; text: string }
}

/** The most lines listed; the rest is "and N more". */
export const DIGEST_MAX = 8
const RANK: Record<DigestSeverity, number> = { error: 0, warn: 1, info: 2 }

/** The kinds that become a sentence: the key, and how serious it is when the event itself does not say otherwise. */
const KINDS: Record<string, { key: string; severity: DigestSeverity }> = {
  guiding_diverged: { key: 'awaydigest.guiding_diverged', severity: 'warn' },
  guiding_start: { key: 'awaydigest.guiding_started', severity: 'info' },
  calibration_done: { key: 'awaydigest.calibration_done', severity: 'info' },
  calibration_failed: { key: 'awaydigest.calibration_failed', severity: 'warn' },
  tracking_lost: { key: 'awaydigest.tracking_lost', severity: 'warn' },
  frames_dropped: { key: 'awaydigest.frames_dropped', severity: 'warn' },
  stack_done: { key: 'awaydigest.stacks_done', severity: 'info' },
  flip_done: { key: 'awaydigest.flip_done', severity: 'info' },
  mount_link_lost: { key: 'awaydigest.mount_link_lost', severity: 'warn' },
  mount_stopped_tracking: { key: 'awaydigest.mount_stopped_tracking', severity: 'warn' },
  mount_moving_not_ours: { key: 'awaydigest.mount_moving_not_ours', severity: 'warn' },
  usb_trouble: { key: 'awaydigest.usb_trouble', severity: 'warn' },
  engine_stalled: { key: 'awaydigest.engine_stalled', severity: 'warn' },
  undervoltage_start: { key: 'awaydigest.power_dip', severity: 'warn' },
  low_battery_stop: { key: 'awaydigest.low_battery_stop', severity: 'error' },
}

const hhmm = (iso: string): string => { const d = new Date(iso); return Number.isNaN(d.getTime()) ? '' : d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) }

/** The kind a journal event is counted under, or null when it has no sentence (noise or unknown). */
function kindOf(e: JournalEvent): { id: string; key: string; severity: DigestSeverity; notice?: DigestLine['notice'] } | null {
  const d = (e.detail ?? {}) as Record<string, unknown>
  if (e.event === 'notice') {
    const level = d.level
    const severity: DigestSeverity | null = level === 'error' ? 'error' : level === 'warning' || level === 'warn' ? 'warn' : null
    const text = typeof d.text === 'string' ? d.text : ''
    if (!severity || !text) return null // an information notice is not worth a line
    const key = typeof d.key === 'string' ? d.key : undefined
    const params = d.params && typeof d.params === 'object' ? (d.params as Record<string, unknown>) : undefined
    return { id: `notice:${key ?? text}:${JSON.stringify(params ?? {})}`, key: 'awaydigest.notice', severity, notice: { key, params, text } }
  }
  if (e.event === 'capture_end') {
    const note = typeof d.note === 'string' ? d.note : ''
    if (note === 'failed') return { id: 'capture_failed', key: 'awaydigest.capture_failed', severity: 'error' }
    // a sequence or burst recording ends with this note (the frames are then written to disk); only a single frame or a calibration says 'saved'
    if (note === 'saved' || note.startsWith('captured')) return { id: 'capture_saved', key: 'awaydigest.capture_saved', severity: 'info' }
    if (note === 'stopped') return { id: 'capture_stopped', key: 'awaydigest.capture_stopped', severity: 'info' }
    return null
  }
  const k = KINDS[e.event]
  if (!k) return null
  return { id: e.event, key: k.key, severity: e.severity === 'error' ? 'error' : k.severity }
}

/**
 * The sentences for the events missed, serious first (errors, then warnings, then the rest; inside a class in the order the kinds first happened).
 * One line per kind, with how many times and when. `extra` is the number of events that were lost or not kept: one more line says so.
 * `fmt` writes a time (the page passes its locale's; the default is the browser's).
 */
export function digestMissed(events: readonly JournalEvent[], extra = 0, fmt: (iso: string) => string = hhmm): DigestLine[] {
  const groups = new Map<string, { line: DigestLine; count: number; first: string; last: string }>()
  for (const e of events) {
    const k = kindOf(e)
    if (!k) continue
    const g = groups.get(k.id)
    if (g) { g.count += 1; g.last = e.t; if (RANK[k.severity] < RANK[g.line.severity]) g.line.severity = k.severity } else groups.set(k.id, { line: { key: k.key, params: {}, severity: k.severity, ...(k.notice ? { notice: k.notice } : {}) }, count: 1, first: e.t, last: e.t })
  }
  const lines: DigestLine[] = [...groups.values()].map((g) => ({ ...g.line, params: { count: g.count, first: fmt(g.first), last: fmt(g.last) } }))
  // Array.prototype.sort is stable: the order of first occurrence is kept inside a class
  lines.sort((a, b) => RANK[a.severity] - RANK[b.severity])
  if (extra > 0) lines.push({ key: 'awaydigest.not_kept', params: { count: extra }, severity: 'info' })
  return lines
}

/** At most `max` lines and how many were left out. */
export function limitDigest(lines: readonly DigestLine[], max = DIGEST_MAX): { shown: DigestLine[]; more: number } {
  if (lines.length <= max) return { shown: [...lines], more: 0 }
  return { shown: lines.slice(0, max), more: lines.length - max }
}
