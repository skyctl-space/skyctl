import { useState } from 'react'
import { api, Status } from '../api'
import { useCard } from '../pictureCard'
import { ErrorLine, Segmented, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { t, rich } from '../i18n'

const STEPS = ['10', '50', '200', '1000'] as const

/** The focuser (ZWO EAF) on the stage: where it is and small moves in and out, with Stop. The rest (autofocus, saved position, settings) is on the Focus tab. */
export function FocusCard({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('focus')
  const { err, run } = useAction()
  const [step, setStep] = useState<(typeof STEPS)[number]>('50')
  if (!open) return null
  const f = status?.focuser ?? null
  const recording = !!status && status.capture.state !== 'idle'
  const off = !f ? t('focuscard.no_focuser_is_connected_focus') : recording ? t('focuscard.the_focuser_does_not_move') : f.hand_control ? t('focuscard.the_focuser_is_being_turned') : null
  const n = parseInt(step, 10)
  const move = (by: number) => run(() => api('POST', '/focuser/move', { by }))
  const halt = f?.moving ? <button type="button" className="danger solve-stop" onClick={() => run(() => api('POST', '/focuser/halt'))}>{t('focuscard.stop')}</button> : null
  return (
    <PictureCard id="focus" home="left" title={t('focuscard.focuser')} testId="focus-card" onClose={closeIt} extra={halt}>
      {f && (
        <output className="focus-pos" aria-live="polite">{rich('focuscard.position_of_max_step', { position: f.position, max_step: f.max_step })}{f.moving ? <span className="muted"> {' '}{t('focuscard.moving')}{f.target != null ? t('focuscard.to_target', { target: f.target }) : ''}…</span> : null}</output>
      )}
      <Segmented label={t('focuscard.focuser_step')} value={step} onChange={setStep} options={STEPS.map((s) => ({ id: s, label: s }))} />
      <div className="btnrow tight">
        <button type="button" className="grow" disabled={!!off || (f?.position ?? 0) <= 0} aria-label={t('focuscard.move_number_steps_down', { number: n })} onClick={() => move(-n)}>− {n}</button>
        <button type="button" className="grow" disabled={!!off || (f != null && f.position >= f.max_step)} aria-label={t('focuscard.move_number_steps_up', { number: n })} onClick={() => move(n)}>+ {n}</button>
        <button type="button" className="danger" disabled={!f?.moving} onClick={() => run(() => api('POST', '/focuser/halt'))}>{t('focuscard.stop')}</button>
      </div>
      {off && <p className="gate-why hint-text" role="note">{off}</p>}
      <ErrorLine error={err} />
    </PictureCard>
  )
}
