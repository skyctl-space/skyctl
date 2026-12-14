import { api, Status } from '../api'
import { useEffect, useId, useRef, useState } from 'react'
import { ErrorLine, Segmented, useAction } from './ui'
import { profileOf } from '../profile'
import { t } from '../i18n'

/** White balance of a one-shot-colour camera. It colours the live view and the single-frame PNG; recordings stay raw. */
export function ColourControl({ status }: { status: Status | null }) {
  const { err, run } = useAction()
  const cam = status?.camera
  const c = status?.colour
  if (!cam?.bayer || !c) return null
  const set = (mode: string, r = c.r, b = c.b) => run(() => api('PUT', '/colour', { mode, r, b }))
  const g = c.applied
  return (
    <div>
      <Segmented label={t('colourcontrol.white_balance')} value={c.mode as 'off' | 'auto' | 'manual'} onChange={(m) => set(m)} options={[{ id: 'auto', label: t('colourcontrol.auto') }, { id: 'manual', label: t('colourcontrol.manual') }, { id: 'off', label: t('colourcontrol.off') }]} />
      <p className="hint-text">
        {c.mode === 'auto' && (profileOf(status) === 'planet' ? t('colourcontrol.makes_the_bright_part_of') : profileOf(status) === 'moon' ? t('colourcontrol.makes_the_bright_part_of_2') : t('colourcontrol.makes_the_bright_part_of_3'))}
        {c.mode === 'manual' && t('colourcontrol.red_and_blue_gains_are')}
        {c.mode === 'off' && t('colourcontrol.the_sensor_s_own_colours')}
        {' '}{t('colourcontrol.now_red_g_blue_g2', { g: g[0].toFixed(2), g2: g[2].toFixed(2), bayer: cam.bayer })}</p>
      {c.mode === 'manual' && (
        <div className="grid2">
          <Gain label={t('colourcontrol.red_gain')} value={c.r} onChange={(v) => set('manual', v, c.b)} />
          <Gain label={t('colourcontrol.blue_gain')} value={c.b} onChange={(v) => set('manual', c.r, v)} />
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/** A gain with a slider and a box to type in: the slider follows the box and the other way round; the camera hears it a moment after you stop. */
function Gain({ label, value, onChange }: { label: string; value: number; onChange: (v: number) => void }) {
  const id = useId()
  const [v, setV] = useState(value)
  const timer = useRef<number>()
  useEffect(() => setV(value), [value])
  useEffect(() => () => window.clearTimeout(timer.current), [])
  const put = (x: number) => {
    setV(x)
    window.clearTimeout(timer.current)
    if (x >= 0.25 && x <= 4) timer.current = window.setTimeout(() => onChange(x), 150)
  }
  return (
    <div className="ctl">
      <div className="ctl-head"><label htmlFor={id}>{label}</label>
        <input type="number" className="ctl-num" aria-label={t('colourcontrol.label_value', { label })} min="0.25" max="4" step="0.01" value={Number.isFinite(v) ? v : ''} onChange={(e) => put(parseFloat(e.target.value))} />
      </div>
      <input id={id} type="range" min="0.25" max="4" step="0.01" value={Math.min(4, Math.max(0.25, v || 1))} onChange={(e) => put(parseFloat(e.target.value))} />
    </div>
  )
}
