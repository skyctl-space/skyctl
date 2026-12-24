import { useEffect, useState } from 'react'
import { api } from '../../api'
import { t, tr } from '../../i18n'
import type { JournalEvent } from '../../journal'
import type { PanelCtx } from '../../shell/types'
import type { Night } from '../plan/Tonight'

/** What the Logs screen reads: the journal with the box's sentences (D5), the night, the run's frames, the guide samples and the cooler's history. All of them are reads. */
export type Lane = 'run' | 'mount' | 'guiding' | 'camera' | 'focus' | 'box'
export type Chapter = 'setup' | 'night' | 'morning'
export interface Story { key: string; params?: Record<string, string> | null; text: string; lane: Lane; chapter?: Chapter; needs_you: boolean }
export type LogEvent = JournalEvent & { story?: Story }

/** One record of `GET /api/run/{id}/frames`, with what this screen uses of it. */
export interface Frame {
  n: number; node: string; filter: string; t: string | null; exposure_s: number | null; temp_c: number | null
  /** the mosaic panel's label (`P4`) when the frame is of one */
  panel?: string
  hfr_px: number | null; stars: number; guide_rms_arcsec: number | null; left_out?: { reason: 'no_stars' | 'few_stars' | 'large_stars' } | null
}
export interface Row {
  id: string; ms: number; lane: Lane; chapter: Chapter; needs: boolean; tone: 'warn' | 'bad' | null; text: string
  /** the journal's event behind the row (absent for a frame the box left out: that is read from the run's records) */
  ev?: LogEvent; frame?: Frame
}

export const SHOWN = 2000
export const msOf = (iso: string | null | undefined): number => (iso ? Date.parse(/[zZ]|[+-]\d\d:\d\d$/.test(iso) ? iso : `${iso}Z`) : NaN)

/** The journal's newest events, oldest first, read again when the box has journalled something new. */
export function useEvents(c: PanelCtx): { events: LogEvent[] | null; err: string | null } {
  const [events, setEvents] = useState<LogEvent[] | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const head = c.status?.event_head
  useEffect(() => {
    let alive = true
    api<{ head: number }>('GET', '/events?limit=1')
      .then((h) => api<{ events: LogEvent[] }>('GET', `/events?since=${Math.max(0, h.head - SHOWN)}&limit=${SHOWN}`))
      .then((r) => { if (alive) { setEvents(r.events); setErr(null) } })
      .catch((e: Error) => { if (alive) setErr(e.message) })
    return () => { alive = false }
  }, [head])
  return { events, err }
}

/** The run's frames (the plan run, else the last hand run): none is normal. */
export function useFrames(c: PanelCtx): { runId: string | null; frames: Frame[] } {
  const runId = c.status?.plan_run?.run_id ?? c.status?.hand_run?.run_id ?? null
  const [frames, setFrames] = useState<Frame[]>([])
  const count = c.status?.filter_plan?.frames_done ?? 0
  const state = c.status?.plan_run?.state ?? c.status?.hand_run?.state ?? ''
  useEffect(() => {
    if (!runId) { setFrames([]); return }
    let alive = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const load = () => api<{ frames: Frame[]; pending: number }>('GET', `/run/${encodeURIComponent(runId)}/frames`)
      .then((r) => { if (alive) { setFrames(r.frames); if (r.pending > 0) timer = setTimeout(load, 3000) } })
      .catch(() => { if (alive) setFrames([]) })
    void load()
    return () => { alive = false; if (timer) clearTimeout(timer) }
  }, [runId, count, state])
  return { runId, frames }
}

/** A read that may be refused (no site, no camera): then there is nothing to draw, and nothing to say. Read again every `everyS`. */
export function useQuiet<T>(path: string | null, everyS = 60): T | null {
  const [data, setData] = useState<T | null>(null)
  useEffect(() => {
    setData(null)
    if (!path) return
    let alive = true
    const load = () => api<T>('GET', path).then((r) => { if (alive) setData(r) }).catch(() => undefined)
    void load()
    const id = window.setInterval(() => { if (!document.hidden) void load() }, everyS * 1000)
    return () => { alive = false; window.clearInterval(id) }
  }, [path, everyS])
  return data
}

export function useSkyNight(date: string | null): Night | null {
  const n = useQuiet<Night & { site?: null }>(date ? `/sky/night?date=${date}` : null, 600)
  return n && n.window ? n : null
}
export interface GuideSample { t: number; ra: number | null; dec: number | null }
export const useGuideSamples = (): GuideSample[] => useQuiet<{ samples: GuideSample[] }>('/guide/samples', 30)?.samples ?? []
export interface CoolerSample { t: number; temp_c: number | null; power_pct: number | null; target_c: number | null }
export const useCoolerHistory = (): CoolerSample[] => useQuiet<{ samples: CoolerSample[] }>('/camera/cooler/history', 60)?.samples ?? []

/** A night runs from noon to noon of the browser's clock: the evening's date names it (`YYYY-MM-DD`). */
export function nightOf(ms: number): string {
  const d = new Date(ms - 12 * 3600_000)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}
export const noonOf = (night: string): number => { const [y, m, d] = night.split('-').map(Number); return new Date(y, m - 1, d, 12).getTime() }

const median = (v: number[]): number | null => {
  if (!v.length) return null
  const s = [...v].sort((a, b) => a - b)
  return (s[(s.length - 1) >> 1] + s[s.length >> 1]) / 2
}
/** What the ten kept frames of the same kind before this one showed (the box's own yardstick, `imagehistory.rs`): for the words only. */
export function usualBefore(frames: Frame[], f: Frame): { stars: number | null; hfr: number | null } {
  const before = frames.filter((x) => x.n < f.n && !x.left_out && x.node === f.node && x.filter === f.filter && x.exposure_s === f.exposure_s).slice(-10)
  return { stars: median(before.map((x) => x.stars)), hfr: median(before.flatMap((x) => (x.hfr_px == null ? [] : [x.hfr_px]))) }
}

export function leftOutText(frames: Frame[], f: Frame): string {
  const u = usualBefore(frames, f)
  if (f.left_out?.reason === 'large_stars' && f.hfr_px != null && u.hfr != null) return t('deepsky.logs.left_out_large', { n: f.n, hfr: f.hfr_px.toFixed(1), usual: u.hfr.toFixed(1) })
  if (f.left_out?.reason === 'few_stars' && u.stars != null) return t('deepsky.logs.left_out_few', { n: f.n, stars: f.stars, usual: Math.round(u.stars) })
  return t('deepsky.logs.left_out_none', { n: f.n })
}

/**
 * The rows of one night, oldest first: the events that have a sentence, the warnings and errors that have none (a problem is never hidden), the frames the
 * box left out, and with `all` every other event under its own name.
 */
export function rowsOf(events: LogEvent[], frames: Frame[], night: string, all: boolean): Row[] {
  const rows: Row[] = []
  for (const e of events) {
    const ms = msOf(e.t)
    if (!Number.isFinite(ms) || nightOf(ms) !== night) continue
    const bad = e.severity === 'error', warn = e.severity === 'warn'
    if (!e.story && !bad && !warn && !all) continue
    const s = e.story
    const text = s ? tr(s.key, s.params ?? null, s.text) : e.event
    rows.push({ id: `e${e.seq}`, ms, lane: s?.lane ?? 'box', chapter: s?.chapter ?? 'night', needs: s ? s.needs_you || bad : bad || warn, tone: bad ? 'bad' : s?.needs_you || warn ? 'warn' : null, text, ev: e })
  }
  for (const f of frames) {
    const ms = msOf(f.t)
    if (!f.left_out || !Number.isFinite(ms) || nightOf(ms) !== night) continue
    rows.push({ id: `f${f.n}`, ms, lane: 'camera', chapter: 'night', needs: true, tone: 'warn', text: leftOutText(frames, f), frame: f })
  }
  return rows.sort((a, b) => a.ms - b.ms)
}

/** The night on screen: the one of the newest thing in the journal (tonight's while the night goes), else tonight's. */
export function shownNight(events: LogEvent[] | null): { night: string; tonight: boolean } {
  const now = nightOf(Date.now())
  const last = events?.length ? msOf(events[events.length - 1].t) : NaN
  const night = Number.isFinite(last) ? nightOf(last) : now
  return { night, tonight: night === now }
}

/** A site's coordinates are private (a screenshot leaks them): fields that carry them are masked until the person asks. */
const SITE_FIELD = /^(lat|latitude|lon|lng|longitude)(_deg|_east_deg)?$/i
export const MASK = '••••'
export const maskSite = (v: unknown, show: boolean): unknown => {
  if (show || v == null || typeof v !== 'object') return v
  if (Array.isArray(v)) return v.map((x) => maskSite(x, show))
  return Object.fromEntries(Object.entries(v as Record<string, unknown>).map(([k, x]) => [k, SITE_FIELD.test(k) ? MASK : maskSite(x, show)]))
}

/** Copies text; true when it was copied (a page that is not secure has no clipboard: the text stays selectable in its box). */
export async function copyText(text: string): Promise<boolean> {
  try { await navigator.clipboard.writeText(text); return true } catch { return false }
}
