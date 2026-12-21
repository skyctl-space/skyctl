import { useEffect, useState } from 'react'
import type { Status } from '../../api'
import { FilterPick } from '../../components/FilterPick'
import { ErrorLine, Field, Switch } from '../../components/ui'
import { t, tr } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { NumberField } from '../capture/NumberField'
import { TimeField } from '../capture/PlanSettings'
import { checkIssues, checkTarget, editPlan, runLockedWhy, startPlans, undoRunEdit, useCheck, usePlans, type CheckDoc, type PlanDoc, type PlanTargetDoc, type Problem } from '../plan/api'
import { Issues, lockWhy } from '../plan/PlanTargets'
import { useRunSync } from '../plan/run'
import { clockOf, specOf, type Field as FieldSpec, type Spec } from './inspect'
import { findNode, nodeLine, selectedNode, targetOfNode, treeOf, triggerLine, useTreeView, type TreeNode } from './model'
import './sequence.css'

/**
 * The Inspector (`ds.inspector`): the selected step of the tree, its settings, what happens when it fails and why it runs, waits or is skipped. Settings are the plan's own fields
 * (the tree is made from the plan, so a change is a change of the plan: one `PUT /api/plans/{id}`, or one edit of the run while it holds the plan, which changes targets only). Every
 * field that cannot be changed now is greyed with its reason, never hidden (ADR 0021).
 */
function Num({ f, value, disabled, why, onSet }: { f: Extract<FieldSpec, { kind: 'number' }>; value: number | null; disabled: boolean; why?: string; onSet: (v: number | null) => void }) {
  const [text, setText] = useState<string | null>(null)
  if (!f.nullable) return <NumberField label={f.label} value={value ?? f.min} min={f.min} max={f.max} disabled={disabled} onSet={(v) => onSet(f.integer ? Math.round(v) : v)} />
  const apply = () => {
    if (text === null) return
    const s = text.trim().replace(',', '.')
    setText(null)
    if (s === '') { onSet(null); return }
    const v = Number(s)
    if (Number.isFinite(v)) onSet(Math.min(f.max, Math.max(f.min, f.integer ? Math.round(v) : v)))
  }
  return (
    <Field label={f.label} hint={why ? <span data-why="">{why}</span> : undefined}>
      {(id) => <input id={id} type="text" inputMode="decimal" data-testid={`insp-${f.id}`} value={text ?? (value == null ? '' : String(value))} disabled={disabled} onChange={(e) => setText(e.target.value)} onBlur={apply} onKeyDown={(e) => { if (e.key === 'Enter') apply() }} />}
    </Field>
  )
}

function Control({ f, doc, status, off, onEdit }: { f: FieldSpec; doc: PlanDoc; status: Status | null; off: boolean; onEdit: (mutate: (form: PlanDoc['form']) => void) => void }) {
  const form = doc.form
  switch (f.kind) {
    case 'number': {
      const gain = status?.camera?.controls.find((x) => x.id === 'gain')
      const noGain = f.needs === 'gain' && !gain
      return <div data-testid={`insp-field-${f.id}`}><Num f={f} value={f.get(form)} disabled={off || noGain} why={noGain ? t('plan.why.no_gain') : undefined} onSet={(v) => onEdit((fm) => f.set(fm, v))} /></div>
    }
    case 'switch': return <div data-testid={`insp-field-${f.id}`}><Switch label={f.label} checked={f.get(form)} disabled={off} onChange={(v) => onEdit((fm) => f.set(fm, v))} /></div>
    case 'select':
      return (
        <div data-testid={`insp-field-${f.id}`}>
          <Field label={f.label}>{(id) => <select id={id} value={f.get(form)} disabled={off} onChange={(e) => { const v = e.target.value; onEdit((fm) => f.set(fm, v)) }}>{f.options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</select>}</Field>
        </div>
      )
    case 'text':
      return (
        <div data-testid={`insp-field-${f.id}`}>
          <Field label={f.label}>{(id) => <input key={f.get(form)} id={id} type="text" defaultValue={f.get(form)} maxLength={500} disabled={off} onBlur={(e) => { const v = e.currentTarget.value; if (v !== f.get(form)) onEdit((fm) => f.set(fm, v)) }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />}</Field>
        </div>
      )
    case 'clock': return <div data-testid={`insp-field-${f.id}`}><TimeField label={f.label} value={f.get(form)} disabled={off} onSet={(v) => onEdit((fm) => f.set(fm, clockOf(v ?? '') ?? null))} /></div>
    case 'filter': return <div data-testid={`insp-field-${f.id}`}><FilterPick status={status} label={f.label} value={f.get(form)} onChange={(v) => { if (!off) onEdit((fm) => f.set(fm, v)) }} /></div>
  }
}

/** Why the selected step runs, waits or is skipped: the lines of the model night about this node, else the target's own status, and the check's words about the target. */
function Why({ node, target, check }: { node: TreeNode; target: PlanTargetDoc | null; check: CheckDoc | null }) {
  if (!check) return <p className="hint-text" data-testid="insp-why-loading">{t('plan.dry.loading')}</p>
  const lines = (check.timeline ?? []).filter((l) => l.node_id === node.id)
  const info = target ? checkTarget(check, target.id) : null
  const issues = target && node.kind === 'target' ? checkIssues(check, target.id) : []
  return (
    <div data-testid="insp-why">
      {lines.length > 0 && <ol className="dry-lines" data-testid="insp-why-lines">{lines.map((l, i) => <li key={`${l.t}-${i}`} data-guess={l.guess ? '' : undefined}><time className="dry-time">{l.t_local}</time><span className="dry-text">{tr(l.key, l.params, l.text)}</span>{l.guess && <span className="dry-guess" title={t('plan.dry.guess_why')}>{t('plan.dry.guess')}</span>}</li>)}</ol>}
      {info && node.kind === 'target' && <p data-testid="insp-why-status">{t(`seq.insp.status_${info.status}`)}{info.start && info.end ? ` ${t('plan.list.window', { start: info.start.t_local, end: info.end.t_local })}` : ''}</p>}
      <Issues issues={issues} testid="insp-why-issues" />
      {lines.length === 0 && !info && <p className="hint-text" data-testid="insp-why-none">{t('seq.insp.why_none')}</p>}
    </div>
  )
}

export function Inspector({ c }: { c: PanelCtx }) {
  const p = usePlans()
  const view = useTreeView()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  const [err, setErr] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => { startPlans() }, [])
  useEffect(() => { setErr(null) }, [view.selected])
  useRunSync(c.status)
  const doc = p.doc
  const tree = treeOf(doc)
  const node = findNode(tree, view.selected ?? selectedNode())
  if (!doc) return <p className="hint-text" data-testid="insp-none">{p.loaded ? t('seq.tree.none') : t('seq.tree.loading')}</p>
  if (!node) return <p className="hint-text" data-testid="insp-choose">{t('seq.insp.choose')}</p>
  const target = targetOfNode(doc, node.id)
  const spec: Spec | null = specOf(node, doc, target)
  const run = !!p.running
  // why nothing here can be changed now, in the order a person would fix it
  const why: string | null = c.phone ? t('plan.why.phone_read_only')
    : target?.detached ? t('plan.why.detached')
    : spec?.scope === 'plan' && run ? t('seq.insp.why_run_plan')
    : target ? runLockedWhy(target, p)
    : null
  const off = !!why || p.conflict || !!lockWhy(c.phone, true)
  const line = node.kind.startsWith('trigger_') ? triggerLine(node) : nodeLine(node, tree?.targets.find((x) => x.id === target?.id))
  const edit = async (mutate: (form: PlanDoc['form']) => void) => {
    setBusy(true); setErr(null)
    const r = await editPlan(mutate)
    setBusy(false)
    if (!r.ok) setErr(r.problem)
  }
  const undo = async () => { setBusy(true); setErr(await undoRunEdit()); setBusy(false) }
  return (
    <div className="seq-insp" data-testid="seq-inspector" data-node={node.id} data-kind={node.kind}>
      <p className="plan-name-line" data-testid="insp-title">{line}</p>
      <section className="seq-area" aria-label={t('seq.insp.settings')}>
        <h3>{t('seq.insp.settings')}</h3>
        {spec
          ? spec.fields.map((f) => <Control key={`${node.id}-${f.id}`} f={f} doc={doc} status={c.status} off={off || busy} onEdit={(m) => void edit(m)} />)
          : <p className="hint-text" data-testid="insp-no-settings">{t('seq.insp.no_settings')}</p>}
        {spec && why && <p className="hint-text" data-why="" data-testid="insp-lock">{why}</p>}
        {p.running && p.edit && !c.phone && (
          <p className="hint-text" role="status" data-testid="insp-run-edited">{t('plan.run.edited')}{' '}
            <button type="button" data-testid="insp-run-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>
        )}
        <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
      </section>
      <section className="seq-area" aria-label={t('seq.insp.on_error')}>
        <h3>{t('seq.insp.on_error')}</h3>
        <p className="soon-tag">{t('deepsky.coming_soon')}</p>
        <p className="hint-text" data-testid="insp-on-error">{t('seq.insp.on_error_soon')}</p>
      </section>
      <section className="seq-area" aria-label={t('seq.insp.why')}>
        <h3>{t('seq.insp.why')}</h3>
        <Why node={node} target={target} check={check} />
      </section>
    </div>
  )
}
