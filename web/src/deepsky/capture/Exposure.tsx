import { api, type Status } from '../../api'
import { t } from '../../i18n'
import { exposureOf, span } from './store'

/** Exposure times offered at one choice, in seconds. Any other value the camera takes can be typed in the Target form. */
const PRESETS = [1, 2, 5, 10, 20, 30, 60, 120, 180, 300, 600]

/** The camera's exposure as a list: the presets it can do, and the value it has now. */
export function ExposureSelect({ status, id, label, disabled, run }: { status: Status | null; id?: string; label?: string; disabled?: boolean; run: (f: () => Promise<unknown>) => void }) {
  const exp = exposureOf(status)
  if (!exp) return null
  const now = exp.value / 1e6
  const near = PRESETS.find((p) => Math.abs(p - now) < 0.05)
  return (
    <select id={id} aria-label={label ?? t('longexposure.long_exposure_time')} disabled={disabled} value={near ?? now}
      onChange={(e) => { const s = Number(e.target.value); run(() => api('PUT', '/camera/control', { id: 'exposure_us', value: s * 1e6 })) }}>
      {near === undefined && <option value={now}>{span(now)}</option>}
      {PRESETS.filter((p) => p * 1e6 >= exp.min && p * 1e6 <= exp.max).map((p) => <option key={p} value={p}>{span(p)}</option>)}
    </select>
  )
}
