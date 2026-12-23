import { useEffect, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { editPlan, runLockedWhy, startPlans, undoRunEdit, useCheck, usePlans, type PlanForm, type Problem } from '../plan/api'
import { Conflict, lockWhy } from '../plan/PlanTargets'
import { useRunSync } from '../plan/run'
import { findNode, targetOfNode, treeOf, useTreeView, type TreeDoc } from './model'
import { AllNightPane, EndPane, StartPane } from './NightPanes'
import { TargetPane } from './TargetPane'
import './sequence.css'

/**
 * The Inspector (`ds.inspector`): the ONE editor of the night (approved 2026-12-23): a target, the Start, the End or the All night rules, by what is selected on the Night.
 * Settings are the plan's own fields: a change is one `PUT /api/plans/{id}`, or one edit of the run while it holds the plan (which changes targets only). Every field
 * that cannot be changed now is greyed with its reason, never hidden (ADR 0021).
 */
export type Pane = 'start' | 'end' | 'night' | 'target' | null

/** Which of the four the selected node of the Night (or of *Every step*) belongs to. */
export function paneOf(tree: TreeDoc | null, id: string | null, isTarget: boolean): Pane {
  if (id === 'start' || id === 'end' || id === 'night') return id
  if (!id) return null
  if (tree) {
    const node = findNode(tree, id)
    if (node?.kind.startsWith('trigger_') || node?.kind === 'meridian_flip') return 'night'
    if (tree.start.some((n) => findNode({ start: [n], targets: [], end: [], triggers: [] }, id))) return 'start'
    if (tree.end.some((n) => findNode({ start: [n], targets: [], end: [], triggers: [] }, id))) return 'end'
    if (tree.triggers.some((n) => findNode({ start: [n], targets: [], end: [], triggers: [] }, id))) return 'night'
  }
  return isTarget ? 'target' : null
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
  if (!doc) return <p className="hint-text" data-testid="insp-none">{p.loaded ? t('seq.tree.none') : t('seq.tree.loading')}</p>
  const id = view.selected
  const picked = id ? targetOfNode(doc, id) : null
  const pane: Pane = paneOf(treeOf(doc), id, !!picked) ?? (p.target ? 'target' : null)
  if (!pane) return <p className="hint-text" data-testid="insp-choose">{t('seq.insp.choose')}</p>
  const target = pane === 'target' ? picked ?? doc.form.targets.find((x) => x.id === p.target?.id) ?? null : null
  const blockId = target && id?.startsWith(`${target.id}.`) ? id.slice(target.id.length + 1).split('.')[0] : null
  const run = !!p.running
  // why nothing here can be changed now, in the order a person would fix it
  const why: string | null = c.phone ? t('plan.why.phone_read_only')
    : target?.detached ? t('plan.why.detached')
    : pane !== 'target' && run ? t('seq.insp.why_run_plan')
    : target ? runLockedWhy(target, p)
    : null
  const off = !!why || busy || p.conflict || !!lockWhy(c.phone, true)
  const edit = (mutate: (form: PlanForm) => void) => {
    setErr(null)
    void editPlan(mutate).then((r) => setErr(r.ok ? null : r.problem))
  }
  const undo = async () => { setBusy(true); setErr(await undoRunEdit()); setBusy(false) }
  const props = { status: c.status, doc, check, off, edit }
  return (
    <div className="seq-insp" data-testid="seq-inspector" data-node={id ?? target?.id} data-kind={pane}>
      <Conflict />
      {why && <p className="hint-text" data-why="" data-testid="insp-lock">{why}</p>}
      {pane === 'start' && <StartPane {...props} />}
      {pane === 'end' && <EndPane {...props} />}
      {pane === 'night' && <AllNightPane {...props} />}
      {target && <TargetPane key={target.id} c={c} doc={doc} target={target} number={doc.form.targets.indexOf(target) + 1} blockId={blockId} off={off} check={check} edit={edit} />}
      {p.running && p.edit && !c.phone && (
        <p className="hint-text" role="status" data-testid="insp-run-edited">{t('plan.run.edited')}{' '}
          <button type="button" data-testid="insp-run-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>
      )}
      <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
    </div>
  )
}
