/** How good a calibration looks: the angle between the two axes (RA and Dec are perpendicular on the sky, so near 90 on the picture) and the ratio of the
 *  two axis speeds (the same guide rate on both axes: about 1). The engine refuses outside 65 to 115 degrees (crates/tracking/src/guiding.rs). */
export type CalTone = 'ok' | 'warn' | 'bad'
export interface CalQuality { apart: number; ratio: number | null; tone: CalTone; angleTone: CalTone; speedsUneven: boolean }
type Cal = { primary_dir: { x: number; y: number }; secondary_dir: { x: number; y: number }; rate?: number[] }

/** The angle between the two directions, folded to 0..180 degrees. */
export const axesApart = (c: Cal): number => {
  const dot = c.primary_dir.x * c.secondary_dir.x + c.primary_dir.y * c.secondary_dir.y
  const n = Math.hypot(c.primary_dir.x, c.primary_dir.y) * Math.hypot(c.secondary_dir.x, c.secondary_dir.y) || 1
  return (Math.acos(Math.max(-1, Math.min(1, dot / n))) * 180) / Math.PI
}

export function calQuality(c: Cal): CalQuality {
  const apart = axesApart(c)
  const off = Math.abs(90 - apart)
  const angleTone: CalTone = off <= 10 ? 'ok' : off <= 25 ? 'warn' : 'bad'
  const [a, b] = c.rate ?? []
  const ratio = a > 0 && b > 0 ? Math.max(a, b) / Math.min(a, b) : null
  // the axis speeds should be about equal: poorer from 1.3 times apart (81 against 42 px/s is 1.9), untrustworthy from 2.5
  const speedTone: CalTone = ratio == null || ratio <= 1.3 ? 'ok' : ratio <= 2.5 ? 'warn' : 'bad'
  const tone: CalTone = angleTone === 'bad' || speedTone === 'bad' ? 'bad' : angleTone === 'warn' || speedTone === 'warn' ? 'warn' : 'ok'
  return { apart, ratio, tone, angleTone, speedsUneven: speedTone !== 'ok' }
}
