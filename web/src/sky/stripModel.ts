/**
 * The sky strip (#1387), pure: the samples the server gives (`GET /api/sky/night` `samples`: the Sun, the Moon and a target's altitude every 10 minutes from the
 * date's local noon), the tones they make, the marks on them and what the keys do. No clock, no DOM: the unit tests play it with numbers.
 */
export interface Samples { start: number; step_s: number; sun: number[]; moon: number[]; target?: number[] }
export type Tone = 'day' | 'civil' | 'nautical' | 'astro' | 'dark'

/** The five tones of the sky by the Sun's altitude: up, civil twilight (to -6), nautical (to -12), astronomical (to -18), dark. */
export function toneOf(sunAlt: number): Tone {
  return sunAlt > -0.833 ? 'day' : sunAlt > -6 ? 'civil' : sunAlt > -12 ? 'nautical' : sunAlt > -18 ? 'astro' : 'dark'
}

/** Joins two consecutive samples (the second starting where the first ends or earlier): what the Sun profiles' midnight-to-midnight day is made of. */
export function joinSamples(a: Samples, b: Samples): Samples {
  const skip = Math.max(0, Math.round((a.start + a.sun.length * a.step_s - b.start) / a.step_s))
  return { start: a.start, step_s: a.step_s, sun: [...a.sun, ...b.sun.slice(skip)], moon: [...a.moon, ...b.moon.slice(skip)], target: a.target && b.target ? [...a.target, ...b.target.slice(skip)] : undefined }
}

const at = (s: Samples, i: number) => s.start + i * s.step_s
/** The altitude at an instant, by straight lines between the samples. */
export function altAt(s: Samples, series: number[], t: number): number | null {
  const f = (t - s.start) / s.step_s
  if (f < 0 || f > series.length - 1) return null
  const i = Math.floor(f), j = Math.min(i + 1, series.length - 1)
  return series[i] + (series[j] - series[i]) * (f - i)
}

/** The runs of equal tone across the axis `[a, b]`, as percentages of it. */
export function toneBands(s: Samples, a: number, b: number): { tone: Tone; from: number; to: number }[] {
  const pct = (t: number) => Math.min(Math.max(((t - a) / (b - a)) * 100, 0), 100)
  const out: { tone: Tone; from: number; to: number }[] = []
  for (let i = 0; i < s.sun.length; i++) {
    // sample i stands for the half step either side of its instant
    const from = pct(at(s, i) - s.step_s / 2), to = pct(at(s, i) + s.step_s / 2)
    if (to <= from) continue
    const tone = toneOf(s.sun[i])
    const last = out[out.length - 1]
    if (last && last.tone === tone) last.to = to
    else out.push({ tone, from: last ? last.to : from, to })
  }
  if (out.length) { out[0].from = 0; out[out.length - 1].to = 100 }
  return out
}

/** A CSS gradient of the tones: one hard-edged band per run of equal tone. */
export function toneGradient(s: Samples, a: number, b: number, colour: (t: Tone) => string): string {
  const bands = toneBands(s, a, b)
  if (!bands.length) return colour('day')
  return `linear-gradient(90deg, ${bands.map((x) => `${colour(x.tone)} ${x.from.toFixed(2)}% ${x.to.toFixed(2)}%`).join(', ')})`
}

export interface Mark { kind: 'sunset' | 'sunrise' | 'dark_start' | 'dark_end' | 'moonrise' | 'moonset' | 'highest'; t: number }
/** The instants a series crosses a level (linear between samples), with the direction. */
function crossings(s: Samples, series: number[], level: number): { t: number; rising: boolean }[] {
  const out: { t: number; rising: boolean }[] = []
  for (let i = 0; i + 1 < series.length; i++) {
    const p = series[i] - level, q = series[i + 1] - level
    if ((p < 0) !== (q < 0) && p !== q) out.push({ t: at(s, i) + (-p / (q - p)) * s.step_s, rising: q > p })
  }
  return out
}

/** The dots on the strip: the Sun's set and rise, where the dark starts and ends, the Moon's rise and set, and (with a target) its highest point. */
export function marks(s: Samples, a: number, b: number): Mark[] {
  const m: Mark[] = []
  for (const c of crossings(s, s.sun, 0)) m.push({ kind: c.rising ? 'sunrise' : 'sunset', t: c.t })
  for (const c of crossings(s, s.sun, -18)) m.push({ kind: c.rising ? 'dark_end' : 'dark_start', t: c.t })
  for (const c of crossings(s, s.moon, 0)) m.push({ kind: c.rising ? 'moonrise' : 'moonset', t: c.t })
  if (s.target?.length) {
    let best = 0
    s.target.forEach((v, i) => { if (v > s.target![best]) best = i })
    if (s.target[best] > 0) m.push({ kind: 'highest', t: at(s, best) })
  }
  return m.filter((x) => x.t >= a && x.t <= b).sort((p, q) => p.t - q.t)
}

/** The line of an altitude series as SVG path data in a box `w` by `h`: only where the body is above the horizon, and the scale runs from -5 to 90 degrees. */
export function linePath(s: Samples, series: number[], a: number, b: number, w: number, h: number): string {
  let d = '', pen = false
  series.forEach((v, i) => {
    const t = at(s, i)
    if (t < a || t > b || v < 0) { pen = false; return }
    const x = ((t - a) / (b - a)) * w, y = h - (Math.min(v, 90) / 90) * (h - 4) - 2
    d += `${pen ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}`
    pen = true
  })
  return d
}

export interface Axis { a: number; b: number; night: number }
/** What a key does to the time `t` (Unix seconds): arrows 10 minutes (an hour with Shift), Home and End the ends of the axis (dusk and dawn), Page Up and Page Down a night. */
export function keyTime(key: string, shift: boolean, t: number, ax: Axis): number | null {
  const clamp = (x: number) => Math.min(Math.max(x, ax.a), ax.b)
  switch (key) {
    case 'ArrowRight': case 'ArrowUp': return clamp(t + (shift ? 3600 : 600))
    case 'ArrowLeft': case 'ArrowDown': return clamp(t - (shift ? 3600 : 600))
    case 'Home': return ax.a
    case 'End': return ax.b
    case 'PageUp': return t + ax.night
    case 'PageDown': return t - ax.night
    default: return null
  }
}

/** A position (0 to 1) of a time on the axis, clamped. */
export const place = (t: number, ax: Axis) => Math.min(Math.max((t - ax.a) / (ax.b - ax.a), 0), 1)
