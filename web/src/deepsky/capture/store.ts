// Helpers of the deep-sky run shared by the Live view, the Exposure list, the Target form and Run state. The run's own settings are the selected target's in the
// active plan (`model.ts`); exposure is the camera's own control.
import { type Status } from '../../api'
import { t } from '../../i18n'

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

