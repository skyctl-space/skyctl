import type { FlipSearch, Status } from './api'
import { noun, profileOf } from './profile'

/**
 * The meridian flip as six milestones, so a person can see what is going on and what is next (the strip over the picture and the list in its card).
 * Everything here is derived from the server status (`flip`, `auto_flip`, `flip_target`, `last_flip`); the one thing the status does not carry is
 * what the page itself saw (a recording that was running, guiding that was on, when the flip ended), which `FlipMemory` holds.
 */

export type StepState = 'done' | 'now' | 'todo' | 'failed'
export type StepId = 'saved' | 'cross' | 'start' | 'find' | 'centre' | 'resume'
export interface Step {
  id: StepId
  title: string
  /** One line that says what happens in this step. */
  why: string
  state: StepState
  /** Planned, or when it happened, in the person's local time ("14:05"); null until there is one to say. */
  time: string | null
  /** A second line, only for the one step that needs it ("Guiding is calibrated again if it was on"). */
  sub?: string
}
export type FlipView = 'armed' | 'running' | 'done' | 'failed'
export type FlipTone = 'info' | 'warn' | 'ok' | 'bad'
export interface Timeline {
  view: FlipView
  steps: Step[]
  /** The step in progress (0 to 5); on a finished flip the last one, or the one that failed. */
  current: number
  /** The current step in words, for the strip ("Turning over"). */
  words: string
  tone: FlipTone
  /** Seconds since the flip started (running) or how long it took (finished); null before it starts. */
  elapsed_s: number | null
  search: FlipSearch | null
  /** What the server said when the flip ended, as plain words with a capital: only for a flip that did not finish cleanly. */
  result: string | null
  /** A flip that is done or gave up stays until it is dismissed or this key changes: the page keeps what it dismissed by it. */
  key: string
}

/** What the page remembers across status updates. */
export interface FlipMemory {
  /** A recording was running (or paused for the flip) before and during this flip. */
  recording: boolean
  /** Guiding was on when the flip started (or is on while it is armed). */
  guiding: boolean
  /** The last phase seen while the flip ran. */
  lastPhase: string | null
  /** When the flip ended, by the page's clock (ms), and whether the page only learnt of it on loading. */
  finishedAt: number | null
  fromLoad: boolean
}
export const newMemory = (): FlipMemory => ({ recording: false, guiding: false, lastPhase: null, finishedAt: null, fromLoad: false })

/** How long a flip that finished well stays on screen, and how long a page that has just loaded still shows one that failed. */
export const DONE_SHOW_MS = 30_000
export const FAILED_SHOW_MS = 30 * 60_000
/** The meridian is this close (minutes) before the timeline of an armed automatic flip is shown; never less than the minutes before it that the position is saved. */
export const NEAR_MIN = 15

interface LastFlip { pre?: { unix?: number }; finished_unix?: number; total_s?: number; result?: string; ended_in?: string; started_unix?: number }
const lastOf = (s: Status): LastFlip | null => (s.last_flip && typeof s.last_flip === 'object' ? (s.last_flip as LastFlip) : null)

/** "14:05" in the person's own time. */
export const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false })
/** "0:42", "12:05". */
export const mmss = (s: number) => { const t = Math.max(0, Math.round(s)); return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}` }
const cap = (t: string) => t.charAt(0).toUpperCase() + t.slice(1)
const lower = (t: string) => t.charAt(0).toLowerCase() + t.slice(1)

/** Which of the six steps a phase of the running flip belongs to. */
export function stepOfPhase(phase: string | null | undefined): number {
  switch (phase) {
    case 'settling': case 'searching': return 3
    case 'centring': case 'recalibrating': case 're-centring': return 4
    default: return 2 // slewing, and anything not known yet
  }
}

/**
 * Keeps the memory up to date from one status. Pure apart from the memory it is given and `now`, so it is the same on every render.
 * `now` is the page's clock in ms.
 */
export function remember(m: FlipMemory, s: Status | null, now: number, first: boolean): FlipMemory {
  if (!s) return m
  const a = s.auto_flip, f = s.flip
  const recordingNow = s.capture.state !== 'idle' || !!a?.resume_pending
  if (f) {
    return { recording: m.recording || recordingNow, guiding: m.guiding || !!f.guiding_was_on, lastPhase: f.phase, finishedAt: null, fromLoad: false }
  }
  if (m.lastPhase != null && m.finishedAt == null) return { ...m, finishedAt: now, fromLoad: false } // it ended since the last look
  const last = lastOf(s)
  if (first && m.finishedAt == null && last?.finished_unix) return { ...m, finishedAt: last.finished_unix * 1000, fromLoad: true }
  if (a?.enabled && (a.stage === 'waiting' || a.stage === 'recorded')) return { ...m, recording: recordingNow, guiding: s.guiding.state === 'guiding' }
  return m
}

/** The timeline to show now, or null when there is nothing to show (the strip is then absent, not greyed). */
export function flipTimeline(s: Status | null, m: FlipMemory, now: number): Timeline | null {
  if (!s) return null
  const a = s.auto_flip, f = s.flip, ft = s.flip_target
  const last = lastOf(s)
  const body = noun(profileOf(s))
  const mins = ft?.minutes_to_meridian ?? null
  const meridianMs = mins != null ? now + mins * 60_000 : null

  let view: FlipView | null = null
  let ok = false
  if (f) view = 'running'
  else if (m.finishedAt != null && last?.result) {
    ok = last.result.startsWith('done')
    const age = now - m.finishedAt
    if (ok) { if (age < DONE_SHOW_MS || (a?.resume_pending && m.recording)) view = 'done' }
    else if (!m.fromLoad || age < FAILED_SHOW_MS) view = 'failed'
  }
  if (!view && a?.enabled && ft && mins != null) {
    if (a.stage === 'recorded' || (a.stage === 'waiting' && mins > 0 && mins <= Math.max(NEAR_MIN, a.record_min + 1))) view = 'armed'
  }
  if (!view) return null

  const record = view === 'armed' ? m.recording || s.capture.state !== 'idle' : m.recording
  const stage = a?.stage
  let current: number
  if (view === 'armed') current = stage === 'waiting' ? 0 : mins != null && mins > 0 ? 1 : 2
  else if (view === 'running') current = stepOfPhase(f!.phase)
  else if (view === 'done') current = 5
  else current = Math.min(5, stepOfPhase(m.lastPhase ?? last?.ended_in))

  const planned = (offsetMin: number) => (meridianMs != null && a ? meridianMs + offsetMin * 60_000 : null)
  const preMs = last?.pre?.unix ? last.pre.unix * 1000 : null
  const savedMs = view === 'armed' && stage !== 'recorded' ? planned(-(a?.record_min ?? 0)) : preMs ?? planned(-(a?.record_min ?? 0))
  const startMs = view === 'armed' ? planned(a?.flip_min ?? 0)
    : last?.started_unix ? last.started_unix * 1000
    : last?.finished_unix && last.total_s != null ? (last.finished_unix - last.total_s) * 1000
    : null

  const guiding = m.guiding || (view === 'armed' && s.guiding.state === 'guiding')
  const pending = !!a?.resume_pending
  const time = (ms: number | null) => (ms != null ? clock(ms) : null)
  const steps: Step[] = [
    { id: 'saved', title: 'Position saved', why: `Where the mount points and where the ${body} sits in the picture are recorded, so the flip can come back to them.`, state: 'todo', time: time(savedMs) },
    { id: 'cross', title: `The ${body} crosses the meridian`, why: 'The mount cannot track far past the meridian, so soon after it the mount turns over.', state: 'todo', time: time(meridianMs) },
    { id: 'start', title: 'Flip starts', why: record ? 'The recording pauses and the mount turns over to the other side of its pier.' : 'The mount turns over to the other side of its pier.', state: 'todo', time: time(startMs) },
    { id: 'find', title: `Find the ${body}`, why: `The mount aims where the ${body} was. If it is not in the picture, it looks around that spot a step at a time.`, state: 'todo', time: null },
    { id: 'centre', title: 'Back to its framing', why: 'The guider brings it back to where it was in the picture before the flip.', state: 'todo', time: null, sub: guiding ? 'Guiding is calibrated again if it was on' : undefined },
    record
      ? { id: 'resume', title: 'Recording resumes', why: 'A few seconds after the flip, once the mount and guiding have settled.', state: 'todo', time: null }
      : { id: 'resume', title: 'Flip done', why: `The mount is on the other side and the ${body} is in the picture again.`, state: 'todo', time: null },
  ]
  steps.forEach((st, i) => { st.state = i < current ? 'done' : i === current ? 'now' : 'todo' })
  const finishedMs = last?.finished_unix ? last.finished_unix * 1000 : m.finishedAt
  if (view === 'done') {
    if (!(pending && record)) steps[5].state = 'done'
    steps.forEach((st, i) => { if (i < 5) st.state = 'done' })
    if (steps[5].state === 'done') steps[5].time = time(finishedMs)
  }
  if (view === 'failed') steps[current].state = 'failed'

  const search = view === 'running' && f?.phase === 'searching' ? f.search ?? null : null
  const phase = f?.phase
  let words: string
  let tone: FlipTone = 'info'
  if (view === 'armed') {
    if (current === 0) { const m0 = Math.ceil((mins ?? 0) - (a?.record_min ?? 0)); words = m0 > 0 ? `Saves position in ${m0} min` : 'Saving the position' }
    else if (current === 1) words = `${body} crosses in ${Math.max(1, Math.ceil(mins ?? 0))} min`
    else { const m2 = (mins ?? 0) + (a?.flip_min ?? 0); words = m2 > 0.5 ? `Flip starts in ${Math.ceil(m2)} min` : 'Flip starts any moment' }
  } else if (view === 'running') {
    if (phase === 'searching') { tone = 'warn'; words = search && search.look > 0 ? `Searching, step ${search.look} of ${search.of}` : 'Searching' }
    else if (phase === 'settling') words = `Finding the ${body}`
    else if (phase === 'centring') words = 'Re-framing'
    else if (phase === 'recalibrating') words = 'Calibrating guiding'
    else if (phase === 're-centring') words = 'Re-framing'
    else words = 'Turning over'
  } else if (view === 'done') { tone = 'ok'; words = pending && record ? 'Resuming the recording' : 'Flip done' }
  else { tone = 'bad'; words = last?.result?.startsWith('cancelled') ? 'Flip stopped' : 'Flip did not finish' }

  const raw = view === 'failed' ? last?.result ?? '' : ''
  const result = view === 'failed' ? (raw.startsWith('cancelled') ? `You stopped the flip (${raw.replace(/^cancelled:\s*/, '')}).` : cap(raw.replace(/\s+/g, ' ').trim())) || null : null
  const elapsed = view === 'running' ? f!.elapsed_s : view === 'armed' ? null : last?.total_s ?? null
  return { view, steps, current, words, tone, elapsed_s: elapsed, search, result, key: view === 'done' || view === 'failed' ? `fin:${m.finishedAt}` : 'live' }
}

/** The label a screen reader gets for the strip: "Meridian flip, step 3 of 6, turning over, 0:42. Open the list". */
export function stripLabel(t: Timeline, open: boolean): string {
  const time = t.elapsed_s != null ? `, ${mmss(t.elapsed_s)}` : ''
  return `Meridian flip, step ${t.current + 1} of ${t.steps.length}, ${lower(t.words)}${time}. ${open ? 'Close the list' : 'Open the list'}`
}

/** "Step 7 of 90, 0.8 degrees from the aim" while searching. */
export function searchText(q: FlipSearch): string {
  if (q.look <= 0) return `Step 0 of ${q.of}: about to look`
  return `Step ${q.look} of ${q.of}${q.radius_deg_now != null ? `, ${q.radius_deg_now.toFixed(1)} degrees from the aim` : ''}`
}

/** Where to draw the ring on the picture after a flip that did not finish: the framing the object had before the flip, in picture coordinates. */
export interface FramingMarker { x: number; y: number; w: number; h: number }
/** How long the ring stays, and how close (as a share of the picture's short side) the object must be to it for the ring to be taken away. */
export const MARKER_SHOW_MS = 30 * 60_000
export const MARKER_NEAR = 0.08

/**
 * The ring for a flip that did not finish, or null: from `last_flip.framing`, while guiding has not started, the object is not already at it, the
 * flip ended less than 30 minutes ago, the picture is the size the framing was recorded for and the place is inside it. The caller passes it only
 * while the failed timeline is shown, so hiding the timeline takes the ring away. An arrow for a place outside the picture is not drawn.
 */
export function framingMarker(s: Status | null, finishedAt: number | null, now: number): FramingMarker | null {
  const f = (s?.last_flip as { framing?: { x?: number; y?: number; frame_w?: number; frame_h?: number } | null } | null | undefined)?.framing
  if (!s || !f || finishedAt == null || now - finishedAt >= MARKER_SHOW_MS) return null
  const { x, y, frame_w: w, frame_h: h } = f
  if (typeof x !== 'number' || typeof y !== 'number' || typeof w !== 'number' || typeof h !== 'number') return null
  if (![x, y, w, h].every(Number.isFinite)) return null
  const cam = s.camera
  if (!cam || Math.abs(cam.width - w) > 1 || Math.abs(cam.height - h) > 1) return null
  if (s.guiding?.state === 'guiding') return null
  if (x < 0 || x > w || y < 0 || y > h) return null
  const sun = s.sun?.pos
  if (sun && Math.hypot(sun.x - x, sun.y - y) <= MARKER_NEAR * Math.min(w, h)) return null
  return { x, y, w, h }
}

// the marker is worked out beside the timeline (which knows what was dismissed) and drawn by the live view: one value between them
let current: FramingMarker | null = null
const listeners = new Set<() => void>()
export const setFramingMarker = (m: FramingMarker | null) => {
  if (JSON.stringify(m) === JSON.stringify(current)) return
  current = m
  listeners.forEach((l) => l())
}
export const subscribeFramingMarker = (l: () => void) => { listeners.add(l); return () => { listeners.delete(l) } }
export const getFramingMarker = () => current
