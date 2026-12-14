import { useEffect, useState } from 'react'
import { api, reportError } from './api'
import { t } from './i18n'

/**
 * Video or Still. Video is the live view as it always was: short exposures, many pictures a second. Still is for finding stars (plate solving,
 * framing a dim object): the camera rests until Expose, one long exposure, stretched so faint things show. It is kept in this browser, and the server has ONE mode
 * (`PUT /api/camera/manual-exposure`): a page sends its mode when it loads (or the camera is opened) and when the user presses Video or Still, and
 * otherwise follows the server, so two pages in different modes settle on one instead of taking turns (issue #358).
 *
 * Each mode has its own exposure and stretch, **remembered per camera** (an ASI533 and a Player One do not share them): switching puts back what that
 * camera used last time in that mode, and every change made while in a mode is remembered for it.
 */
export type ExposureMode = 'video' | 'long'
export interface ModeSetting { exposureUs: number; stretch: boolean }
type Memory = Record<string, Partial<Record<ExposureMode, ModeSetting>>>

const KEY = 'rf.exposureMode'
const MEM = 'rf.exposureMemory'
let mode: ExposureMode = (localStorage.getItem(KEY) as ExposureMode) === 'long' ? 'long' : 'video'
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((l) => l())

/** What a camera's modes first start with: a still is a long exposure, stretched; video leaves the camera as it is. */
const FIRST_STILL: ModeSetting = { exposureUs: 10_000_000, stretch: true }

function load(): Memory { try { return JSON.parse(localStorage.getItem(MEM) ?? '{}') as Memory } catch { return {} } }
export const cameraKey = (c: { driver: string; id: string } | null | undefined) => (c ? `${c.driver}:${c.id}` : null)
export const remembered = (cam: string, m: ExposureMode): ModeSetting | null => load()[cam]?.[m] ?? null
export function remember(cam: string, m: ExposureMode, s: ModeSetting) {
  const all = load()
  const cur = all[cam]?.[m]
  if (cur && cur.exposureUs === s.exposureUs && cur.stretch === s.stretch) return
  all[cam] = { ...all[cam], [m]: s }
  localStorage.setItem(MEM, JSON.stringify(all))
}
/** What to put back when `m` starts on this camera: what it used last time in that mode, else the first-time setting (None: leave the camera as it is). */
export const settingFor = (cam: string, m: ExposureMode): ModeSetting | null => remembered(cam, m) ?? (m === 'long' ? FIRST_STILL : null)

/** Puts a mode's exposure and stretch on the camera (only what differs from what the screen shows now, or everything when forced: the screen may lag). */
export function applySetting(s: ModeSetting, now: { exposureUs: number; stretch: boolean }, force = false) {
  if (force || Math.abs(s.exposureUs - now.exposureUs) > 0.5) api('PUT', '/camera/control', { id: 'exposure_us', value: s.exposureUs }).catch((e) => reportError(e, t('exposuremode.setting_the_exposure')))
  if (force || s.stretch !== now.stretch) api('PUT', '/preview', { stretch: s.stretch }).catch((e) => reportError(e, t('exposuremode.changing_auto_stretch')))
}

/** The server's mode, taken over by this page (another page changed it): no exposure is put back here and nothing is sent. */
export function adoptMode(m: ExposureMode) {
  if (mode === m) return
  mode = m
  localStorage.setItem(KEY, m)
  emit()
}

export function useExposureMode(): [ExposureMode, (m: ExposureMode, now?: { exposureUs: number; stretch: boolean }, camera?: string | null) => void] {
  const [, force] = useState(0)
  useEffect(() => { const l = () => force((n) => n + 1); listeners.add(l); return () => { listeners.delete(l) } }, [])
  /** Switches the mode: what the camera had in the mode being left is remembered, and the new mode's own exposure and stretch are put back. */
  const set = (m: ExposureMode, now?: { exposureUs: number; stretch: boolean }, camera?: string | null) => {
    const was = mode
    mode = m
    localStorage.setItem(KEY, m)
    emit()
    if (was === m || !now || !camera) return
    remember(camera, was, now)
    const next = settingFor(camera, m)
    if (next) applySetting(next, now, true)
  }
  return [mode, set]
}
