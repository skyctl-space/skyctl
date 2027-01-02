import { useEffect, useSyncExternalStore } from 'react'
import { api } from '../api'
import { t } from '../i18n'

/**
 * The site's sky darkness (#1391, `GET`/`PUT /api/sky/darkness`): box-level, with the site (ADR 0056). ONE store: Settings and the first-time setup write it, the
 * Site section's summary reads it, and Targets says which sky it ranked for from the ranking's own `params.sky` (so a managed computer says its own).
 */
export type Level = 'unknown' | 'city' | 'suburb' | 'rural' | 'dark'
export const LEVELS: Level[] = ['unknown', 'city', 'suburb', 'rural', 'dark']
export interface Darkness { level: Level; sqm: number | null; sky_mag_arcsec2?: number | null; set?: boolean; sqm_range?: [number, number] }
interface State { loaded: boolean; d: Darkness }
let state: State = { loaded: false, d: { level: 'unknown', sqm: null } }
const listeners = new Set<() => void>()
const set = (s: State) => { state = s; listeners.forEach((f) => f()) }
let reading: Promise<void> | null = null

export function readDarkness(): Promise<void> {
  reading ??= api<Darkness>('GET', '/sky/darkness').then((d) => set({ loaded: true, d })).catch(() => set({ ...state, loaded: true })).finally(() => { reading = null })
  return reading
}
export async function saveDarkness(level: Level, sqm: number | null): Promise<void> {
  const d = await api<Darkness>('PUT', '/sky/darkness', { level, sqm })
  set({ loaded: true, d })
}
export function useDarkness(): State {
  useEffect(() => { void readDarkness() }, [])
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => state)
}
/** For a line of text outside React (the section's summary): the sky word when it is set, read on the first ask. */
export function darknessSummary(): string | null {
  if (!state.loaded) void readDarkness()
  return skyName(state.d)
}

/** The sky in words for a sentence: "suburb", or "SQM 20.4" for a meter's reading; null when it is not set. */
export function skyName(d: { level: string; sqm?: number | null } | null | undefined): string | null {
  if (!d) return null
  if (d.sqm != null) return t('sky.darkness.sqm_word', { sqm: String(d.sqm) })
  return d.level === 'city' || d.level === 'suburb' || d.level === 'rural' || d.level === 'dark' ? t(`sky.darkness.word.${d.level}`) : null
}
