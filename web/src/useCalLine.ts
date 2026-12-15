import { useEffect, useMemo } from 'react'
import { api, reportError, Status } from './api'
import { t } from './i18n'
import { calibrationPlanChanged, Library, PlanChoice } from './components/CalibrationModal'
import { Kind, Remembered, Step, stepStates } from './calline'
import { profileOf } from './profile'
import { getSetting, setSetting, useSharedSetting } from './settings'

const NONE_SEEN: Record<string, Remembered> = {}

/**
 * The line of boxes for the open camera and the profile: the pure state machine (`calline.ts`) fed with the library (which carries the plan the person
 * set: Choose and Skip, kept on the box and obeyed by the recorder and the stacker), what fitted before (kept on the Pi, per camera and profile,
 * shared by everything that shows the line) and which run is going (`status.capture.calibration`).
 */
export function useCalLine(status: Status | null, lib: Library | null) {
  const profile = profileOf(status)
  const id = `${status?.camera?.name ?? ''}|${profile}`
  const [allSeen] = useSharedSetting<Record<string, Remembered>>('calibration.ready', NONE_SEEN)
  const remembered = allSeen[id] ?? {}
  const c = status?.capture
  const recording = !!c && ((c.state !== 'idle' && c.state !== 'flats') || !!c.paused || !!c.stopping)
  const cal = c?.calibration
  const run = cal ? { kind: cal.kind, saving: cal.total > 0 && cal.done >= cal.total } : null
  const missing = { dark: !!status?.darks?.not_on_drive, flat: !!status?.flats?.not_on_drive }
  const runKey = run ? `${run.kind}${run.saving}` : ''
  const steps: Step[] = useMemo(
    () => stepStates({ lib, cameraOpen: !!status?.camera, profile, remembered, run, recording, notOnDrive: missing }),
    [lib, !!status?.camera, profile, allSeen[id], runKey, recording, missing.dark, missing.flat], // eslint-disable-line react-hooks/exhaustive-deps
  )
  // what fits now is what is remembered, so that the day it stops fitting can be said
  useEffect(() => {
    if (!status?.camera || recording || run) return
    // the stored value, read fresh: another part of the page may have written since this one drew
    const fresh = getSetting<Record<string, Remembered>>('calibration.ready', NONE_SEEN)
    const now: Remembered = { ...(fresh[id] ?? {}) }
    let changed = false
    for (const s of steps) if ((s.kind === 'dark' || s.kind === 'flat') && s.state === 'ready' && s.file && now[s.kind] !== s.file) { now[s.kind] = s.file; changed = true }
    if (changed) setSetting('calibration.ready', { ...fresh, [id]: now })
  }, [steps]) // eslint-disable-line react-hooks/exhaustive-deps
  /** Choose and Skip: the plan for one step. The server keeps it and the recorder obeys it; everything that shows the library reads it again. */
  const setPlan = async (kind: Kind, choice: PlanChoice) => {
    try {
      await api('PUT', '/calibration/plan', { kind, choice })
    } catch (e) {
      reportError(e, t('calline.plan_not_saved'))
    }
    calibrationPlanChanged()
  }
  return { steps, setPlan, profile, recording, run }
}
