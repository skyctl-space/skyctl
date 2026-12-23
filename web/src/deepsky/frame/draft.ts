import { useSyncExternalStore } from 'react'
import type { PlanTargetDoc } from '../plan/api'

/** The framing being drafted on the Frame screen (one object at a time), shared by the picture and its card: nothing is written until *Use this framing*. */
export interface Framed { angle: number | null; east: number; north: number }
export interface Draft extends Framed { id: string }

let draft: Draft | null = null
const subs = new Set<() => void>()
export function setDraft(d: Draft | null): void { draft = d; subs.forEach((f) => f()) }
const sub = (f: () => void) => { subs.add(f); return () => { subs.delete(f) } }
export const useDraft = () => useSyncExternalStore(sub, () => draft)

export const plannedOf = (x: PlanTargetDoc | null): Framed => ({ angle: x?.framing?.angle_deg ?? null, east: x?.framing?.offset_east_arcmin ?? 0, north: x?.framing?.offset_north_arcmin ?? 0 })
export const normAngle = (v: number) => (((Math.round(v * 10) / 10) % 360) + 360) % 360
export const round1 = (v: number) => Math.round(v * 10) / 10
export const sameFraming = (a: Framed, b: Framed) => a.angle === b.angle && a.east === b.east && a.north === b.north
