import { useEffect, useState } from 'react'

/**
 * Star density of the sky map (Settings > Sky). The component's limiting magnitude follows the field of view (skyview `auto_mag_limit`: bright stars when the
 * field is wide, more as it narrows); this is the person's shift of that curve in whole magnitudes: Fewer -1, Standard 0, More +1. A device setting,
 * kept like the slow-mode switch.
 */
export type StarDensity = 'fewer' | 'standard' | 'more'
const KEY = 'rf-sky-star-density'
const EVENT = 'skyctl-star-density'
export const DENSITY_OFFSET: Record<StarDensity, number> = { fewer: -1, standard: 0, more: 1 }

export function readStarDensity(): StarDensity {
  try { const v = localStorage.getItem(KEY); return v === 'fewer' || v === 'more' ? v : 'standard' } catch { return 'standard' }
}
export function writeStarDensity(v: StarDensity) {
  try { if (v === 'standard') localStorage.removeItem(KEY); else localStorage.setItem(KEY, v) } catch { /* kept for this visit only */ }
  window.dispatchEvent(new Event(EVENT))
}

/** The magnitude shift to hand the map (`star_offset`), following the setting live. */
export function useStarOffset(): number {
  const [d, setD] = useState<StarDensity>(readStarDensity)
  useEffect(() => {
    const on = () => setD(readStarDensity())
    window.addEventListener(EVENT, on)
    window.addEventListener('storage', on)
    return () => { window.removeEventListener(EVENT, on); window.removeEventListener('storage', on) }
  }, [])
  return DENSITY_OFFSET[d]
}
