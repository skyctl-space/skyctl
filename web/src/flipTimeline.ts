import type { FlipSearch, Status } from './api'
import { noun, profileOf } from './profile'
import { t as tx } from './i18n'
import { formatTime } from './timeofday'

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
  /** A line that is always shown under the step (which meridian the flip follows, when the mount's and the Sun's differ). */
  note?: string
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
  /** The same as one sentence that names the flip first, for the overlay's header ("Meridian flip: turning over"). */
  head: string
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
/** A flip that did not finish stays this long unless it needs the person (a recording paused for it, a question): it was stuck on the picture for
 *  half an hour while guiding held and the recording ran again (2026-12-18). */
export const FAILED_AUTOHIDE_MS = 2 * 60_000
/** Guiding with an error under this (pixels) is the target held: a pill that says the flip did not finish goes away once it is, and the recording runs. */
export const HELD_PX = 60
/** The meridian is this close (minutes) before the timeline of an armed automatic flip is shown; never less than the minutes before it that the position is saved. */
export const NEAR_MIN = 15

interface LastFlip { pre?: { unix?: number }; finished_unix?: number; total_s?: number; result?: string; ended_in?: string; started_unix?: number }
const lastOf = (s: Status): LastFlip | null => (s.last_flip && typeof s.last_flip === 'object' ? (s.last_flip as LastFlip) : null)

/** "14:05" in the person's own time. */
export const clock = (ms: number) => formatTime(new Date(ms))
/** "0:42", "12:05". */
export const mmss = (s: number) => { const t = Math.max(0, Math.round(s)); return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}` }
const cap = (t: string) => t.charAt(0).toUpperCase() + t.slice(1)
const lower = (t: string) => t.charAt(0).toLowerCase() + t.slice(1)

/** Which of the six steps a phase of the running flip belongs to. */
export function stepOfPhase(phase: string | null | undefined): number {
  switch (phase) {
    case 'settling': case 'searching': return 3
    case 'centring': case 'recalibrating': case 're-centring': case 'nudging': return 4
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

/** The recording is paused for the flip (Resume continues it) or the flip asks something: the pill stays until the person has dealt with it. */
export function needsPerson(s: Status): boolean {
  return !!s.flip_ask || !!s.flip_help || s.capture.paused_reason === 'paused for the meridian flip'
}

/** Whatever started them, the target is held by guiding and the recording (if there was one) runs: the flip's own milestones do not matter any more. */
export function flipSettled(s: Status, m: FlipMemory): boolean {
  if (s.guiding?.state !== 'guiding' || (s.guiding.error_px ?? Infinity) > HELD_PX || needsPerson(s)) return false
  return !m.recording || (s.capture.state !== 'idle' && !s.capture.paused)
}

/** The timeline to show now, or null when there is nothing to show (the strip is then absent, not greyed). */
export function flipTimeline(s: Status | null, m: FlipMemory, now: number): Timeline | null {
  if (!s) return null
  const a = s.auto_flip, f = s.flip, ft = s.flip_target
  const last = lastOf(s)
  const body = noun(profileOf(s))
  // the flip starts by the meridian of the clock the server says (the mount's own, or the Sun's); an older server says nothing: the target's number
  const clockMin = a?.clock === 'mount' ? a.mount_min : a?.clock === 'sun' ? a.sun_min : undefined
  const mins = typeof clockMin === 'number' && Number.isFinite(clockMin) ? clockMin : ft?.minutes_to_meridian ?? null
  const apart = typeof a?.mount_min === 'number' && typeof a?.sun_min === 'number' ? Math.abs(a.mount_min - a.sun_min) : 0
  const meridianMs = mins != null ? now + mins * 60_000 : null

  let view: FlipView | null = null
  let ok = false
  if (f) view = 'running'
  else if (m.finishedAt != null && last?.result) {
    ok = last.result.startsWith('done')
    const age = now - m.finishedAt
    if (ok) { if (age < DONE_SHOW_MS || (a?.resume_pending && m.recording)) view = 'done' }
    else if (!flipSettled(s, m) && (needsPerson(s) || age < FAILED_AUTOHIDE_MS) && (!m.fromLoad || age < FAILED_SHOW_MS)) view = 'failed'
  }
  if (!view && a?.enabled && ft && mins != null) {
    // past the meridian the flip is still to come (the server may say 'waiting' for a minute before 'recorded'): the overlay stays until it runs
    // a mount at home or parked is past nothing (ADR 0037): no "starts any moment" over a mount that stands still
    const stands = mins <= 0 && (s.mount?.at_home === true || s.mount?.park === 'parked')
    if (a.stage === 'recorded' || a.stage === 'flipping' || (a.stage === 'waiting' && !stands && mins <= Math.max(NEAR_MIN, a.record_min + 1) && mins > -NEAR_MIN)) view = 'armed'
  }
  if (!view) return null

  const record = view === 'armed' ? m.recording || s.capture.state !== 'idle' : m.recording
  const stage = a?.stage
  let current: number
  if (view === 'armed') current = stage === 'waiting' && mins != null && mins > 0 ? 0 : mins != null && mins > 0 ? 1 : 2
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
    { id: 'saved', title: tx('fliptimeline.position_saved'), why: tx('fliptimeline.where_the_mount_points_and', { body }), state: 'todo', time: time(savedMs) },
    { id: 'cross', title: tx('fliptimeline.the_body_crosses_the_meridian', { body }), why: tx('fliptimeline.the_mount_cannot_track_far'), state: 'todo', time: time(meridianMs),
      note: apart > 1 && a?.clock ? tx(a.clock === 'mount' ? 'fliptimeline.clock_mount' : 'fliptimeline.clock_sun', { body, minutes: apart.toFixed(1) }) : undefined },
    { id: 'start', title: tx('fliptimeline.flip_starts'), why: record ? tx('fliptimeline.the_recording_pauses_and_the') : tx('fliptimeline.the_mount_turns_over_to'), state: 'todo', time: time(startMs) },
    { id: 'find', title: tx('fliptimeline.find_the_body', { body }), why: tx('fliptimeline.the_mount_aims_where_the', { body }), state: 'todo', time: null },
    { id: 'centre', title: tx('fliptimeline.back_to_its_framing'), why: tx('fliptimeline.the_guider_brings_it_back'), state: 'todo', time: null, sub: guiding ? tx('fliptimeline.guiding_is_calibrated_again_if') : undefined },
    record
      ? { id: 'resume', title: tx('fliptimeline.recording_resumes'), why: tx('fliptimeline.a_few_seconds_after_the'), state: 'todo', time: null }
      : { id: 'resume', title: tx('fliptimeline.flip_done'), why: tx('fliptimeline.the_mount_is_on_the', { body }), state: 'todo', time: null },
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
  let head: string
  let tone: FlipTone = 'info'
  if (view === 'armed') {
    if (current === 0) { const m0 = Math.ceil((mins ?? 0) - (a?.record_min ?? 0)); words = m0 > 0 ? tx('fliptimeline.saves_position_in_m0_min', { m0 }) : tx('fliptimeline.saving_the_position'); head = m0 > 0 ? tx('fliptimeline.head_saves_in', { m0 }) : tx('fliptimeline.head_saving') }
    else if (current === 1) { const value = Math.max(1, Math.ceil(mins ?? 0)); words = tx('fliptimeline.body_crosses_in_value_min', { body, value }); head = tx('fliptimeline.head_crosses_in', { body, value }) }
    else { const m2 = (mins ?? 0) + (a?.flip_min ?? 0); words = m2 > 0.5 ? tx('fliptimeline.flip_starts_in_m2_min', { m2: Math.ceil(m2) }) : tx('fliptimeline.flip_starts_any_moment'); head = m2 > 0.5 ? tx('fliptimeline.head_starts_in', { m2: Math.ceil(m2) }) : tx('fliptimeline.head_starts_now') }
  } else if (view === 'running') {
    if (phase === 'searching') { tone = 'warn'; const look = search?.look ?? 0; words = search && look > 0 ? tx('fliptimeline.searching_step_look_of_of', { look, of: search.of }) : tx('fliptimeline.searching'); head = search && look > 0 ? tx('fliptimeline.head_searching_step', { look, of: search.of }) : tx('fliptimeline.head_searching') }
    else if (phase === 'settling') { words = tx('fliptimeline.finding_the_body', { body }); head = tx('fliptimeline.head_finding', { body }) }
    else if (phase === 'centring' || phase === 're-centring') { words = 'Re-framing'; head = tx('fliptimeline.head_reframing') }
    else if (phase === 'recalibrating') { words = tx('fliptimeline.calibrating_guiding'); head = tx('fliptimeline.head_calibrating') }
    else { words = tx('fliptimeline.turning_over'); head = tx('fliptimeline.head_turning') }
  } else if (view === 'done') { tone = 'ok'; const resuming = pending && record; words = resuming ? tx('fliptimeline.resuming_the_recording') : tx('fliptimeline.flip_done'); head = resuming ? tx('fliptimeline.head_resuming') : tx('fliptimeline.head_done') }
  else { tone = 'bad'; const stopped = !!last?.result?.startsWith('cancelled'); words = stopped ? tx('fliptimeline.flip_stopped') : tx('fliptimeline.flip_did_not_finish'); head = stopped ? tx('fliptimeline.head_stopped') : tx('fliptimeline.head_failed') }

  if (view === 'running' && s.flip_ask) { tone = 'warn'; words = tx('fliptimeline.words_asks'); head = tx('fliptimeline.head_asks') }

  const raw = view === 'failed' ? last?.result ?? '' : ''
  const result = view === 'failed' ? (raw.startsWith('cancelled') ? tx('fliptimeline.you_stopped_the_flip_raw', { raw: raw.replace(/^cancelled:\s*/, '') }) : cap(raw.replace(/\s+/g, ' ').trim())) || null : null
  const elapsed = view === 'running' ? f!.elapsed_s : view === 'armed' ? null : last?.total_s ?? null
  return { view, steps, current, words, head, tone, elapsed_s: elapsed, search, result, key: view === 'done' || view === 'failed' ? `fin:${m.finishedAt}` : 'live' }
}

/** The label a screen reader gets for the strip: "Meridian flip, step 3 of 6, turning over, 0:42. Open the list". */
export function stripLabel(t: Timeline, open: boolean): string {
  const time = t.elapsed_s != null ? `, ${mmss(t.elapsed_s)}` : ''
  return tx('fliptimeline.meridian_flip_step_current_of', { current: t.current + 1, length: t.steps.length, words: lower(t.words), time, open: open ? tx('fliptimeline.close_the_list') : tx('fliptimeline.open_the_list') })
}

/** "Step 7 of 90, 0.8 degrees from the aim" while searching. */
export function searchText(q: FlipSearch): string {
  if (q.look <= 0) return tx('fliptimeline.step_0_of_of_about', { of: q.of })
  return `Step ${q.look} of ${q.of}${q.radius_deg_now != null ? tx('fliptimeline.radius_deg_now_degrees_from', { radius_deg_now: q.radius_deg_now.toFixed(1) }) : ''}`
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
