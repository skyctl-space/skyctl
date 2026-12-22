import { useEffect, useState } from 'react'
import type { Status } from '../../api'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { setSelection } from '../../shell/selection'
import type { PanelCtx } from '../../shell/types'
import { NumberField } from '../capture/NumberField'
import { checkIssues, checkTarget, edits, editPlan, runLockedWhy, selectTarget, startPlans, useCheck, useObject, usePlans, type PlanBlock, type PlanDoc, type PlanForm, type PlanTargetDoc, type Problem } from '../plan/api'
import { Issues, lockWhy } from '../plan/PlanTargets'
import { useRunSync } from '../plan/run'
import { Tonight } from '../plan/Tonight'
import { PickMap } from '../PickMap'
import { filterRows, flatten, hm, liveRunOf, marksOf, nodeLine, selectNode, setMode, targetOfNode, targetTotals, treeOf, useTreeView, type TreeNode } from './model'
import { blockOf } from './inspect'
import { SequenceTree } from './Tree'
import './sequence.css'

/**
 * The Night (`ds.sequence_tree`, docs/project/deep-sky/cohesion/README.md, Sequence): the night as ONE document in the main area. The night strip, Start, the targets as
 * cards (one row per filter, with progress and the warnings of that target on it), End and All night. *Every step* shows the same document as the tree. A row selects its
 * step for the Inspector; the plan is edited there (and, until the Inspector has it all, in the Target form), and saved on the box at every change.
 */
function pickNode(planDoc: PlanDoc, id: string) {
  selectNode(id)
  const x = targetOfNode(planDoc, id)
  if (x) { selectTarget(x.id); setSelection('plan', x.object.id) }
}

function Lines({ area, nodes, planDoc, selected }: { area: string; nodes: TreeNode[]; planDoc: PlanDoc; selected: string | null }) {
  const all = nodes.flatMap(flatten).filter((n) => n.kind !== 'sequential')
  return (
    <section className="night-card" data-testid={`night-${area}`} aria-label={t(`seq.tree.${area}`)}>
      <h3>{t(`seq.tree.${area}`)}</h3>
      {all.length > 0
        ? <ul className="night-lines">{all.map((n) => (
          <li key={n.id}><button type="button" className="night-line" data-testid="night-step" data-node={n.id} data-selected={selected === n.id ? '' : undefined} onClick={() => pickNode(planDoc, n.id)}>{nodeLine(n)}</button></li>
        ))}</ul>
        : <p className="hint-text">{t('seq.night.nothing')}</p>}
    </section>
  )
}


/** A row's own editor (shown for the selected row): seconds, frames and gain of ITS block, and Remove. One edit of the plan (`PUT /api/plans/{id}`), saved on the box at once. */
function RowEditor({ x, nodeId, status, off, only, run }: { x: PlanTargetDoc; nodeId: string; status: Status | null; off: boolean; only: boolean; run: (m: (f: PlanForm) => void) => void }) {
  const b = blockOf(x, nodeId)
  if (!b) return null
  const gain = status?.camera?.controls.find((c) => c.id === 'gain')
  const set = (p: Partial<PlanBlock>) => run((f) => { const blk = f.targets.find((y) => y.id === x.id)?.blocks?.find((k) => k.id === b.id); if (blk) Object.assign(blk, p) })
  return (
    <div className="night-edit" data-testid="night-row-edit">
      <NumberField label={t('seq.insp.seconds')} value={b.exposure_s} min={0.001} max={3600} disabled={off} onSet={(v) => set({ exposure_s: v })} />
      <NumberField label={t('seq.insp.frames')} value={b.count} min={1} max={100000} disabled={off} onSet={(v) => set({ count: Math.round(v) })} />
      <NumberField label={t('seq.insp.gain')} value={b.gain ?? gain?.value ?? 0} min={gain?.min ?? 0} max={gain?.max ?? 10000} disabled={off || !gain} onSet={(v) => set({ gain: v })} />
      <button type="button" data-testid="night-row-remove" disabled={off || only} onClick={() => run((f) => { const y = f.targets.find((k) => k.id === x.id); if (y) y.blocks = (y.blocks ?? []).filter((k) => k.id !== b.id) })}>{t('seq.night.remove_filter')}</button>
      {!gain && <p className="hint-text" data-why="">{t('plan.why.no_gain')}</p>}
    </div>
  )
}

export function Night({ c }: { c: PanelCtx }) {
  const p = usePlans()
  const view = useTreeView()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  useEffect(() => { startPlans() }, [])
  useRunSync(c.status)
  const planDoc = p.doc
  const doc = treeOf(planDoc)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<Problem | null>(null)
  const [picking, setPicking] = useState<{ replace: string | null } | null>(null)
  const run1 = async (m: (f: PlanForm) => void) => { setBusy(true); setErr(null); const r = await editPlan(m); setBusy(false); if (!r.ok) setErr(r.problem) }
  // the picker hands back an id; the target is added by the one add-target path (the box resolves the id, ADR 0070), saved on the box at once
  const addPicked = async (id: string, name: string) => { const replace = picking?.replace ?? undefined; setPicking(null); setBusy(true); setErr(null); const r = await useObject(id, name, 'add', replace); setBusy(false); if (!r.ok) setErr(r.problem) }
  // a phone reads the night and edits nothing (K9): the editing controls are not drawn, the Run screen's bar and More say where to edit
  const ro = c.phone
  const addBtn = ro ? null : <button type="button" data-testid="night-add-target" disabled={busy || p.conflict || !!lockWhy(c.phone, true)} onClick={() => setPicking({ replace: null })}>{t('seq.night.add_target')}</button>
  const picker = picking ? <PickMap status={c.status} phone={c.phone} onPick={(id, name) => void addPicked(id, name)} onClose={() => setPicking(null)} replacing={!!picking.replace} /> : null
  const strip = <section className="night-strip" data-testid="night-strip" aria-label={t('seq.night.strip')}><Tonight c={c} /></section>
  if (!planDoc || !doc) return <div className="night" data-testid="night">{strip}<SequenceTree c={c} bare />{addBtn && <div className="night-tail">{addBtn}</div>}{picker}</div>
  const marks = marksOf(doc, c.status)
  const run = liveRunOf(c.status)
  // frames the journal holds per step (`status.plan_run.frames`, the rounds added up), while this plan's run goes
  const done = new Map((c.status?.plan_run && c.status.plan_run.plan_id === planDoc?.id ? c.status.plan_run.frames ?? [] : []).map((f) => [f.node, f.done]))
  const modes = ['targets', 'steps'] as const
  return (
    <div className="night" data-testid="night" data-plan={planDoc.id} data-mode={view.mode} data-run={run ? '' : undefined}>
      <div className="night-head">
        <p className="plan-name-line" data-testid="seq-plan-name">{t('plan.list.plan', { name: planDoc.name })}</p>
        {!ro && <div className="night-switch" role="group" aria-label={t('seq.night.view')}>
          {modes.map((m) => <button key={m} type="button" data-testid={`night-mode-${m}`} aria-pressed={view.mode === m} onClick={() => setMode(m)}>{t(`seq.night.mode_${m}`)}</button>)}
        </div>}
      </div>
      {strip}
      {picker}
      {view.mode === 'steps' && !ro
        ? <SequenceTree c={c} bare />
        : (
          <>
            <Lines area="start" nodes={doc.start} planDoc={planDoc} selected={view.selected} />
            {doc.targets.length === 0 && <p className="hint-text" data-testid="seq-empty-targets">{t('seq.tree.no_targets')}</p>}
            {doc.targets.map((n) => {
              const mark = marks.get(n.id)
              const rows = filterRows(n)
              const tot = targetTotals(n)
              const ct = checkTarget(check, n.id)
              const issues = checkIssues(check, n.id)
              const sel = p.target?.id === n.id
              const off = n.disabled === true
              const tg = planDoc.form.targets.find((y) => y.id === n.id) ?? null
              const locked = busy || p.conflict || !!lockWhy(c.phone, true) || !tg || !!tg.detached || !!runLockedWhy(tg, p)
              return (
                <section key={n.id} className="night-card night-target" data-testid="night-target" data-target={n.id} data-mark={mark} data-selected={sel ? '' : undefined} data-off={off ? '' : undefined} aria-label={nodeLine(n)}>
                  <div className="night-target-head">
                    <button type="button" className="night-line night-name" data-testid="night-target-pick" onClick={() => pickNode(planDoc, n.id)}>{nodeLine(n)}</button>
                    {tot.frames > 0 && <span className="seq-chip" data-testid="seq-totals">{t('seq.tree.totals', { count: tot.frames, ...hm(tot.seconds) })}</span>}
                    {mark && <span className="seq-mark" data-testid="seq-mark" data-mark={mark}>{t(`seq.mark.${mark}`)}</span>}
                    {off && <span className="seq-chip">{t('seq.tree.off')}</span>}
                    {!ro && <button type="button" className="night-add" data-testid="night-target-choose" disabled={locked} aria-label={t('seq.night.choose_for', { name: nodeLine(n) })} onClick={() => setPicking({ replace: n.id })}>{t('seq.night.choose_short')}</button>}
                    {!ro && <button type="button" className="night-add" data-testid="night-target-remove" disabled={locked} aria-label={t('seq.night.remove_target', { name: nodeLine(n) })} onClick={() => void run1(edits.remove(n.id))}>{t('seq.night.remove_target_short')}</button>}
                    {issues.length > 0 && <span className="night-warn-n" data-testid="night-warn-n" data-blocking={issues.some((i) => i.blocking) ? '' : undefined}>{t('seq.night.warnings', { count: issues.length })}</span>}
                  </div>
                  <ul className="night-rows">{rows.map((r) => (
                    <li key={r.id}>
                      <button type="button" className="night-line night-row" data-testid="night-row" data-node={r.id} data-selected={view.selected === r.id ? '' : undefined} onClick={() => pickNode(planDoc, r.id)}>
                        <span className="night-filter">{r.filter || t('seq.night.no_filter')}</span>
                        <span>{t('seq.node.expose', { count: r.count, seconds: String(Math.round(r.seconds * 100) / 100) })}</span>
                        {done.has(r.id) && <span className="seq-chip" data-testid="night-row-done" data-done={done.get(r.id)}>{t('seq.night.row_done', { done: done.get(r.id) ?? 0, count: r.count })}</span>}
                        {r.gain != null && <span className="seq-chip">{t('seq.chip.gain', { gain: String(r.gain) })}</span>}
                      </button>
                      {!ro && tg && view.selected === r.id && <RowEditor x={tg} nodeId={r.id} status={c.status} off={locked} only={rows.length <= 1} run={(m) => void run1(m)} />}
                    </li>
                  ))}</ul>
                  {!ro && <div className="btnrow"><button type="button" data-testid="night-add-filter" disabled={locked || (tg?.blocks?.length ?? 0) >= 12} onClick={() => void run1((f) => { const y = f.targets.find((k) => k.id === n.id); if (y) { const last = y.blocks?.[y.blocks.length - 1]; y.blocks = [...(y.blocks ?? []), { id: '', enabled: true, filter: '', exposure_s: last?.exposure_s || 120, count: last?.count ?? 20, gain: last?.gain ?? null }] } })}>{t('seq.night.add_filter')}</button></div>}
                  {ct && ct.frames_total > 0 && (
                    <div className="night-progress" data-testid="night-progress" role="progressbar" aria-valuemin={0} aria-valuemax={ct.frames_total} aria-valuenow={ct.frames_done} aria-label={t('seq.night.progress', { done: ct.frames_done, total: ct.frames_total })}>
                      <span style={{ width: `${Math.min(100, (100 * ct.frames_done) / ct.frames_total)}%` }} />
                      <small>{t('seq.night.progress', { done: ct.frames_done, total: ct.frames_total })}</small>
                    </div>
                  )}
                  <Issues issues={issues} testid="night-target-issues" />
                </section>
              )
            })}
            {addBtn && <div className="night-tail">{addBtn}</div>}
            <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
            <Lines area="end" nodes={doc.end} planDoc={planDoc} selected={view.selected} />
            <Lines area="triggers" nodes={doc.triggers} planDoc={planDoc} selected={view.selected} />
          </>
        )}
    </div>
  )
}
