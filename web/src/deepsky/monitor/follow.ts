import { useEffect, useRef, useState } from 'react'
import type { PanelCtx } from '../../shell/types'
import { exposureOf } from '../capture/store'

/** The sequence's own clock: seconds into the exposure of the frame being taken (it starts again when a frame is finished), null when no sequence runs. */
export function useFollow(status: PanelCtx['status']): { frame: number; total: number | null; into: number; each: number; paused: boolean } | null {
  const cap = status?.capture
  const exp = exposureOf(status)
  const running = !!cap && cap.state === 'sequence'
  const done = cap?.done ?? 0
  const since = useRef(Date.now())
  const at = useRef(-1)
  const [, tick] = useState(0)
  if (running && at.current !== done) { at.current = done; since.current = Date.now() }
  if (!running) at.current = -1
  const paused = !!cap?.paused
  useEffect(() => { if (!running || paused) return; const i = setInterval(() => tick((n) => n + 1), 250); return () => clearInterval(i) }, [running, paused])
  if (!running || !exp) return null
  const each = exp.value / 1e6
  return { frame: done + 1, total: cap.total, into: Math.min(each, (Date.now() - since.current) / 1000), each, paused }
}
