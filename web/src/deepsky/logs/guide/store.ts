import { useSyncExternalStore } from 'react'
import { goTo } from '../../../shell/route'
import type { Target } from './model'

// What the last entry asked for (a tap on the Guiding lane is handled inside Logs; the Monitor card's link and an event's button come from elsewhere and
// land here). Logs reads it once, resolves it against the box's guide logs and clears it.
let want: Target | null = null
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((f) => f())
/** Open the guide analysis: in Logs, on the stretch `target` names. */
export const openGuideLog = (target: Target) => { want = target; emit(); goTo('#/logs') }
export const takeGuideLog = (): Target | null => { const w = want; if (w) { want = null; emit() } return w }
export const useGuideLogWanted = () => useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => want)
