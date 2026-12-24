import { useEffect, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { type Done, type Problem, startPlans, undoUse, useObject, usePlans } from './api'

const ACK_MS = 10_000
const MAX_TARGETS = 50

/**
 * *Use as target* and *Add to plan* on an object's card (the deep-sky screen only; the solar screens have no plan). Both are one request to the active plan
 * and nothing moves: the mount is the card's Go to. The answer is one line with Undo for 10 seconds. A button that cannot act is greyed with its reason.
 */
/** `addOnly`: just *Add to the night* (Targets and Frame). */
export function PlanActions({ id, name, phone, addOnly, addLabel }: { id: string; name: string; phone: boolean; addOnly?: boolean; /** with several scopes the button names whose night (ADR 0093) */ addLabel?: string }) {
  const p = usePlans()
  const [busy, setBusy] = useState(false)
  const [done, setDone] = useState<Done | null>(null)
  const [err, setErr] = useState<Problem | null>(null)
  useEffect(() => { startPlans() }, [])
  // another object, another card: the line of the last action goes
  useEffect(() => { setDone(null); setErr(null) }, [id])
  useEffect(() => {
    if (!done) return
    const h = window.setTimeout(() => setDone(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [done])
  const isTarget = p.target?.object.id === id
  const useWhy = phone ? t('plan.why.phone_read_only') : id.startsWith('body:') ? t('plan.why.body_target') : isTarget ? t('plan.why.already_target', { name }) : null
  const addWhy = phone ? t('plan.why.phone_read_only') : id.startsWith('body:') ? t('plan.why.body_target') : (p.doc?.form.targets.length ?? 0) >= MAX_TARGETS ? t('plan.why.full') : null
  const go = async (how: 'use' | 'add') => {
    setBusy(true); setErr(null); setDone(null)
    const r = await useObject(id, name, how)
    setBusy(false)
    if (r.ok) setDone(r); else setErr(r.problem)
  }
  const undo = async () => {
    if (!done) return
    setBusy(true)
    const e = await undoUse(done)
    setBusy(false)
    setDone(null); setErr(e)
  }
  const why = addOnly ? addWhy : useWhy ?? addWhy
  return (
    <div className="plan-actions" data-testid="plan-actions">
      <div className="btnrow">
        {!addOnly && <button type="button" data-testid="plan-use-target" disabled={busy || !!useWhy} aria-describedby={useWhy ? 'plan-why' : undefined} onClick={() => void go('use')}>{t('plan.use_as_target')}</button>}
        <button type="button" data-testid="plan-add-to-plan" disabled={busy || !!addWhy} aria-describedby={addWhy ? 'plan-why' : undefined} onClick={() => void go('add')}>{addLabel ?? t(addOnly ? 'targets.add' : 'plan.add_to_plan')}</button>
      </div>
      {why && <p className="hint-text" id="plan-why" data-why="">{why}</p>}
      {done && (
        <p className="hint-text" role="status" data-testid="plan-ack">
          {t(done.how === 'use' ? 'plan.ack_use' : 'plan.ack_add', { name: done.name, plan: done.planName })}{' '}
          <button type="button" data-testid="plan-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button>
        </p>
      )}
      <ErrorLine error={err?.text ?? null} />
    </div>
  )
}
