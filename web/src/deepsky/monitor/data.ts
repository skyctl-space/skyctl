import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import type { JournalEvent } from '../../journal'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { useCheck, usePlans, startPlans } from '../plan/api'
import { activeRun } from '../plan/run'

/** What the box is at: a run of any kind is on (the camera is its own). */
export const runningNow = (status: Status | null) => !!status && (status.capture.state !== 'idle' || status.filter_plan?.phase === 'running' || !!activeRun(status))

/** The box's clock (seconds), ticking; a phone or a tablet with a wrong clock reads the same. */
export function useBoxNow(status: Status | null): number {
  const [now, setNow] = useState(() => Date.now() / 1000)
  useEffect(() => { const h = setInterval(() => setNow(Date.now() / 1000), 15_000); return () => clearInterval(h) }, [])
  return status?.server_time_unix_ms ? status.server_time_unix_ms / 1000 : now
}

/** The plan's model night (the same answer the Night and the Plan tab draw). */
export function useNightPlan(c: PanelCtx) {
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const plans = usePlans()
  useEffect(() => { startPlans() }, [])
  const check = useCheck(recording)
  return { doc: plans.doc, check, recording }
}

/** The filter a name stands for in the palette (the approved visual design): its letter and its colour; null for a name the palette does not know. */
export function filterTone(name: string | null | undefined): string | null {
  const n = (name ?? '').trim().toLowerCase().replace(/[^a-z0-9]/g, '')
  if (n === 'l' || n === 'lum' || n === 'luminance') return 'l'
  if (n === 'r' || n === 'red') return 'r'
  if (n === 'g' || n === 'green') return 'g'
  if (n === 'b' || n === 'blue') return 'b'
  if (n === 'ha' || n === 'halpha') return 'ha'
  if (n === 'o' || n === 'o3' || n === 'oiii') return 'o'
  if (n === 's' || n === 's2' || n === 'sii') return 's'
  return null
}

/** When each autofocus of the box ended (Unix seconds), read from the journal; read again when `again` changes. */
export function useAutofocusTimes(again: number | string): number[] {
  const [times, setTimes] = useState<number[]>([])
  useEffect(() => {
    let live = true
    api<{ head: number }>('GET', '/events?limit=1')
      .then((h) => api<{ events: JournalEvent[] }>('GET', `/events?since=${Math.max(0, h.head - 2000)}&limit=2000`))
      .then((r) => { if (live) setTimes(r.events.filter((e) => e.event === 'autofocus_end').map((e) => Date.parse(e.t) / 1000).filter(Number.isFinite)) })
      .catch(() => { /* no journal, no marks */ })
    return () => { live = false }
  }, [again])
  return times
}

/** Why the focuser does not move now, or null. */
export function focuserWhy(status: Status | null): string | null {
  if (!status?.focuser) return t('deepsky.focus_no_focuser')
  if (status.capture.state !== 'idle') return t('deepsky.why_recording')
  if (status.focuser.hand_control) return t('focuserpanel.the_focuser_is_being_turned')
  return null
}
