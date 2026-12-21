import { useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { useCheck, usePlans, type PlanDoc } from './api'
import { planSize, startPlanRun, startWhy } from './run'

/** What Start will do, one sentence a line (the cooler only when the plan has a target for it; what the end does as the plan says). */
function Plain({ doc }: { doc: PlanDoc }) {
  const size = planSize(doc)
  const cool = (doc.form.start as { cool?: { target_c?: number | null } } | undefined)?.cool?.target_c
  const then = doc.form.end?.then ?? 'none'
  return (
    <ul className="plan-run-ask" data-testid="plan-start-ask-list">
      <li>{t('plan.run.ask.size', { count: size.targets, frames: size.frames })}</li>
      <li>{t('plan.run.ask.moves')}</li>
      <li>{typeof cool === 'number' ? t('plan.run.ask.cools', { target_c: cool }) : t('plan.run.ask.no_cooler')}</li>
      <li>{then === 'park' ? t('plan.run.ask.end_park') : then === 'home' ? t('plan.run.ask.end_home') : t('plan.run.ask.end_none')}{doc.form.end?.cooler_off ? ` ${t('plan.run.ask.end_cooler_off')}` : ''}</li>
      <li>{t('plan.run.ask.away')}</li>
    </ul>
  )
}

/**
 * Start of the plan: asks first (it moves the mount), greyed with its reason. The sentence under the button is the reason, always visible (a phone shows status only: no button there).
 * Stop is the Run state's Abort, which is never greyed while a run goes.
 */
export function PlanStart({ c }: { c: PanelCtx }) {
  const p = usePlans()
  const status = c.status
  const check = useCheck(!!status && status.capture.state !== 'idle')
  const [asking, setAsking] = useState(false)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  if (c.phone) return null
  const why = startWhy(status, p.doc, p.running, check)
  const doc = p.doc
  if (asking && doc) {
    return (
      <div className="tform-needs" role="alertdialog" aria-label={t('plan.run.ask.title', { name: doc.name })} data-testid="plan-start-ask">
        <p>{t('plan.run.ask.title', { name: doc.name })}</p>
        <Plain doc={doc} />
        <div className="btnrow">
          <button type="button" autoFocus data-testid="plan-start-cancel" onClick={() => { setAsking(false); setErr(null) }}>{t('plan.run.ask.cancel')}</button>
          <button type="button" className="primary" data-testid="plan-start-yes" disabled={busy} onClick={() => {
            setBusy(true); setErr(null)
            startPlanRun(doc.id).then(() => setAsking(false), (e: Error) => setErr(e.message)).finally(() => setBusy(false))
          }}>{t('plan.run.ask.yes')}</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }
  return (
    <div className="plan-start" data-testid="plan-start-box">
      <button type="button" className="primary rescue minor" data-testid="plan-start" disabled={!!why} aria-describedby={why ? 'plan-start-why' : undefined} onClick={() => setAsking(true)}>{t('plan.run.start')}</button>
      {why && <p className="hint-text" id="plan-start-why" data-why="" data-testid="plan-start-why">{why}</p>}
    </div>
  )
}
