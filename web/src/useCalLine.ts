import { useEffect, useMemo } from 'react'
import type { Status } from './api'
import type { Library } from './components/CalibrationModal'
import { Kind, Remembered, SkipMap, Step, stepStates } from './calline'
import { profileOf } from './profile'
import { getSetting, setSetting, useSharedSetting } from './settings'

const NONE_SKIPS: Record<string, SkipMap> = {}
const NONE_SEEN: Record<string, Remembered> = {}

/** The kind of calibration run that was started from this page (the status carries one state for all three and an English phase). */
let started: Kind | null = null
export const runStarted = (k: Kind) => { started = k }

/** Which of the three runs is going, from what this page started, else from the phase the server writes ("finding exposure", "collecting", "dark frames"). */
function runKind(status: Status): Kind {
  if (/^(finding exposure|collecting)/.test(status.capture.phase)) return 'flat'
  return started === 'flat_dark' ? 'flat_dark' : 'dark'
}

/**
 * The line of boxes for the open camera and the profile: the pure state machine (`calline.ts`) fed with the library, what the person skipped and what
 * fitted before (both kept on the Pi, per camera and profile, shared by everything that shows the line).
 */
export function useCalLine(status: Status | null, lib: Library | null) {
  const profile = profileOf(status)
  const id = `${status?.camera?.name ?? ''}|${profile}`
  const [allSkips, setAllSkips] = useSharedSetting<Record<string, SkipMap>>('calibration.skips', NONE_SKIPS)
  const [allSeen] = useSharedSetting<Record<string, Remembered>>('calibration.ready', NONE_SEEN)
  const skips = allSkips[id] ?? {}
  const remembered = allSeen[id] ?? {}
  const c = status?.capture
  const recording = !!c && ((c.state !== 'idle' && c.state !== 'flats') || !!c.paused || !!c.stopping)
  const total = c?.total ?? 0
  const run = status && c?.state === 'flats' ? { kind: runKind(status), saving: total > 0 && c.done >= total } : null
  const runKey = run ? `${run.kind}${run.saving}` : ''
  const steps: Step[] = useMemo(
    () => stepStates({ lib, cameraOpen: !!status?.camera, profile, skips, remembered, run, recording }),
    [lib, !!status?.camera, profile, allSkips[id], allSeen[id], runKey, recording], // eslint-disable-line react-hooks/exhaustive-deps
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
  const setSkip = (kind: Kind, to: 'skip' | 'use') => setAllSkips({ ...allSkips, [id]: { ...skips, [kind]: to } })
  return { steps, skips, setSkip, profile, recording, run }
}
