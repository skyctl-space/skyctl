import { createContext, useContext, useState } from 'react'
import { api, reportError, type Status } from '../api'
import { adoptMode, applySetting, cameraKey, remember, settingFor } from '../exposureMode'
import { useStretch } from '../stretch'
import { t } from '../i18n'

/** True round a part of the screen that stands beside another part with its own *Switch to Still*: it keeps its reason and not the button, so there is one of it. */
export const StillOfferedBeside = createContext(false)

/**
 * A one-tap "Switch to Still" for the places that need Still (plate solving, centring, autofocus on stars, the focus loop, polar alignment): it is shown beside
 * the reason, so nobody has to find the Video / Still switch under the Monitor's picture first (first-night review, B2). It does what the switch does: the
 * box's mode first, then this page's mode, then the camera's own Still exposure and stretch (what it used last time, else the first-time setting). Shown only
 * when it can work: a camera, in Video, nothing recording; the box says no (tracking or guiding on) in words if it refuses.
 */
export function StillButton({ status }: { status: Status | null }) {
  const [stretch] = useStretch()
  const [busy, setBusy] = useState(false)
  const beside = useContext(StillOfferedBeside)
  const cam = status?.camera
  if (beside || !cam || cam.manual_exposure || status?.capture.state !== 'idle') return null
  const exp = cam.controls.find((c) => c.id === 'exposure_us')
  const go = async () => {
    setBusy(true)
    try {
      await api('PUT', '/camera/manual-exposure', { enabled: true })
      const key = cameraKey(cam)
      adoptMode('long')
      if (key && exp) {
        const now = { exposureUs: exp.value, stretch }
        remember(key, 'video', now)
        const next = settingFor(key, 'long')
        if (next) applySetting(next, now, true)
      }
    } catch (e) { reportError(e, t('longexposure.switching_to_still_the_camera')) }
    setBusy(false)
  }
  return <button type="button" className="still-switch" data-testid="switch-to-still" disabled={busy} onClick={() => void go()}>{t('deepsky.switch_still')}</button>
}
