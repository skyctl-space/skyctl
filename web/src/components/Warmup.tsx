import { Badge } from './Badge'
import { useState } from 'react'
import { api, Cooler, Warmup } from '../api'
import { t } from '../i18n'
import { formatTime } from '../timeofday'
import { Modal } from './Modal'
import { ErrorLine, Segmented, useAction } from './ui'

/** The lengths the sheet offers, in minutes (ADR 0099). */
export const WARMUP_MINUTES = [5, 10, 20] as const
type Minutes = (typeof WARMUP_MINUTES)[number]
export type WarmThen = 'stay' | 'disconnect'

/** What the next press of Warm up asks the server: the length chosen last for this camera, 10 the first time. */
export const warmupDefault = (c: Cooler): Minutes => (WARMUP_MINUTES as readonly number[]).includes(c.warmup_minutes ?? 0) ? (c.warmup_minutes as Minutes) : 10

/** POST /camera/cooler/warmup: the answer is the status that follows, so the caller only shows an error. */
export const startWarmup = (minutes: number, then: WarmThen) => api('POST', '/camera/cooler/warmup', { minutes, then })
export const cancelWarmup = () => api('DELETE', '/camera/cooler/warmup')

/** The sheet of Warm up: over how long, then what, one button (a bottom sheet on a phone, a centred panel on a wide screen). */
export function WarmupSheet({ cooler, then: first = 'stay', onClose }: { cooler: Cooler; then?: WarmThen; onClose: () => void }) {
  const { err, busy, run } = useAction()
  const [minutes, setMinutes] = useState<Minutes>(warmupDefault(cooler))
  const [then, setThen] = useState<WarmThen>(first)
  const from = Math.ceil(cooler.temp_c ?? cooler.target_c ?? 0)
  return (
    <Modal title={t('warmup.sheet_title')} onClose={onClose} className="warm-sheet">
      <div className="modal-view">
        <div className="modal-body">
          <p>{t('warmup.sheet_text', { from })}</p>
          <h3 className="grp">{t('warmup.over')}</h3>
          <Segmented<string> label={t('warmup.over')} value={String(minutes)} options={WARMUP_MINUTES.map((m) => ({ id: String(m), label: t('warmup.minutes', { minutes: m }) }))} onChange={(v) => setMinutes(Number(v) as Minutes)} />
          <h3 className="grp">{t('warmup.then')}</h3>
          <Segmented<WarmThen> label={t('warmup.then')} value={then} options={[{ id: 'stay', label: t('warmup.then_stay') }, { id: 'disconnect', label: t('warmup.then_disconnect') }]} onChange={setThen} />
          <p className="hint-text">{t('warmup.about', { minutes })}</p>
          <ErrorLine error={err} />
        </div>
        <div className="modal-foot">
          <div className="btnrow wrap">
            <button type="button" className="primary grow" disabled={busy} onClick={() => run(async () => { await startWarmup(minutes, then); onClose() })}>{t('warmup.start')}</button>
            <button type="button" className="grow" onClick={onClose}>{t('confirm.cancel')}</button>
          </div>
        </div>
      </div>
    </Modal>
  )
}

const leftText = (w: Warmup) => {
  const minutes = Math.max(1, Math.round(w.remaining_s / 60))
  return t(w.then === 'disconnect' ? 'warmup.left_disconnect' : w.then === 'shutdown' ? 'warmup.left_shutdown' : 'warmup.left_stay', { minutes })
}

/** The progress of a running warm-up: the temperature and the power in big type, the target, a bar from where it began to the estimate, Cancel. */
export function WarmupProgress({ cooler, warmup }: { cooler: Cooler; warmup: Warmup }) {
  const { err, run } = useAction()
  const span = Math.max(1, warmup.end_estimate_c - warmup.from_c)
  const at = cooler.temp_c ?? warmup.from_c
  const pct = Math.max(0, Math.min(100, ((at - warmup.from_c) / span) * 100))
  const seconds = Math.min(60, Math.max(10, Math.round((warmup.minutes * 60) / span))) // the engine's step: the length over the degrees, 10 to 60 s
  return (
    <div className="warm-box warming" role="status" data-testid="warmup-progress">
      <div className="warm-head"><Badge tone="run">{t('warmup.badge')}</Badge><span className="warm-left">{leftText(warmup)}</span></div>
      <div className="warm-big"><b data-testid="warmup-temp">{cooler.temp_c != null ? `${cooler.temp_c.toFixed(1)} °C` : '–'}</b>{' '}<span>{cooler.power_pct != null ? t('warmup.power_target', { power: Math.round(cooler.power_pct), target: Math.round(warmup.target_c) }) : t('warmup.target_only', { target: Math.round(warmup.target_c) })}</span></div>
      <div className="warm-bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={t('warmup.badge')}><i style={{ width: `${pct}%` }} /></div>
      <div className="warm-bar-note"><span>{t('warmup.bar_from', { from: Math.round(warmup.from_c), time: formatTime(new Date(warmup.started_unix_ms)) })}</span><span>{t('warmup.bar_step', { seconds })}</span><span>{t('warmup.bar_to', { to: Math.round(warmup.end_estimate_c) })}</span></div>
      <p className="hint-text">{t('warmup.ends_when')}</p>
      <button type="button" className="grow" onClick={() => run(async () => { await cancelWarmup() })}>{t('warmup.cancel_button')}</button>
      <ErrorLine error={err} />
    </div>
  )
}

/** After a warm-up that did not finish by itself: cancelled (the cooler holds its target) or stopped (the camera stopped answering). */
export function WarmupEnded({ cooler }: { cooler: Cooler }) {
  const last = cooler.warmup_last
  if (!last || last.ended_by === 'done') return null
  const time = formatTime(new Date(last.at_unix_ms))
  return last.ended_by === 'cancelled' ? (
    <div className="warm-box cancelled" role="status" data-testid="warmup-cancelled">
      <div className="warm-head"><Badge tone="info">{t('warmup.cancelled_badge')}</Badge><span className="warm-left">{t('warmup.cancelled_when', { time })}</span></div>
      <p>{t('warmup.cancelled_text', { target: Math.round(last.target_c ?? cooler.target_c ?? 0) })}</p>
    </div>
  ) : (
    <div className="warm-box stopped" role="status" data-testid="warmup-stopped">
      <div className="warm-head"><Badge tone="warn">{t('warmup.stopped_badge')}</Badge><span className="warm-left">{t('warmup.stopped_when', { time })}</span></div>
      <p>{t('warmup.stopped_text', { temp: last.temp_c != null ? last.temp_c.toFixed(1) : '?' })}</p>
    </div>
  )
}
