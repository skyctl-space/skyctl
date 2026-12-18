// The simple run the deep-sky screen starts by hand (one target, one filter, a number of frames), shared by the Target form that sets it up and the Run
// state that starts and stops it. Exposure and gain are not here: they are the camera's own controls.
import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import { useAction } from '../../components/ui'
import { useExposureMode } from '../../exposureMode'
import { t } from '../../i18n'
import { loadDeviceSettings, useDeviceSetting } from '../../shell/device'

export interface RunPlan { name: string | null; frames: number; format: 'fits' | 'ser'; filter: string }
const KEY = 'capture-plan'
const FIRST: RunPlan = { name: null, frames: 30, format: 'fits', filter: '' }
void loadDeviceSettings([KEY])

/** The name of the object last looked at in the sky (its card remembers it), as a first name for the files. */
function lastObject(): string {
  try { const v = JSON.parse(localStorage.getItem('rf-sky-recents') ?? '[]'); return typeof v?.[0]?.name === 'string' ? v[0].name : '' } catch { return '' }
}

export function usePlan() {
  const [plan, setPlan] = useDeviceSetting<RunPlan>(KEY, FIRST)
  const [recent, setRecent] = useState(lastObject)
  // the sky sheet writes the recent objects in this page: read them again when it closes (the hash changes)
  useEffect(() => {
    const f = () => setRecent(lastObject())
    window.addEventListener('popstate', f); window.addEventListener('hashchange', f)
    return () => { window.removeEventListener('popstate', f); window.removeEventListener('hashchange', f) }
  }, [])
  return { plan, recent, name: plan.name ?? recent, set: (p: Partial<RunPlan>) => setPlan({ ...plan, ...p }) }
}

export const exposureOf = (status: Status | null) => status?.camera?.controls.find((c) => c.id === 'exposure_us')

export const span = (seconds: number) => (seconds < 1 ? t('longexposure.seconds_ms', { seconds: Math.round(seconds * 1000) }) : seconds < 90 ? t('deepsky.span_s', { seconds: Math.round(seconds * 10) / 10 }) : t('deepsky.span_min', { minutes: Math.round(seconds / 6) / 10 }))

/** Why a run cannot start now, as text for the person; null when it can. */
function blocked(status: Status | null, still: boolean): string | null {
  if (!status?.camera) return t('deepsky.why_no_camera')
  if (status.capture.state !== 'idle') return t('deepsky.why_recording')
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
  const start = () => run(() => api('POST', '/capture/sequence', { name: name.trim() || undefined, frames: plan.frames, format: plan.format, filter: plan.filter || undefined }))
  return { why: blocked(status, still), still, start, err, busy }
}
