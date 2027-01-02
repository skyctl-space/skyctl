import type { ReactNode, Ref } from 'react'
import { t } from '../i18n'

/**
 * The question asked before a camera is let go (ADR 0099, owner's decision of 2026-12-30): the SAME component in the solar and the deep-sky screens.
 * A confirmation with three answers (ui-guidelines, patterns): the safe answer first and filled (it is the primary of this question), the risky one
 * second as a danger outline, "Keep the camera connected" last and plain. `intro` is what the disconnect would also end (the solar screen's list).
 */
export function ColdCameraAsk({ intro, cooler, warmable, nowLabel, onWarm, onNow, onKeep, boxRef }: {
  intro?: ReactNode
  /** The cooler is on: its temperature and power (null when unknown) and whether it is a QHY camera (its cooler may go on after the camera is closed). */
  cooler: { temp: number | null; power: number | null; qhy: boolean } | null
  /** Warm up, then disconnect is offered (nothing else runs and no warm-up is running). */
  warmable: boolean
  nowLabel?: string
  onWarm: () => void
  onNow: () => void
  onKeep: () => void
  boxRef?: Ref<HTMLDivElement>
}) {
  return (
    <div className="confirm" role="alertdialog" ref={boxRef} aria-label={t('cameratab.disconnect_the_camera')} data-testid="cold-camera-ask">
      {intro}
      {cooler && (
        <>
          <p data-testid="cooler-ask">{cooler.power != null ? t('cameratab.cooler_on_ask', { temp: cooler.temp != null ? cooler.temp.toFixed(1) : '?', power: Math.round(cooler.power) }) : t('cameratab.cooler_on_ask_nopower', { temp: cooler.temp != null ? cooler.temp.toFixed(1) : '?' })}</p>
          {cooler.qhy && <p>{t('cameratab.cooler_on_qhy')}</p>}
        </>
      )}
      <div className="btnrow col">
        {cooler && warmable && <button type="button" className="primary grow" data-testid="warm-then-disconnect" onClick={onWarm}>{t('cameratab.warm_up_then_disconnect')}</button>}
        <button type="button" className="danger-outline grow" data-testid="disconnect-now" onClick={onNow}>{nowLabel ?? (cooler ? t('cameratab.disconnect_now') : t('cameratab.disconnect_the_camera'))}</button>
        <button type="button" className="grow" onClick={onKeep}>{t('cameratab.keep_the_camera_connected')}</button>
      </div>
    </div>
  )
}
