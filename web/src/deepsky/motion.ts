import type { Status } from '../api'

/**
 * Something moves, or could: the mount slews, parks, runs a Go to, or tracks. Only then is Stop motion the loud red button; at rest it stays one tap away but has the weight of any
 * other button (L5, owner's review 2026-12-21). It is never greyed and never asks: the class is the only thing that changes.
 */
export const motionNow = (s: Status | null | undefined): boolean => {
  const m = s?.mount
  return !!m && (!!m.slewing || !!s?.goto || m.park === 'parking' || !!m.tracking)
}
