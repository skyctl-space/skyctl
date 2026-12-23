import { useSyncExternalStore } from 'react'

/** A link to the sky map opened on a phone, which has none: the status page says where it is, and the shell shows that page. */
let links = 0
const listeners = new Set<() => void>()
export function noteMapLink(): void { links++; listeners.forEach((f) => f()) }
/** How many such links this page has had (0: none). */
export const useMapLinks = (): number => useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => links)
