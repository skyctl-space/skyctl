import { useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { useCheck, usePlans, type PlanDoc } from './api'
import { planSize, startPlanRun, startWhy, type Preauth } from './run'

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
    </ul>
  )
}

/** The Start choice (unattended-nights.md): what the box may do by itself if the night is interrupted and nobody answers. *Wait for me* is shown selected every time. */
function Choice({ value, onChange }: { value: Preauth; onChange: (v: Preauth) => void }) {
  const opts: { id: Preauth; label: string; hint: string }[] = [
    { id: 'wait_for_me', label: t('plan.run.choice.wait'), hint: t('plan.run.choice.wait_hint') },
    { id: 'go_back_to_the_plan', label: t('plan.run.choice.go_back'), hint: t('plan.run.choice.go_back_hint') },
  ]
  return (
    <fieldset className="plan-run-choice" data-testid="plan-start-choice">
      <legend>{t('plan.run.choice.title')}</legend>
      {opts.map((o) => (
        <label key={o.id} className="plan-run-choice-opt">
          <input type="radio" name="plan-start-preauth" value={o.id} checked={value === o.id} data-testid={`plan-start-choice-${o.id}`} onChange={() => onChange(o.id)} />
          <span><strong>{o.label}</strong><br /><span className="hint-text">{o.hint}</span></span>
        </label>
      ))}
    </fieldset>
  )
}

/**
 * Start of the plan: asks first (it moves the mount), greyed with its reason. The sentence under the button is the reason, always visible (a phone shows status only: no button there).
 * Stop is the Run state's Abort, which is never greyed while a run goes.
 */
export function PlanStart({ c, bar = false }: { c: PanelCtx; bar?: boolean }) {
  const p = usePlans()
  const status = c.status
  const check = useCheck(!!status && status.capture.state !== 'idle')
  const [asking, setAsking] = useState(false)
  const [busy, setBusy] = useState(false)
  const [preauth, setPreauth] = useState<Preauth>('wait_for_me')
  const [err, setErr] = useState<string | null>(null)
  if (c.phone) return null
  const why = startWhy(status, p.doc, p.running, check)
  const doc = p.doc
  if (asking && doc) {
    return (
      <div className={bar ? 'tform-needs runbar-sheet' : 'tform-needs'} role="alertdialog" aria-label={t('plan.run.ask.title', { name: doc.name })} data-testid="plan-start-ask">
        <p>{t('plan.run.ask.title', { name: doc.name })}</p>
        <Plain doc={doc} />
        <Choice value={preauth} onChange={setPreauth} />
        <div className="btnrow">
          <button type="button" autoFocus data-testid="plan-start-cancel" onClick={() => { setAsking(false); setErr(null); setPreauth('wait_for_me') }}>{t('plan.run.ask.cancel')}</button>
          <button type="button" className="primary" data-testid="plan-start-yes" disabled={busy} onClick={() => {
            setBusy(true); setErr(null)
            startPlanRun(doc.id, preauth).then(() => { setAsking(false); setPreauth('wait_for_me') }, (e: Error) => setErr(e.message)).finally(() => setBusy(false))
          }}>{t('plan.run.ask.yes')}</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }
  const button = <button type="button" className={bar ? 'primary rescue' : 'primary rescue minor'} data-testid="plan-start" disabled={!!why} aria-describedby={why ? 'plan-start-why' : undefined} onClick={() => { setPreauth('wait_for_me'); setAsking(true) }}>{t('plan.run.start')}</button>
  // the run bar: the reason (or what Start will run) is the bar's one sentence, the button follows it
  if (bar) {
    const size = doc ? planSize(doc) : null
    return (
      <>
        {why ? <p className="runbar-text hint-text" id="plan-start-why" data-why="" data-testid="plan-start-why">{why}</p>
          : <p className="runbar-text" role="status" data-testid="runbar-text">{size ? t('plan.run.ask.size', { count: size.targets, frames: size.frames }) : ''}</p>}
        {button}
      </>
    )
  }
  return (
    <div className="plan-start" data-testid="plan-start-box">
      {button}
      {why && <p className="hint-text" id="plan-start-why" data-why="" data-testid="plan-start-why">{why}</p>}
    </div>
  )
}
