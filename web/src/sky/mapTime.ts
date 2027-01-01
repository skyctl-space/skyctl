import { useSyncExternalStore } from 'react'

/**
 * The sky map's own time as an offset in seconds from the box's clock (0 is now). ONE store: the map's strip and slider set it, and what describes the
 * sky at that time (the object card's "where to look", the strip's handle) reads it. It is never the mount's time and never the box's clock.
 */
let offset = 0
let label: string | null = null
const listeners = new Set<() => void>()
/** `why` is what put the map there (the event a person tapped in Coming up): the chip on the map says it and gives the way back; any other move clears it. */
export function setMapOffset(seconds: number, why: string | null = null) {
  const v = Number.isFinite(seconds) ? seconds : 0
  if (v === offset && why === label) return
  offset = v
  label = v === 0 ? null : why
  listeners.forEach((f) => f())
}
export function useMapLabel(): string | null {
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => label)
}
export const mapOffset = () => offset
export function useMapOffset(): number {
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => offset)
}
