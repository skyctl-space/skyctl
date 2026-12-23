// *+ Add to the night* on Night goes to Targets; Targets then shows the way back in its toolbar.
import { useSyncExternalStore } from 'react'

let adding = false
const listeners = new Set<() => void>()
const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f) } }
export function setAdding(v: boolean): void { if (adding !== v) { adding = v; listeners.forEach((f) => f()) } }
export const useAdding = (): boolean => useSyncExternalStore(subscribe, () => adding)
