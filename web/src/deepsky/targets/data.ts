import { useEffect, useState } from 'react'
import { objectCard, tonightRoute, type ObjectAnswer, type Problem, type TonightRow } from '../../sky/skyApi'

/**
 * What the Targets list reads (planning mockups, `02-targets-list`): the box's ranked objects for tonight, and each one's own card (its altitude through the night).
 * Cards are asked one after the other (the box's sky pool is small) and kept for the page's life per night.
 */
const cards = new Map<string, ObjectAnswer>()
const wait = (ms: number) => new Promise((ok) => window.setTimeout(ok, ms))

export function useCards(ids: string[], night: string): Map<string, ObjectAnswer> {
  const [, setN] = useState(0)
  const key = `${night}|${ids.join('|')}`
  useEffect(() => {
    const ctl = new AbortController()
    void (async () => {
      for (const id of ids) {
        if (ctl.signal.aborted) return
        if (cards.has(`${night}|${id}`)) continue
        for (let tries = 0; tries < 4; tries++) {
          const r = await objectCard(id, ctl.signal)
          if (ctl.signal.aborted) return
          if (r.ok) { cards.set(`${night}|${id}`, r.value); setN((n) => n + 1); break }
          if (r.problem.kind !== 'busy') break
          await wait(r.problem.retryS * 1000)
        }
      }
    })()
    return () => ctl.abort()
  }, [key]) // eslint-disable-line react-hooks/exhaustive-deps
  const out = new Map<string, ObjectAnswer>()
  for (const id of ids) { const c = cards.get(`${night}|${id}`); if (c) out.set(id, c) }
  return out
}

export type Ranked = { s: 'loading' } | { s: 'ok'; rows: TonightRow[]; nosite: boolean; sky: { level: string; sqm: number | null } | null } | { s: 'problem'; p: Problem }
export function useRanked(): [Ranked, () => void] {
  const [ranked, setRanked] = useState<Ranked>({ s: 'loading' })
  const [again, setAgain] = useState(0)
  useEffect(() => {
    const ctl = new AbortController()
    void tonightRoute(ctl.signal).then((r) => {
      if (ctl.signal.aborted) return
      if (r.ok) setRanked({ s: 'ok', rows: r.value.objects, nosite: !r.value.site, sky: r.value.params?.sky ?? null })
      else if (r.problem.kind !== 'aborted') setRanked({ s: 'problem', p: r.problem })
    })
    return () => ctl.abort()
  }, [again])
  return [ranked, () => setAgain((n) => n + 1)]
}

export interface Span { a: number; b: number }
/** Where the altitude curve is at or above `min`, as spans (the crossings by straight line between the box's points). */
export function spansAbove(points: [number, number, number?][] | undefined, floor: number, max = 90): Span[] {
  // judged on the margin: over the lowest altitude and the custom horizon (the point's third number), under the maximum
  const curve: [number, number][] | undefined = points?.map(([t, a, h]) => [t, Math.min(a - Math.max(floor, h ?? floor), max - a)])
  const min = 0
  const out: Span[] = []
  if (!curve || curve.length < 2) return out
  let from: number | null = curve[0][1] >= min ? curve[0][0] : null
  for (let i = 1; i < curve.length; i++) {
    const [t0, a0] = curve[i - 1], [t1, a1] = curve[i]
    if ((a0 >= min) === (a1 >= min)) continue
    const x = t0 + ((min - a0) / (a1 - a0)) * (t1 - t0)
    if (a1 >= min) from = x
    else { out.push({ a: from ?? t0, b: x }); from = null }
  }
  if (from != null) out.push({ a: from, b: curve[curve.length - 1][0] })
  return out
}

export const overlap = (x: Span[], y: Span[]): Span[] => x.flatMap((p) => y.map((q) => ({ a: Math.max(p.a, q.a), b: Math.min(p.b, q.b) }))).filter((s) => s.b > s.a)

/** The dark time no target of the plan takes: the gaps of `dark` once the `taken` spans are cut out (under 10 minutes is not free time). */
export function freeOf(dark: Span[], taken: Span[]): Span[] {
  let free = dark.slice()
  for (const t of taken) free = free.flatMap((f) => (t.b <= f.a || t.a >= f.b ? [f] : [{ a: f.a, b: t.a }, { a: t.b, b: f.b }].filter((s) => s.b > s.a)))
  return free.filter((s) => s.b - s.a >= 600)
}

/** The longest stretch the spans share, or null. */
export const longest = (x: Span[]): Span | null => x.reduce<Span | null>((best, s) => (!best || s.b - s.a > best.b - best.a ? s : best), null)
