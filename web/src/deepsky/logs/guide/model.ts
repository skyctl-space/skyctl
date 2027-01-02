/**
 * The guide log analysis in Logs (slice 2 of docs/project/mockups-guide-log-2027-01-02): what the server answers (`GET /api/guide/logs`,
 * `GET /api/guide/log/analysis`), and the pure choices the screen makes from it (the unit, which stretch an entry opens, the plot's axes).
 * No text and no React here: it is unit-tested alone (`web/unit/guide-log.test.ts`).
 */
export interface GStretch {
  id: string; kind: 'guiding' | 'calibration'; start_utc: string; start_ms: number; end_utc: string | null; end_ms: number | null; open: boolean
  frames: number; lost: number; dithers: number; pier: string | null; pixel_scale_arcsec: number | null
  rms_px: number | null; rms_arcsec: number | null; ok: boolean | null
}
export interface GLog { file: string; bytes: number; modified_unix: number; too_large: boolean; stretches: GStretch[] }
export interface Rms { total: number; ra: number; dec: number }
export interface Summary {
  frames: number; measured: number; lost: number; dithers: number; settling_frames: number; duration_s: number
  rms_px: Rms | null; rms_arcsec: Rms | null; peak: { total_px: number; ra_px: number; dec_px: number; t_ms: number } | null; snr_mean: number | null
}
export interface Column { t_ms: number; n: number; ra_min: number; ra_max: number; dec_min: number; dec_max: number; settling: boolean; lost: number }
export interface GEvent { t_ms: number; frame: number; kind: string; text: string; settled: boolean | null; dx: number | null; dy: number | null }
export type View = 'time' | 'scatter' | 'dithers' | 'periodic'
export interface Ellipse { major_px: number; minor_px: number; angle_deg: number; elongation: number | null }
export interface Hist { counts: number[]; gauss: number[]; rms_px: number; mean_px: number; outside: number }
export interface Scatter {
  points: [number, number][]; frames: number; decimated: boolean; ellipse: Ellipse | null; limit_px: number; bin_px: number; ra: Hist | null; dec: Hist | null
}
export interface Rule { tolerance_px: number; settle_s: number; timeout_s: number }
export interface DitherRow {
  t_ms: number; frame: number; dx_px: number | null; dy_px: number | null; amount_px: number | null; outcome: 'settled' | 'gave_up' | 'unfinished'
  settle_s: number | null; frames_to_settle: number; peak_px: number | null; rule: Rule | null; met_rule: boolean | null; curve: [number, number][]
}
export interface DitherSummary {
  count: number; settled: number; gave_up: number; unfinished: number; met_rule: number; median_settle_s: number | null; longest_settle_s: number | null
  time_spent_s: number; duration_s: number; median_amount_px: number | null; rule: Rule | null
}
/** One finding of What happened here (`guidefindings.rs`): the sentence is its `key` and `params` (translated) with the server's English as the fallback. */
export interface Finding {
  rule: string; severity: 'warn' | 'info'; stretch: string; from_ms: number; to_ms: number; view: 'time' | 'dithers'
  key: string; evidence_key: string; action_key: string; params: Record<string, string>; evidence: Record<string, number>
  text: string; evidence_text: string; action_text: string
}
/** The periodic error view (`guideperiodic.rs`): the RA with the corrections undone, in pixels, its periodogram and its peaks. */
export interface PCol { t_ms: number; min: number; max: number; start: boolean }
export interface PPeak { period_s: number; amp_px: number; amp_arcsec: number | null; share: number }
export interface Periodic {
  available: boolean; reason: 'no_rate' | 'too_short' | 'no_frames' | null; rate_px_s: number | null; mount: string | null
  samples: number; segments: number; span_s: number; period_min_s: number | null; period_max_s: number | null; rms_px: number | null
  columns: PCol[]; curve: [number, number][]; peaks: PPeak[]
}
export interface Analysis {
  file: string; view: View; settling: 'exclude' | 'include'; stretches: GStretch[]; selection: { stretch: string | null; from_ms: number | null; to_ms: number | null }
  pixel_scale_arcsec: number | null; summary: Summary
  /** view `time` */
  series?: { unit: string; decimation: { columns: number; frames: number; decimated: boolean }; columns: Column[] }
  /** view `scatter` */
  scatter?: Scatter
  /** view `dithers` */
  dithers?: { summary: DitherSummary; list: DitherRow[] }
  /** view `periodic` */
  periodic?: Periodic
  events: GEvent[]; events_truncated: boolean
  findings?: Finding[]
}

/** What an entry asks for: the stretch running now, the stretch at a moment, or one stretch by name. */
export type Target = { kind: 'live' } | { kind: 'at'; ms: number } | { kind: 'stretch'; file: string; id: string }
export interface Ref { file: string; id: string }

export type Unit = 'arcsec' | 'px'
/** The unit really used: arcseconds only when asked for AND the guide optics are known (else pixels, and the switch says why). */
export const unitOf = (want: Unit, scale: number | null | undefined): Unit => (want === 'arcsec' && scale != null && scale > 0 ? 'arcsec' : 'px')
export const toUnit = (px: number, scale: number | null | undefined, unit: Unit): number => (unit === 'arcsec' && scale ? px * scale : px)
/** One error value as text, two decimals in either unit (the unit's sign is the caller's). */
export const fixed = (v: number): string => v.toFixed(2)

const guiding = (logs: GLog[]): (Ref & { s: GStretch })[] =>
  logs.flatMap((l) => l.stretches.filter((s) => s.kind === 'guiding').map((s) => ({ file: l.file, id: s.id, s })))

/** How far from a stretch a moment may be and still be "in" it (an event is journalled a moment before or after the guider's own lines). */
export const NEAR_MS = 10 * 60_000
/** The stretch an entry opens; null when there is none (no guide log yet, or nothing near that moment). */
export function pickStretch(logs: GLog[], target: Target): Ref | null {
  if (target.kind === 'stretch') return logs.some((l) => l.file === target.file && l.stretches.some((s) => s.id === target.id)) ? { file: target.file, id: target.id } : null
  const all = guiding(logs)
  if (!all.length) return null
  if (target.kind === 'live') {
    const open = all.filter((x) => x.s.open)
    const pool = open.length ? open : all
    const best = pool.reduce((a, b) => (b.s.start_ms > a.s.start_ms ? b : a))
    return { file: best.file, id: best.id }
  }
  const ms = target.ms
  const inside = all.filter((x) => x.s.start_ms <= ms && ms <= (x.s.end_ms ?? Infinity))
  if (inside.length) return { file: inside[0].file, id: inside[0].id }
  let best: { x: (typeof all)[number]; d: number } | null = null
  for (const x of all) {
    const d = ms < x.s.start_ms ? x.s.start_ms - ms : ms - (x.s.end_ms ?? x.s.start_ms)
    if (d <= NEAR_MS && (!best || d < best.d)) best = { x, d }
  }
  return best ? { file: best.x.file, id: best.x.id } : null
}

/** The guiding stretches that started in the night whose noon-to-noon window is [from, to). */
export const guidingIn = (logs: GLog[], from: number, to: number): (Ref & { s: GStretch })[] => guiding(logs).filter((x) => x.s.start_ms >= from && x.s.start_ms < to)

const CANDIDATES = [1, 1.5, 2, 3, 4, 5, 6, 8]
/** The half-height of the error plot: the smallest round number that holds `target` (so a spike is clipped, not the whole plot squeezed). */
export function niceLimit(target: number): number {
  if (!(target > 0) || !Number.isFinite(target)) return 1
  const e = Math.floor(Math.log10(target))
  for (const k of [e - 1, e, e + 1]) for (const c of CANDIDATES) { const v = c * 10 ** k; if (v >= target * 0.9999) return Number(v.toPrecision(3)) }
  return 10 ** (e + 2)
}
/** The plot's limit from the errors (in the shown unit) and the stretch's RMS: 2.5 times the RMS, or the 97th percentile of what the columns reach, the larger. */
export function plotLimit(cols: { ra_min: number; ra_max: number; dec_min: number; dec_max: number }[], scale: number, rms: number | null): number {
  const v = cols.flatMap((c) => [Math.abs(c.ra_min), Math.abs(c.ra_max), Math.abs(c.dec_min), Math.abs(c.dec_max)]).map((x) => x * scale).sort((a, b) => a - b)
  const p97 = v.length ? v[Math.min(v.length - 1, Math.floor(v.length * 0.97))] : 0
  return niceLimit(Math.max(p97, rms != null ? 2.5 * rms : 0, 1e-6))
}

const STEPS_MIN = [1, 2, 5, 10, 15, 30, 60, 120, 180, 360]
/** Round clock times (multiples of a step of whole minutes, in the browser's zone) inside [from, to], about `want` of them. */
export function timeTicks(from: number, to: number, want: number, offsetMin = -new Date(from).getTimezoneOffset()): number[] {
  if (!(to > from)) return []
  const stepMin = STEPS_MIN.find((s) => (to - from) / (s * 60_000) <= want) ?? STEPS_MIN[STEPS_MIN.length - 1]
  const step = stepMin * 60_000, off = offsetMin * 60_000
  const out: number[] = []
  for (let x = Math.ceil((from + off) / step) * step - off; x <= to; x += step) out.push(x)
  return out
}

/** The runs of columns that are settling, as [first, last] times (the plot shades them). */
export function settlingRuns(cols: Column[]): [number, number][] {
  const out: [number, number][] = []
  let from: number | null = null, last = 0
  for (const c of cols) {
    if (c.settling) { if (from === null) from = c.t_ms; last = c.t_ms } else if (from !== null) { out.push([from, c.t_ms]); from = null }
  }
  if (from !== null) out.push([from, last])
  return out
}

/** Where the series has a hole (frames lost: the guider sent nothing), as the indices that start a new segment: a gap over four times the usual spacing. */
export function segmentStarts(cols: { t_ms: number }[]): number[] {
  if (cols.length < 3) return [0]
  const d = cols.slice(1).map((c, i) => c.t_ms - cols[i].t_ms).sort((a, b) => a - b)
  const usual = d[d.length >> 1]
  const starts = [0]
  for (let i = 1; i < cols.length; i++) if (cols[i].t_ms - cols[i - 1].t_ms > Math.max(usual * 4, 1)) starts.push(i)
  return starts
}

// ---- Scatter ---------------------------------------------------------------------------------------------------------------------

/** The radius of the scatter plot (in the shown unit): the round number that holds the 97th percentile of the distances from the centre and 2.5 times the total RMS. */
export function scatterLimit(points: [number, number][], scale: number, rmsTotal: number | null): number {
  const d = points.map(([a, b]) => Math.hypot(a, b) * scale).sort((x, y) => x - y)
  const p97 = d.length ? d[Math.min(d.length - 1, Math.floor(d.length * 0.97))] : 0
  return niceLimit(Math.max(p97, rmsTotal != null ? 2.5 * rmsTotal : 0))
}
/** The radii of the rings: round steps that give at least two and at most four rings inside `limit`. */
export function ringRadii(limit: number): number[] {
  if (!(limit > 0)) return []
  const e = Math.floor(Math.log10(limit))
  for (const k of [e - 1, e]) for (const c of [1, 2, 5]) {
    const step = c * 10 ** k
    const n = Math.floor(limit / step + 1e-9)
    if (n >= 2 && n <= 4) return Array.from({ length: n }, (_, i) => Number(((i + 1) * step).toPrecision(6)))
  }
  return [Number((limit / 2).toPrecision(3))]
}
/** The RMS ellipse as a closed polyline in the plot's coordinates (RA along x, Dec along y, both in the unit the limit is in; `scale` turns pixels into it). */
export function ellipsePoints(e: Ellipse, scale: number, steps = 72): [number, number][] {
  const a = (e.angle_deg * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a)
  return Array.from({ length: steps + 1 }, (_, i) => {
    const t = (i / steps) * 2 * Math.PI, u = e.major_px * Math.cos(t) * scale, v = e.minor_px * Math.sin(t) * scale
    return [u * c - v * s, u * s + v * c]
  })
}
/** A histogram's bars as [left, width, height] in 0 to 1 of the plot, and the bell as the points of a line through the bin centres; both share one vertical scale. */
export function histShape(h: Hist): { bars: [number, number, number][]; bell: [number, number][] } {
  const n = h.counts.length
  const top = Math.max(1, ...h.counts, ...h.gauss)
  return {
    bars: h.counts.map((c, i): [number, number, number] => [i / n, 1 / n, c / top]),
    bell: h.gauss.map((g, i): [number, number] => [(i + 0.5) / n, g / top]),
  }
}
/** The SVG path of a line through points given in 0 to 1 (y up) of a box `w` by `h`. */
export const linePath = (pts: [number, number][], w: number, h: number): string => pts.map(([x, y], i) => `${i ? 'L' : 'M'}${(x * w).toFixed(1)} ${((1 - y) * h).toFixed(1)}`).join('')

// ---- Dithers ---------------------------------------------------------------------------------------------------------------------

/** The axes of the dither plot: seconds across (to the timeout or the longest settle, rounded up to a round number) and pixels up (a round number over the largest peak). */
export function ditherAxes(list: DitherRow[], timeout: number | null): { tMax: number; yMax: number } {
  const longest = Math.max(0, ...list.map((d) => Math.max(d.settle_s ?? 0, d.curve.length ? d.curve[d.curve.length - 1][0] : 0)))
  const want = Math.max(longest, timeout ?? 0, 1)
  const step = [5, 10, 20, 30, 60, 120, 300].find((s) => want <= s * 4) ?? 600
  const peak = Math.max(0, ...list.map((d) => d.peak_px ?? 0))
  return { tMax: Math.ceil(want / step) * step, yMax: niceLimit(peak) }
}

/** Did this dither settle, and (when a rule was logged) hold it? A dither with no end in the log is not counted as settled. */
export const ditherOk = (r: DitherRow): boolean => r.outcome === 'settled' && r.met_rule !== false

// ---- What happened here ----------------------------------------------------------------------------------------------------------

/** At most this many findings are listed until the person asks for the rest (design: "at most three show at once"). */
export const FINDINGS_SHOWN = 3
/** A finding's identity on the screen (one per rule and stretch). */
export const findingId = (f: Finding): string => `${f.stretch}/${f.rule}`
/** The findings worst first: Warn before Info, then the longer; the server's order is kept for ties. */
export const orderFindings = (list: Finding[]): Finding[] => list.map((f, i) => ({ f, i })).sort((a, b) => (Number(b.f.severity === 'warn') - Number(a.f.severity === 'warn')) || ((b.f.to_ms - b.f.from_ms) - (a.f.to_ms - a.f.from_ms)) || a.i - b.i).map((x) => x.f)
/** The range of the plot that shows a finding: the finding with a margin of a quarter of its length, and at least a minute either side. */
export function findingZoom(f: Finding): [number, number] {
  const pad = Math.max(60_000, (f.to_ms - f.from_ms) / 4)
  return [f.from_ms - pad, f.to_ms + pad]
}

// ---- Periodic error --------------------------------------------------------------------------------------------------------------

/** Where a period sits across the periodogram (0 at the shortest, 1 at the longest): the axis is the logarithm of the period. */
export function periodX(period: number, pmin: number, pmax: number): number {
  if (!(pmax > pmin) || !(pmin > 0)) return 0
  return Math.min(1, Math.max(0, Math.log(period / pmin) / Math.log(pmax / pmin)))
}
const PERIOD_TICKS = [30, 60, 120, 300, 600, 1200, 1800, 3600, 7200, 14400]
/** The round periods (seconds) inside the range that label the axis: at most `want`, thinned from the short end. */
export function periodTicks(pmin: number, pmax: number, want = 8): number[] {
  const all = PERIOD_TICKS.filter((p) => p >= pmin * 0.999 && p <= pmax * 1.001)
  while (all.length > want) all.splice(1, 1)
  return all
}
/** A period as a number and the unit word's key: seconds under 90 s, else minutes with one decimal when it is not a whole number. */
export function periodParts(seconds: number): { unit: 's' | 'min'; value: string } {
  if (seconds < 90) return { unit: 's', value: String(Math.round(seconds)) }
  const m = seconds / 60
  return { unit: 'min', value: Number.isInteger(Math.round(m * 10) / 10) ? String(Math.round(m)) : (Math.round(m * 10) / 10).toString() }
}
/** The top of the periodogram's vertical axis (the shown unit): the largest amplitude with a tenth of room. */
export function ampTop(curve: [number, number][], peaks: { amp_px: number }[], scale: number): number {
  const top = Math.max(0, ...curve.map((c) => c[1]), ...peaks.map((p) => p.amp_px)) * scale
  return top > 0 ? top * 1.25 : 1
}
/** The periodogram's line as points in 0 to 1 of its box (x by `periodX`, y amplitude over `top`, both in the shown unit). */
export function curvePoints(curve: [number, number][], pmin: number, pmax: number, top: number, scale: number): [number, number][] {
  return curve.map(([p, a]) => [periodX(p, pmin, pmax), Math.min(1, (a * scale) / top)])
}
/** The half-height of the RA plot: a round number over the largest value, in the shown unit (nothing is clipped: the plot shows what the mount did). */
export const raLimit = (cols: PCol[], scale: number): number => niceLimit(Math.max(1e-6, ...cols.flatMap((c) => [Math.abs(c.min), Math.abs(c.max)])) * scale)

/** A period the person typed, in minutes (a comma may be the decimal mark), as seconds; null when it is not a number from 0.5 to 1440 minutes. */
export function parseMinutes(text: string): number | null {
  const v = Number(text.trim().replace(',', '.'))
  return Number.isFinite(v) && v >= 0.5 && v <= 1440 ? Math.round(v * 60 * 100) / 100 : null
}
const WORM = 'skyctl.guidelog.worm.'
type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
/** The period marked for a mount, in this browser (seconds), or null. The mount is the log's name for it. */
export function readWorm(mount: string | null, store: Store = localStorage): number | null {
  try { const v = Number(store.getItem(WORM + (mount ?? ''))); return Number.isFinite(v) && v > 0 ? v : null } catch { return null }
}
export function writeWorm(mount: string | null, seconds: number | null, store: Store = localStorage): void {
  try { if (seconds == null) store.removeItem(WORM + (mount ?? '')); else store.setItem(WORM + (mount ?? ''), String(seconds)) } catch { /* private mode: the mark lasts until the page is left */ }
}
