import { useSyncExternalStore } from 'react'
import { goTo } from '../../shell/route'

// Whether the Guiding Assistant's sheet is open. It is opened from the Guiding card's menu and from the guide camera's Inspector, and lies over Monitor.
let open = false
const listeners = new Set<() => void>()
const set = (v: boolean) => { if (open !== v) { open = v; listeners.forEach((f) => f()) } }
// opening it pauses a run once; looking at another workspace and coming back does not pause again after the person has resumed
let mayPause = false
export const openAssistant = () => { if (!open) mayPause = true; set(true); goTo('#/monitor') }
/** True once for each opening. */
export const takePause = () => { const v = mayPause; mayPause = false; return v }
export const closeAssistant = () => set(false)
export const useAssistantOpen = () => useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => open)
