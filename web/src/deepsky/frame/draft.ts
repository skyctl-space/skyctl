import { useSyncExternalStore } from 'react'
import type { MosaicChoice, PlanTargetDoc } from '../plan/api'

/** The framing being drafted on the Frame screen (one object at a time), shared by the picture and its card: nothing is written until *Use this framing*. */
export interface Framed { angle: number | null; east: number; north: number; mosaic: MosaicChoice | null }
export interface Draft extends Framed { id: string }

let draft: Draft | null = null
const subs = new Set<() => void>()
export function setDraft(d: Draft | null): void { draft = d; subs.forEach((f) => f()) }
const sub = (f: () => void) => { subs.add(f); return () => { subs.delete(f) } }
export const useDraft = () => useSyncExternalStore(sub, () => draft)

/** The panel chosen on the picture (`col,row`), for the popover and *Go there now*. */
let cell: string | null = null
const cellSubs = new Set<() => void>()
export function chooseCell(c: string | null): void { cell = c; cellSubs.forEach((f) => f()) }
export const useCell = () => useSyncExternalStore((f) => { cellSubs.add(f); return () => { cellSubs.delete(f) } }, () => cell)

/** The grid the plan has, as the card's choice. */
function choiceOf(x: PlanTargetDoc | null): MosaicChoice | null {
  const m = x?.framing?.mosaic
  return m ? { columns: m.columns, rows: m.rows, overlap: m.overlap_pct ?? 15, order: m.order ?? 'west_first', off: (m.panels ?? []).filter((p) => p.enabled === false).map((p) => `${p.col},${p.row}`).sort() } : null
}
export const plannedOf = (x: PlanTargetDoc | null): Framed => ({ angle: x?.framing?.angle_deg ?? null, east: x?.framing?.offset_east_arcmin ?? 0, north: x?.framing?.offset_north_arcmin ?? 0, mosaic: choiceOf(x) })
export const normAngle = (v: number) => (((Math.round(v * 10) / 10) % 360) + 360) % 360
export const round1 = (v: number) => Math.round(v * 10) / 10
export const sameFraming = (a: Framed, b: Framed) => a.angle === b.angle && a.east === b.east && a.north === b.north && JSON.stringify(a.mosaic) === JSON.stringify(b.mosaic)
