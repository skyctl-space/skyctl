import { useEffect, useState } from 'react'
import { api } from '../../../api'
import type { Analysis, GLog, Ref } from './model'

/** How often a stretch that is still being written is read again (the page shown only). */
export const LIVE_EVERY_S = 5
export const COLUMNS = 800

export interface Query extends Ref { from: number | null; to: number | null; settling: 'exclude' | 'include' }
export const pathOf = (q: Query): string => {
  const p = new URLSearchParams({ file: q.file, stretch: q.id, view: 'time', settling: q.settling, columns: String(COLUMNS) })
  if (q.from != null) p.set('from', String(Math.round(q.from)))
  if (q.to != null) p.set('to', String(Math.round(q.to)))
  return `/guide/log/analysis?${p}`
}

/** The analysis of a range of one stretch; read again every few seconds while the stretch is open (the old answer stays on screen until the new one is there). */
export function useAnalysis(q: Query | null): { data: Analysis | null; err: string | null } {
  const [data, setData] = useState<Analysis | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const path = q ? pathOf(q) : null
  const stretchId = q?.id
  useEffect(() => {
    if (!path) { setData(null); return }
    let alive = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const load = () => api<Analysis>('GET', path)
      .then((r) => {
        if (!alive) return
        setData(r); setErr(null)
        if (r.stretches.find((s) => s.id === stretchId)?.open) timer = setTimeout(poll, LIVE_EVERY_S * 1000)
      })
      .catch((e: Error) => { if (alive) setErr(e.message) })
    // politely: while the page is hidden nothing is asked; it waits and looks again
    const poll = () => { if (!alive) return; if (document.hidden) timer = setTimeout(poll, LIVE_EVERY_S * 1000); else void load() }
    void load()
    return () => { alive = false; if (timer) clearTimeout(timer) }
  }, [path, stretchId])
  return { data, err }
}

/** The box's guide logs, with their stretches: read when asked (an entry), and again while the Logs screen is shown. */
export const fetchGuideLogs = (): Promise<GLog[]> => api<{ logs: GLog[] }>('GET', '/guide/logs').then((r) => r.logs)
