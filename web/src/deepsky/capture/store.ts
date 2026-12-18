// The simple run the deep-sky screen starts by hand (one target, one filter, a number of frames), shared by the Target form that sets it up and the Run
// state that starts and stops it. Exposure and gain are not here: they are the camera's own controls.
import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import { useAction } from '../../components/ui'
import { useExposureMode } from '../../exposureMode'
import { t } from '../../i18n'
import { loadDeviceSettings, useDeviceSetting } from '../../shell/device'

/** A further filter of the run: taken after the first one (the Filter field and the Frames field above), each its own folder. `seconds` empty: the exposure as it is. */
export interface ExtraStep { filter: string; frames: number; seconds: number | null }
export interface RunPlan {
  name: string | null; frames: number; format: 'fits' | 'ser'; filter: string; extra: ExtraStep[]; rounds: number; endDawn: boolean; minAlt: number | null; then: 'none' | 'home' | 'park'
  /** The clock time the night ends, 'HH:MM' on the box's day (the next one that comes), or null. */
  endAt: string | null
  coolerOff: boolean
  /** The meridian flip of a night target: minutes past the meridian to flip at, or null for none. */
  flipMin: number | null
  /** Dither between frames: every how many frames, how far (arcseconds) and the settle (seconds), or null for none. */
  dither: { every: number; arcsec: number; settle: number } | null
}
const KEY = 'capture-plan'
const FIRST: RunPlan = { name: null, frames: 30, format: 'fits', filter: '', extra: [], rounds: 1, endDawn: false, minAlt: null, then: 'none', endAt: null, coolerOff: false, flipMin: null, dither: null }
void loadDeviceSettings([KEY])

/** The name of the object last looked at in the sky (its card remembers it), as a first name for the files. */
function lastObject(): string {
  try { const v = JSON.parse(localStorage.getItem('rf-sky-recents') ?? '[]'); return typeof v?.[0]?.name === 'string' ? v[0].name : '' } catch { return '' }
}

/** The last object looked at in the sky (id and name), for the actions that need the object itself and not a name for the files. */
export function lastObjectOf(): { id: string; name: string } | null {
  try { const v = JSON.parse(localStorage.getItem('rf-sky-recents') ?? '[]')?.[0]; return v && typeof v.id === 'string' && typeof v.name === 'string' ? { id: v.id, name: v.name } : null } catch { return null }
}

export function usePlan() {
  const [saved, setPlan] = useDeviceSetting<RunPlan>(KEY, FIRST)
  // a plan saved before the filter plan existed has neither field
  const plan: RunPlan = { ...FIRST, ...saved, extra: saved.extra ?? [], rounds: saved.rounds ?? 1, endDawn: saved.endDawn ?? false, minAlt: saved.minAlt ?? null, then: saved.then ?? 'none', endAt: saved.endAt ?? null, coolerOff: saved.coolerOff ?? false, flipMin: saved.flipMin ?? null, dither: saved.dither ?? null }
  const [recent, setRecent] = useState(lastObject)
  // the sky sheet writes the recent objects in this page: read them again when it closes (the hash changes)
  useEffect(() => {
    const f = () => setRecent(lastObject())
    window.addEventListener('popstate', f); window.addEventListener('hashchange', f)
    return () => { window.removeEventListener('popstate', f); window.removeEventListener('hashchange', f) }
  }, [])
  return { plan, recent, name: plan.name ?? recent, set: (p: Partial<RunPlan>) => setPlan({ ...plan, ...p }) }
}

/** The next moment the clock reads `hhmm` ('HH:MM', this device's time zone, which is the box's for a person at the telescope), as Unix seconds. */
export function nextClockTime(hhmm: string, now = new Date()): number {
  const [h, m] = hhmm.split(':').map(Number)
  const at = new Date(now)
  at.setHours(h || 0, m || 0, 0, 0)
  if (at.getTime() <= now.getTime()) at.setDate(at.getDate() + 1)
  return Math.round(at.getTime() / 1000)
}

export const exposureOf = (status: Status | null) => status?.camera?.controls.find((c) => c.id === 'exposure_us')

export const span = (seconds: number) => (seconds < 1 ? t('longexposure.seconds_ms', { seconds: Math.round(seconds * 1000) }) : seconds < 90 ? t('deepsky.span_s', { seconds: Math.round(seconds * 10) / 10 }) : t('deepsky.span_min', { minutes: Math.round(seconds / 6) / 10 }))

/** Why a run cannot start now, as text for the person; null when it can. */
function blocked(status: Status | null, still: boolean): string | null {
  if (!status?.camera) return t('deepsky.why_no_camera')
  if (status.capture.state !== 'idle' || status.filter_plan?.phase === 'running') return t('deepsky.why_recording')
  if (status.capture.paused) return t('deepsky.why_paused')
  if (status.guiding.state === 'calibrating') return t('deepsky.why_calibrating')
  if (!still) return t('deepsky.why_not_still')
  return null
}

/** Start of the run, with the reason when it cannot start. */
export function useStart(status: Status | null) {
  const { plan, name } = usePlan()
  const [mode] = useExposureMode()
  const { err, busy, run } = useAction()
  const still = mode === 'long' && !!status?.camera?.manual_exposure
  const nm = name.trim() || undefined
  // one filter: the sequence as it always was; several: the plan, which takes them in turn (the first is the Filter and Frames fields)
  // one filter and no limit: the sequence as it always was; several filters or a limit of the night: the plan, which takes them in turn (the first is the Filter and Frames fields)
  const night = plan.extra.length > 0 || plan.endDawn || plan.minAlt !== null || plan.then !== 'none' || plan.endAt !== null || plan.coolerOff || plan.flipMin !== null || plan.dither !== null
  const target = lastObjectOf()
  const start = () => run(() => !night
    ? api('POST', '/capture/sequence', { name: nm, frames: plan.frames, format: plan.format, filter: plan.filter || undefined })
    : api('POST', '/night/plan', { name: nm, format: plan.format, rounds: plan.rounds, steps: [{ filter: plan.filter || undefined, frames: plan.frames }, ...plan.extra.map((x) => ({ filter: x.filter || undefined, frames: x.frames, exposure_s: x.seconds ?? undefined }))], end_when_sun_above_deg: plan.endDawn ? -12 : undefined, end_when_below_deg: plan.minAlt ?? undefined, then: plan.then === 'none' ? undefined : plan.then, end_at_unix: plan.endAt ? nextClockTime(plan.endAt) : undefined, cooler_off: plan.coolerOff || undefined, object_id: plan.flipMin !== null ? target?.id : undefined, flip_after_min: plan.flipMin ?? undefined, allow_unsynced_clock: plan.flipMin !== null ? true : undefined, dither: plan.dither ? { every_frames: plan.dither.every, arcsec: plan.dither.arcsec, settle_s: plan.dither.settle } : undefined }))
  return { why: blocked(status, still), still, start, err, busy }
}
