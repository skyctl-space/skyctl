import { useEffect, useRef, useState } from 'react'
import { api, type Status } from '../api'
import { applySetting, cameraKey, remember, remembered, settingFor } from '../exposureMode'
import { t } from '../i18n'
import { activeRun } from './plan/run'

/** What keeps the camera from taking single frames: the Sun's tracker or guider reads its live picture. */
const liveInUse = (status: Status | null) => !!status?.tracking || (status?.guiding?.state ?? 'off') !== 'off'

/** Why a control that takes pictures waits, or null when the camera is ready (the screen puts it so by itself: nothing to press). */
export function notReadyWhy(status: Status | null): string | null {
  if (!status?.camera || status.camera.manual_exposure) return null
  return t(liveInUse(status) ? 'deepsky.camera_in_use' : 'deepsky.camera_getting_ready')
}

/**
 * The deep-sky screen has no live video (the owner's decision of 2026-12-22): whenever the camera is idle and still streaming (it opens that way, and a solar
 * screen leaves it so) the page switches it to single exposures, with the exposure and stretch this browser last used for them. Never during a recording, a
 * paused run or a plan run. When the box goes back to the solar screen (this component goes), the camera gets the video setting it had.
 */
export function useSingleExposures(status: Status | null) {
  const cam = status?.camera
  const [again, setAgain] = useState(0)
  const busy = useRef(false)
  const last = useRef(0)
  const switched = useRef<string | null>(null)
  const idle = !!status && status.capture.state === 'idle' && !status.capture.paused && status.filter_plan?.phase !== 'running' && !activeRun(status)
  // only once the camera has delivered its first frame: before that the box does not know the frame's size, and a resting camera would never say
  const wanted = !!cam && cam.width > 0 && !cam.manual_exposure && idle && !liveInUse(status)
  useEffect(() => {
    if (!wanted || busy.current || !cam) return
    // the status lags behind a push that was just answered, and a refusal is not worth asking about at once
    const wait = last.current + 3000 - Date.now()
    if (wait > 0) { const i = setTimeout(() => setAgain((n) => n + 1), wait); return () => clearTimeout(i) }
    busy.current = true
    const key = cameraKey(cam)
    const exp = cam.controls.find((c) => c.id === 'exposure_us')
    api('PUT', '/camera/manual-exposure', { enabled: true }).then(() => {
      if (key && exp) {
        const now = { exposureUs: exp.value, stretch: false }
        // the video setting is what the camera had before this page's FIRST switch: a later one would find the long exposure and keep that
        if (switched.current !== key) remember(key, 'video', now)
        const next = settingFor(key, 'long')
        if (next) applySetting(next, now, true)
      }
      switched.current = key
    }, () => { /* the box refused (something took the camera meanwhile): tried again below */ }).finally(() => { busy.current = false; last.current = Date.now(); setAgain((n) => n + 1) })
  }, [wanted, again]) // eslint-disable-line react-hooks/exhaustive-deps
  // what the person picks afterwards is what the next switch (another day, the camera reconnected) puts back; a run sets its own exposures, so not then
  const exposure = cam?.controls.find((c) => c.id === 'exposure_us')?.value
  useEffect(() => {
    const key = cameraKey(cam)
    if (!key || !cam?.manual_exposure || !idle || exposure === undefined || busy.current || Date.now() - last.current < 3000) return
    remember(key, 'long', { exposureUs: exposure, stretch: remembered(key, 'long')?.stretch ?? true })
  }, [exposure, cam?.manual_exposure, idle]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => {
    const key = switched.current
    const video = key ? remembered(key, 'video') : null
    if (!key) return
    api('PUT', '/camera/manual-exposure', { enabled: false }).then(() => { if (video) applySetting(video, video, true) }, () => { /* recording: left as it is */ })
  }, [])
}
