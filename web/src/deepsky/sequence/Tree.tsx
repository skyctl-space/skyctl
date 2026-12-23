import { useEffect } from 'react'
import { t } from '../../i18n'
import { setSelection } from '../../shell/selection'
import type { PanelCtx } from '../../shell/types'
import { selectTarget, startPlans, usePlans, type PlanDoc } from '../plan/api'
import { useRunSync } from '../plan/run'
import { TargetDisc } from '../TargetDisc'
import { hm, liveRunOf, marksOf, nodeChips, nodeLine, selectNode, setOpen, targetOfNode, targetTotals, targetTriggers, triggerLine, treeOf, useTreeView, type Mark, type TreeNode } from './model'
import './sequence.css'

/**
 * The Sequence tree (`ds.sequence_tree`, docs/project/deep-sky/sequencer.md): the document the box compiled from the plan, in its three areas (Start, Targets, End)
 * and the triggers of the whole night, one line a step. The running target is marked from `status.plan_run`, the ones before it visited, the ones after it waiting,
 * and the one a restart cut as interrupted. It is read only here: the plan is edited in the Target form, and a node's own settings in the Inspector.
 */
const TARGET_KINDS = ['target']

function Row({ n, parent, depth, marks, selected, view, planDoc }: { n: TreeNode; parent?: TreeNode; depth: number; marks: Map<string, Mark>; selected: string | null; view: ReturnType<typeof useTreeView>; planDoc: PlanDoc }) {
  const isTarget = TARGET_KINDS.includes(n.kind)
  const kids = [...(n.children ?? []), ...(isTarget ? targetTriggers(n) : [])]
  const mark = isTarget ? marks.get(n.id) : undefined
  const inTarget = isTarget ? n.id : targetOfNode(planDoc, n.id)?.id
  const hot = mark === 'running' || mark === 'interrupted'
  const open = view.open[n.id] ?? (isTarget ? hot || n.id === selected : true)
  const line = n.kind.startsWith('trigger_') ? triggerLine(n) : nodeLine(n, parent)
  const sel = view.selected === n.id
  const totals = isTarget ? targetTotals(n) : null
  const pick = () => {
    selectNode(n.id)
    const x = targetOfNode(planDoc, n.id)
    if (x) { selectTarget(x.id); setSelection('plan', x.object.id) }
  }
  return (
    <li role="treeitem" aria-level={depth} aria-selected={sel} aria-expanded={kids.length ? open : undefined} data-testid="seq-node" data-node={n.id} data-kind={n.kind} data-mark={mark} data-target={inTarget ?? undefined}>
      <div className="seq-row" data-selected={sel ? '' : undefined}>
        {kids.length > 0
          ? <button type="button" className="seq-toggle" data-testid="seq-toggle" aria-expanded={open} aria-label={open ? t('seq.tree.hide', { name: line }) : t('seq.tree.show', { name: line })} onClick={() => setOpen(n.id, !open)}><span aria-hidden="true">{open ? '\u25be' : '\u25b8'}</span></button>
          : <span className="seq-toggle-gap" aria-hidden="true" />}
        <button type="button" className="seq-pick" data-testid="seq-pick" onClick={pick}>
          {isTarget && <TargetDisc n={(treeOf(planDoc)?.targets.findIndex((x) => x.id === n.id) ?? 0) + 1} />}
          <span className="seq-line">{line}</span>
          {nodeChips(n).map((c) => <span key={c} className="seq-chip">{c}</span>)}
          {totals && totals.frames > 0 && <span className="seq-chip" data-testid="seq-totals">{t('seq.tree.totals', { count: totals.frames, ...hm(totals.seconds) })}</span>}
          {mark && <span className="seq-mark" data-testid="seq-mark" data-mark={mark}>{t(`seq.mark.${mark}`)}</span>}
          {n.disabled === true && <span className="seq-chip">{t('seq.tree.off')}</span>}
        </button>
      </div>
      {kids.length > 0 && open && <ul role="group">{kids.map((k) => <Row key={k.id} n={k} parent={n} depth={depth + 1} marks={marks} selected={selected} view={view} planDoc={planDoc} />)}</ul>}
    </li>
  )
}

function Area({ id, nodes, empty, ...rest }: { id: 'start' | 'targets' | 'end' | 'triggers'; nodes: TreeNode[]; empty?: string } & Omit<Parameters<typeof Row>[0], 'n' | 'depth' | 'parent'>) {
  return (
    <section className="seq-area" data-testid={`seq-area-${id}`} aria-label={t(`seq.tree.${id}`)}>
      <h3>{t(`seq.tree.${id}`)}</h3>
      {nodes.length > 0
        ? <ul role="tree" aria-label={t(`seq.tree.${id}`)}>{nodes.map((n) => <Row key={n.id} n={n} depth={1} {...rest} />)}</ul>
        : empty && <p className="hint-text" data-testid={`seq-empty-${id}`}>{empty}</p>}
    </section>
  )
}

/** The tree of the active plan. */
export function SequenceTree({ c, bare }: { c: PanelCtx; bare?: boolean }) {
  const p = usePlans()
  const view = useTreeView()
  useEffect(() => { startPlans() }, [])
  useRunSync(c.status)
  const planDoc = p.doc
  const doc = treeOf(planDoc)
  if (!planDoc) return <p className="hint-text" data-testid="seq-none">{p.loaded ? t('seq.tree.none') : t('seq.tree.loading')}</p>
  if (!doc) return <p className="hint-text" data-testid="seq-no-tree">{t('seq.tree.no_tree')}</p>
  const marks = marksOf(doc, c.status)
  const run = liveRunOf(c.status)
  const shared = { marks, selected: p.target?.id ?? null, view, planDoc }
  return (
    <div className="seq-tree" data-testid="seq-tree" data-plan={planDoc.id} data-run={run ? '' : undefined}>
      {!bare && <p className="plan-name-line" data-testid="seq-plan-name">{t('plan.list.plan', { name: planDoc.name })}</p>}
      <Area id="start" nodes={doc.start} {...shared} />
      <Area id="targets" nodes={doc.targets} empty={t('seq.tree.no_targets')} {...shared} />
      <Area id="end" nodes={doc.end} {...shared} />
      <Area id="triggers" nodes={doc.triggers} {...shared} />
      <p className="hint-text" data-testid="seq-read-only">{run ? t('seq.tree.read_only_run') : t('seq.tree.read_only')}</p>
    </div>
  )
}
