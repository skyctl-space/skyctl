import { useSyncExternalStore } from 'react'
import type { Status } from '../../api'

/** *Stars grew* (approved 2026-12-23): the alert of the run that goes, and *Not now*, which silences it on this device until the next target or the next rise. */
export function grewOf(status: Status | null) {
  const run = status?.plan_run
  if (!run?.hfr_rise || ['done', 'ended', 'stopped', 'failed'].includes(run.state)) return null
  const key = `${run.run_id ?? ''}|${run.target_id ?? ''}`
  return { ...run.hfr_rise, key, run, silenced: silenced === key }
}

let silenced: string | null = null
const listeners = new Set<() => void>()
const tell = () => listeners.forEach((f) => f())
export function silenceGrew(key: string) { silenced = key; tell() }
/** A rise that ended is forgotten, so the next one is said again. */
export function forgetSilence(status: Status | null) {
  if (silenced !== null && status?.plan_run && !status.plan_run.hfr_rise) { silenced = null; tell() }
}
export const useSilenced = () => useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => silenced)
