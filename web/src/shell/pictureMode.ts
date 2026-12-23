import { useSyncExternalStore } from 'react'

/** Which view the Monitor's picture is in (*Follows the run* or *Focus assist*): the switch in the card's header sets it, and the column's cards follow it. */
let focus = false
const listeners = new Set<() => void>()
const subscribe = (l: () => void) => { listeners.add(l); return () => { listeners.delete(l) } }
export const pictureFocus = () => focus
export function setPictureFocus(v: boolean) { if (v === focus) return; focus = v; listeners.forEach((l) => l()) }
export const usePictureFocus = () => useSyncExternalStore(subscribe, pictureFocus, pictureFocus)
