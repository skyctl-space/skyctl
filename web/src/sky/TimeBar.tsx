import { useState } from 'react'
import { t } from '../i18n'
import { formatTime } from '../timeofday'

/**
 * The time slider of the sky map: moves the MAP's time (the component draws the sky, the Sun, Moon and planets for it), never the mount's, and never the
 * box's clock. The track is skyview's own (`scrubOffset`: three days each side, fine in the middle); `Now` is always there and is greyed at the present time.
 * `onOffset` gets seconds from the box's clock (negative is the past); 0 is live.
 */
export function TimeBar({ nowMs, offsetOf, onOffset }: { nowMs: number | undefined; offsetOf: (pos: number) => number; onOffset: (seconds: number) => void }) {
  const [pos, setPos] = useState(0)
  const off = offsetOf(pos)
  const shown = typeof nowMs === 'number' && pos !== 0
    ? formatTime(new Date(nowMs + off * 1000), { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
    : t('sky.time.now')
  const set = (p: number) => { setPos(p); onOffset(p === 0 ? 0 : offsetOf(p)) }
  return (
    <div className="sky-time" data-testid="sky-time" data-tour="sky-time" title={t('sky.time.note')}>
      <span className="sky-time-read" data-testid="sky-time-read" aria-live="off">{shown}</span>
      <div className="sky-time-row">
        <input type="range" min={-1000} max={1000} step={5} value={Math.round(pos * 1000)} aria-label={t('sky.time.slider')} aria-valuetext={shown} data-testid="sky-time-slider"
          onChange={(e) => { const v = Number(e.target.value) / 1000; set(v) }} />
        <button type="button" className="sky-time-now" disabled={pos === 0} onClick={() => set(0)} aria-label={t('sky.time.back_to_now')} data-testid="sky-time-now">{t('sky.time.now')}</button>
      </div>
    </div>
  )
}
