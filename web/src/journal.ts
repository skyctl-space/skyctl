import { useEffect, useState, useSyncExternalStore } from 'react'
import { fmtTime, t } from './i18n'

/**
 * The event journal on the page (ADR 0054). The status is a snapshot that always replaces the last one; the journal is what happened, with a
 * position (`seq`) and the server run it belongs to (`epoch`). The page keeps the last position it saw; when the socket comes back it says where it
 * was (`{"resume":{"epoch","since"}}`) and the server sends the events it missed, which the status bar then lists ("While you were away").
 */
export interface JournalEvent { type?: 'event'; v?: number; seq: number; epoch?: string; t: string; event: string; severity?: 'info' | 'warn' | 'error'; detail?: Record<string, unknown> | null }
export interface JournalGap { epoch?: string; from: number; to: number; lost: number; reason: 'aged_out' | 'epoch_changed' | 'dropped' | string }

/** At most this many missed events are kept in memory (the rest are counted); the status bar lists 8 of them. */
export const MISSED_KEPT = 200
export const MISSED_SHOWN = 8
/** No message from the server for this long, on a socket that still looks open, counts as a lost connection (the server sends the status at least once a second). */
export const SILENT_AFTER_S = 5

export interface JournalState {
  epoch: string | null
  seq: number
  /** What happened while the page was away, oldest first, capped at MISSED_KEPT. */
  missed: JournalEvent[]
  /** Events that were lost or not kept (a gap marker, the cap): shown as "and N more". */
  missedExtra: number
  /** The server restarted while the page was away: its numbering started again. */
  restarted: boolean
  /** The status bar's entry was dismissed. */
  dismissed: boolean
  connected: boolean
  /** performance.now() of the last message from the server. */
  lastMsgAt: number
  /** The server's clock moved against ours by more than 5 s between two messages (a clock step); only used to say the staleness may be off. */
  clockJump: boolean
}

const KEY = 'rf.journal'
const load = (): { epoch: string | null; seq: number } => {
  try { const v = JSON.parse(sessionStorage.getItem(KEY) ?? '{}'); return { epoch: typeof v.epoch === 'string' ? v.epoch : null, seq: Number(v.seq) || 0 } } catch { return { epoch: null, seq: 0 } }
}
const fresh = (): JournalState => ({ ...load(), missed: [], missedExtra: 0, restarted: false, dismissed: false, connected: false, lastMsgAt: performance.now(), clockJump: false })

let state: JournalState = fresh()
let replayUntil = 0 // events up to this seq (the head in the first status after a reconnect) are the ones missed; later ones are live
let reconnect = false
let prevServerMs: number | null = null
let prevLocalMs = 0
const listeners = new Set<() => void>()
const set = (patch: Partial<JournalState>) => {
  state = { ...state, ...patch }
  try { sessionStorage.setItem(KEY, JSON.stringify({ epoch: state.epoch, seq: state.seq })) } catch { /* private mode: the position stays in memory */ }
  listeners.forEach((l) => l())
}
export const useJournal = (): JournalState => useSyncExternalStore((l) => { listeners.add(l); return () => { listeners.delete(l) } }, () => state)
/** Test and tool hook: forget everything. */
export function resetJournal() { state = fresh(); replayUntil = 0; reconnect = false; prevServerMs = null; listeners.forEach((l) => l()) }

/**
 * The socket opened: say hello. Events are opt-in (a server without the journal ignores the hello and sends the status as always); the hello carries
 * the position when it is known, and no secret (a login, when there is one, happens when the socket connects).
 */
export function journalOpened(ws: WebSocket) {
  reconnect = state.epoch !== null
  replayUntil = 0
  set({ connected: true, lastMsgAt: performance.now() })
  ws.send(JSON.stringify({ type: 'hello', ...(state.epoch !== null ? { resume: { epoch: state.epoch, since: state.seq } } : {}) }))
}

export function journalClosed() { set({ connected: false }) }

/** A text message from the server: returns true when it was a journal message (it has a `type`) and not a status (which has none). */
export function journalMessage(msg: Record<string, unknown>): boolean {
  const now = performance.now()
  switch (msg.type) {
    case 'welcome': {
      const head = typeof msg.head === 'number' ? msg.head : 0
      replayUntil = head // what happened up to here, while the page was away, is "missed"; later events are live
      // the first visit has nothing to catch up on: take the server's position. A known epoch that differs is told by the gap that follows.
      if (state.epoch === null) set({ epoch: String(msg.epoch ?? ''), seq: head, lastMsgAt: now })
      else set({ lastMsgAt: now })
      return true
    }
    case 'event': {
      const e = msg as unknown as JournalEvent
      const patch: Partial<JournalState> = { lastMsgAt: now, seq: Math.max(state.seq, e.seq), epoch: e.epoch ?? state.epoch }
      if (reconnect && e.seq <= replayUntil) {
        const missed = [...state.missed, e]
        patch.missed = missed.slice(-MISSED_KEPT)
        patch.missedExtra = state.missedExtra + Math.max(0, missed.length - MISSED_KEPT)
        patch.dismissed = false
      }
      set(patch)
      return true
    }
    case 'gap': {
      // only an explicit gap means events were missed (a jump in seq does not: a role may hide some numbers)
      const g = msg as unknown as JournalGap
      if (g.reason === 'epoch_changed') set({ lastMsgAt: now, restarted: true, seq: 0, epoch: g.epoch ?? state.epoch, dismissed: false })
      else set({ lastMsgAt: now, missedExtra: state.missedExtra + (g.lost || 0), dismissed: false })
      return true
    }
  }
  if (typeof msg.type === 'string') { set({ lastMsgAt: now }); return true } // a message type this page does not know: ignored
  // a status snapshot
  const server = typeof msg.server_time_unix_ms === 'number' ? msg.server_time_unix_ms : null
  let jump = state.clockJump
  const local = Date.now()
  if (server !== null && prevServerMs !== null && Math.abs((server - prevServerMs) - (local - prevLocalMs)) > 5000) jump = true
  if (server !== null) { prevServerMs = server; prevLocalMs = local }
  set({ lastMsgAt: now, clockJump: jump })
  return false
}

export function dismissMissed() { set({ dismissed: true, missed: [], missedExtra: 0, restarted: false }) }

/** Seconds since the last message from the server, ticking once a second while the page is open. */
export function useStaleSeconds(): number {
  const j = useJournal()
  const [, tick] = useState(0)
  useEffect(() => { const id = window.setInterval(() => tick((n) => n + 1), 1000); return () => window.clearInterval(id) }, [])
  return Math.max(0, Math.round((performance.now() - j.lastMsgAt) / 1000))
}

/** The connection is lost: the socket is closed, or has been silent for longer than the server ever is. */
export const isLost = (j: JournalState, staleS: number) => !j.connected || staleS >= SILENT_AFTER_S

// Plain words for the events worth a line, by key (en.json `journal.ev.*`); the event names themselves stay English (they are the API).
const WORDED = ['mount_tracking_changed', 'mount_slew_finished', 'mount_home_changed', 'mount_link_lost', 'mount_reconnected', 'mount_moving_not_ours', 'engine_stalled', 'usb_trouble', 'auto_flip_started', 'mount_sync', 'mount_stopped_tracking']
const PLAIN: Record<string, () => string> = {
  mount_slew_finished: () => t('journal.ev.mount_slew_finished'),
  mount_link_lost: () => t('journal.ev.mount_link_lost'),
  mount_reconnected: () => t('journal.ev.mount_reconnected'),
  mount_moving_not_ours: () => t('journal.ev.mount_moving_not_ours'),
  usb_trouble: () => t('journal.ev.usb_trouble'),
  auto_flip_started: () => t('journal.ev.auto_flip_started'),
  mount_sync: () => t('journal.ev.mount_sync'),
}
/** Plain words for an event, or null when it is not worth a line (it is counted in "and N more"). */
export function describe(e: JournalEvent): string | null {
  const d = e.detail ?? {}
  if (e.event === 'notice') return String(d.text ?? '') || t('journal.ev.notice')
  if (!WORDED.includes(e.event)) return null
  if (e.event === 'mount_tracking_changed') return t(d.tracking ? 'journal.ev.mount_tracking_on' : 'journal.ev.mount_tracking_off')
  if (e.event === 'mount_home_changed') return t(d.at_home ? 'journal.ev.mount_at_home' : 'journal.ev.mount_left_home')
  if (e.event === 'mount_stopped_tracking') return t(d.why ? 'journal.ev.mount_stopped_tracking_why' : 'journal.ev.mount_stopped_tracking', { why: String(d.why ?? '') })
  if (e.event === 'engine_stalled') return t('journal.ev.engine_stalled', { seconds: String(d.seconds ?? '?') })
  return PLAIN[e.event]?.() ?? null
}

export interface MissedSummary { lines: string[]; more: number; total: number }
/** Up to MISSED_SHOWN lines, newest last, and how many events were not listed. */
export function summarise(j: Pick<JournalState, 'missed' | 'missedExtra'>): MissedSummary {
  const lines = j.missed.flatMap((e) => { const w = describe(e); return w ? [`${fmtTime(new Date(e.t), { hour: '2-digit', minute: '2-digit', second: '2-digit' })} ${w}`] : [] })
  const shown = lines.slice(-MISSED_SHOWN)
  const total = j.missed.length + j.missedExtra
  return { lines: shown, more: Math.max(0, total - shown.length), total }
}
