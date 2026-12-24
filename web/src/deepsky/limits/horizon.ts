import { useEffect, useSyncExternalStore } from 'react'
import { api } from '../../api'
import { t } from '../../i18n'

/**
 * The box's custom horizon (`GET`/`PUT /api/horizon`): the lowest altitude per azimuth, straight lines between points, through north. ONE store: Settings draws and
 * edits it, Targets and Night only say its effect. The box judges; what is worked out here (where a target stands) is for drawing and naming.
 */
export interface Point { az_deg: number; alt_deg: number; name?: string | null }
export const MAX_POINTS = 72
export const MAX_NAME = 24

interface State { loaded: boolean; points: Point[] }
let state: State = { loaded: false, points: [] }
const listeners = new Set<() => void>()
const set = (s: State) => { state = s; listeners.forEach((f) => f()) }
let reading: Promise<void> | null = null

export function readHorizon(): Promise<void> {
  reading ??= api<{ points: Point[] }>('GET', '/horizon').then((r) => set({ loaded: true, points: r.points ?? [] })).catch(() => set({ ...state, loaded: true })).finally(() => { reading = null })
  return reading
}

/** For a line of text outside React: whether a horizon is drawn (read on the first ask). */
export function horizonDrawn(): boolean {
  if (!state.loaded) void readHorizon()
  return state.points.length > 0
}

export function useHorizon(): State {
  useEffect(() => { void readHorizon() }, [])
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => state)
}

export async function saveHorizon(points: Point[]): Promise<void> {
  const r = await api<{ points: Point[] }>('PUT', '/horizon', { points })
  set({ loaded: true, points: r.points ?? [] })
}

export const sortPoints = (p: Point[]) => [...p].sort((a, b) => a.az_deg - b.az_deg)

/** The lowest altitude at an azimuth, as the box judges it; null without a horizon. `points` sorted by azimuth. */
export function altAt(points: Point[], az: number): number | null {
  if (points.length === 0) return null
  const x = ((az % 360) + 360) % 360
  let i = points.findIndex((p) => p.az_deg > x)
  if (i < 0) i = points.length
  const [a, b] = i === 0 || i === points.length ? [points[points.length - 1], points[0]] : [points[i - 1], points[i]]
  const span = (((b.az_deg - a.az_deg) % 360) + 360) % 360
  if (span === 0) return a.alt_deg
  return a.alt_deg + (b.alt_deg - a.alt_deg) * ((((x - a.az_deg) % 360) + 360) % 360) / span
}

const WAYS = ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw'] as const
/** "north-east": the way an azimuth looks. */
export const wayWord = (az: number) => t(`limits.way_${WAYS[Math.round((((az % 360) + 360) % 360) / 45) % 8]}`)

/** What stands at an azimuth: the nearest named point within 40 degrees ("roof"), or null. */
export function stretchName(points: Point[], az: number): string | null {
  let best: { d: number; name: string } | null = null
  for (const p of points) {
    if (!p.name) continue
    const d = Math.abs(((p.az_deg - az + 540) % 360) - 180)
    if (d <= 40 && (!best || d < best.d)) best = { d, name: p.name }
  }
  return best?.name ?? null
}
/** The stretch in a sentence: its own name, else "the horizon". */
export const stretchWord = (points: Point[], az: number) => stretchName(points, az) ?? t('limits.horizon_word')

const rad = Math.PI / 180
/** Altitude and azimuth (north 0, east 90) of a fixed place in the sky: good to a fraction of a degree, for drawing. */
export function altAz(raHours: number, decDeg: number, latDeg: number, lonDeg: number, unix: number): { alt: number; az: number } {
  const d = unix / 86400 + 2440587.5 - 2451545.0
  const lst = (280.46061837 + 360.98564736629 * d + lonDeg) % 360
  const h = (lst - raHours * 15) * rad, dec = decDeg * rad, lat = latDeg * rad
  const alt = Math.asin(Math.sin(dec) * Math.sin(lat) + Math.cos(dec) * Math.cos(lat) * Math.cos(h))
  const az = Math.atan2(-Math.cos(dec) * Math.sin(h), Math.sin(dec) * Math.cos(lat) - Math.cos(dec) * Math.sin(lat) * Math.cos(h))
  return { alt: alt / rad, az: (az / rad + 360) % 360 }
}
