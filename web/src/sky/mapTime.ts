import { useSyncExternalStore } from 'react'

/**
 * The sky map's own time as an offset in seconds from the box's clock (0 is now). ONE store: the map's strip and slider set it, and what describes the
 * sky at that time (the object card's "where to look", the strip's handle) reads it. It is never the mount's time and never the box's clock.
 */
let offset = 0
const listeners = new Set<() => void>()
export function setMapOffset(seconds: number) {
  const v = Number.isFinite(seconds) ? seconds : 0
  if (v === offset) return
  offset = v
  listeners.forEach((f) => f())
}
export const mapOffset = () => offset
export function useMapOffset(): number {
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => offset)
}
