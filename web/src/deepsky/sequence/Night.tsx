import { useEffect, useRef, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { TargetDisc } from '../TargetDisc'
import { setSelection } from '../../shell/selection'
import { goTo } from '../../shell/route'
import type { PanelCtx } from '../../shell/types'
import { serverTime } from '../../timeofday'
import { checkIssues, checkTarget, edits, editPlan, type CheckTarget, type MosaicDoc, restore, runLockedWhy, selectTarget, startPlans, startsOutOfOrder, useCheck, usePlans, type PlanDoc, type PlanTargetDoc, type Problem } from '../plan/api'
import { Menu } from '../plan/Menu'
import { PlanRun } from '../plan/PlanRun'
import { Issues, lockWhy } from '../plan/PlanTargets'
import { useRunSync } from '../plan/run'
import { span, useProgress } from '../review/data'
import { LimitLine } from '../limits/LimitLine'
import { firstWorth, fullDay, useNextNights } from '../limits/NextNights'
import { setAdding } from './back'
import { MiniGrid, countOf } from '../mosaic/PanelGrid'
import { baseId, labelOf, mosaicOf, panelCount, panelSpan, enabledPanels } from '../mosaic/model'
import { PanelsOnPhone } from '../mosaic/PanelsCard'
import { filterRows, hm, liveRunOf, marksOf, selectNode, setMode, targetOfNode, treeOf, useTreeView } from './model'
import { Inspector, paneOf } from './Inspector'
import { Strip } from './Strip'
import { FilterBadge } from './TargetPane'
import { SequenceTree } from './Tree'
import { endLine, nightLine, startLine } from './words'
import './sequence.css'

/**
 * The Night (`ds.sequence_tree`, docs/project/deep-sky/sequencer/, approved 2026-12-23): the night as ONE document: the night strip, Start, a card a target (a row per
 * filter with its progress and goal), End and All night, each step said in one sentence. A row or a step only selects; the Inspector is the ONLY editor of exposures, goals,
 * starts and rules. Here only the order (drag, or the row menu), on or off and Remove. *Every step* shows the same night as the box's tree.
 */
function pick(planDoc: PlanDoc, id: string) {
  selectNode(id)
  const x = targetOfNode(planDoc, id)
  if (x) { selectTarget(x.id); setSelection('plan', x.object.id) }
}

/** "6 panels · P1 to P5 tonight, P6 the next night · panel after panel", as far as the box's model night knows. */
function mosaicLine(mz: MosaicDoc, ct: CheckTarget | null): string {
  const on = enabledPanels(mz)
  const tonight = on.filter((q) => panelSpan(ct, q.id)?.done)
  const rest = on.filter((q) => !panelSpan(ct, q.id)?.done)
  const count = countOf(mz)
  const visit = t(mz.visit === 'round_each' ? 'mosaic.visit_round_low' : 'mosaic.visit_panel_low')
  if (!ct?.panels) return t('mosaic.line_plain', { count, visit })
  if (!rest.length) return t('mosaic.line_all', { count, visit })
  if (!tonight.length) return t('mosaic.line_none', { count, visit })
  const range = (l: typeof on) => (l.length === 1 ? labelOf(l[0]) : t('mosaic.range', { from: labelOf(l[0]), to: labelOf(l[l.length - 1]) }))
  return t('mosaic.line_some', { count, tonight: range(tonight), rest: range(rest), visit })
}
type Badge = 'now' | 'done' | 'planned' | 'needs' | 'skipped' | 'off' | 'not_tonight'

/** A target the Moon leaves out tonight says the first night it has hours. */
function FirstNight({ plan, target }: { plan: PlanDoc; target: string }) {
  const first = firstWorth(useNextNights(plan, target))
  return first ? <span className="night-window" data-testid="night-first">{t('limits.first_night', { date: fullDay(first.date) })}</span> : null
}

/** `overlay`: the Inspector opens over the Night (two nights side by side have no column for it). */
export function Night({ c, overlay }: { c: PanelCtx; overlay?: boolean }) {
  const p = usePlans()
  const view = useTreeView()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  useEffect(() => { startPlans(); setAdding(false) }, [])
  useRunSync(c.status)
  const planDoc = p.doc
  const doc = treeOf(planDoc)
  const progress = useProgress(planDoc?.id ?? null, `${planDoc?.rev ?? 0}|${c.status?.filter_plan?.frames_done ?? 0}`)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<Problem | null>(null)
  const [removed, setRemoved] = useState<{ before: PlanDoc; name: string } | null>(null)
  const [drag, setDrag] = useState<{ id: string; over: number } | null>(null)
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!removed) return
    const h = window.setTimeout(() => setRemoved(null), 10_000)
    return () => window.clearTimeout(h)
  }, [removed])
  // a phone reads the night and edits nothing (K9)
  const ro = c.phone
  // an iPad held upright has no column beside the Night: the Inspector of what was tapped is a sheet inside the panel (sequencer page 12)
  const sheet = (overlay || (c.size === 'tablet' && c.orientation === 'portrait')) && view.selected ? (
    <div className="night-sheet" data-testid="night-sheet" role="dialog" aria-label={t('deepsky.p_inspector')} data-scrolls="">
      <button type="button" className="night-sheet-close" data-testid="night-sheet-close" onClick={() => selectNode(null)}>{t('seq.night.close')}</button>
      <Inspector c={c} />
    </div>
  ) : null
  const add = () => { setAdding(true); goTo('#/plan') }
  const addBtn = ro ? null : <button type="button" className="night-add" data-testid="night-add-target" disabled={p.conflict || !!lockWhy(c.phone, true)} onClick={add}>{t('seq.night.add_target')}</button>
  if (!planDoc || !doc) return <div className="night" data-testid="night"><Strip c={c} /><SequenceTree c={c} bare />{addBtn && <div className="night-tail">{addBtn}</div>}</div>
  const marks = marksOf(doc, c.status)
  const run = liveRunOf(c.status)
  // frames the journal holds per step (`status.plan_run.frames`, the rounds added up), while this plan's run goes
  // a mosaic's steps are one per panel: their frames add up on the plan's own step
  const done = new Map<string, number>()
  for (const f of c.status?.plan_run && c.status.plan_run.plan_id === planDoc.id ? c.status.plan_run.frames ?? [] : []) done.set(baseId(f.node), (done.get(baseId(f.node)) ?? 0) + f.done)
  const targets = planDoc.form.targets
  const save = async (f: (form: PlanDoc['form']) => void, gone?: PlanTargetDoc) => {
    setBusy(true); setErr(null)
    const r = await editPlan(f)
    setBusy(false)
    if (!r.ok) { setErr(r.problem); return }
    if (gone) { if (!p.running) setRemoved({ before: r.before, name: gone.object.name }); setSelection('plan', null); selectNode(null) }
  }
  const undo = async () => { if (!removed) return; setBusy(true); const e = await restore(removed.before); setBusy(false); setRemoved(null); setErr(e) }
  const lockedAt = (i: number) => !!targets[i] && !!runLockedWhy(targets[i], p)
  // drag by the handle (mouse or touch): the card under the pointer is where it goes
  const overOf = (y: number) => {
    const cards = [...(list.current?.querySelectorAll('[data-testid="night-target"]') ?? [])]
    const i = cards.findIndex((el) => y < el.getBoundingClientRect().bottom)
    return i < 0 ? cards.length - 1 : i
  }
  const tot = check?.totals
  const selectedPane = paneOf(doc, view.selected, !!view.selected && !!targetOfNode(planDoc, view.selected))
  const step = (id: 'start' | 'end' | 'night', name: string, line: string) => (
    <button type="button" className="night-card night-step" data-testid={`night-${id === 'night' ? 'triggers' : id}`} data-selected={selectedPane === id ? '' : undefined} onClick={() => selectNode(id)}>
      <b>{name}</b><span>{line}</span>
    </button>
  )
  return (
    <div className="night" data-testid="night" data-plan={planDoc.id} data-mode={view.mode} data-run={run ? '' : undefined}>
      <div className="night-head">
        {tot && <span className="hint-text" data-testid="night-totals">{targets.some((x) => mosaicOf(x) && x.enabled !== false)
          ? t('mosaic.totals', { targets: targets.filter((x) => x.enabled !== false).length, panels: targets.filter((x) => x.enabled !== false).reduce((n, x) => n + panelCount(x), 0), ...hm(tot.exposure_s) })
          : t('seq.night.totals', { count: tot.targets, frames: tot.frames, ...hm(tot.exposure_s) })}</span>}
      </div>
      <PlanRun c={c} />
      {ro && <PanelsOnPhone c={c} />}
      <Strip c={c} />
      {removed && <p className="hint-text" role="status" data-testid="plan-removed">{t('plan.removed', { name: removed.name, plan: planDoc.name })}{' '}<button type="button" data-testid="plan-undo-remove" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>}
      <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
      {view.mode === 'steps' && !ro
        ? <SequenceTree c={c} bare />
        : (
          <>
            {step('start', t('seq.tree.start'), startLine(planDoc, check, c.status))}
            {targets.length === 0 && <p className="hint-text" data-testid="seq-empty-targets">{t('seq.tree.no_targets')}</p>}
            <div className="night-targets" ref={list}>
              {/* from the form: the box's tree leaves out what is switched off, and it must stay here to be switched on again */}
              {targets.map((target, i) => {
                const n = doc.targets.find((x) => x.id === target.id) ?? { id: target.id, kind: 'target' }
                const mz = mosaicOf(target)
                const rows = n.children && !mz ? filterRows(n) : (target.blocks ?? []).filter((b) => b.enabled !== false).map((b) => ({ id: `${target.id}.${b.id}.expose`, filter: b.filter ?? '', count: b.count * (target.rounds ?? 1), seconds: b.exposure_s, gain: b.gain ?? null }))
                const mark = marks.get(n.id)
                const ct = checkTarget(check, n.id)
                const issues = checkIssues(check, n.id)
                const sel = selectedPane === 'target' || selectedPane === null ? p.target?.id === n.id : false
                const off = target.enabled === false
                const badge: Badge = mark === 'running' ? 'now' : mark === 'done' ? 'done' : mark === 'interrupted' ? 'needs' : off ? 'off' : ct?.status === 'skipped' ? (ct.reason?.startsWith('moon') ? 'not_tonight' : 'skipped') : 'planned'
                const name = target.object.name
                const locked = !!runLockedWhy(target, p) || !!target.detached
                const kept = progress.find((x) => x.id === n.id)
                const catalogue = target.object.id.startsWith('dso:') ? target.object.id.slice(4) : null
                return (
                  <section key={n.id} className="night-card night-target" data-testid="night-target" data-target={n.id} data-mark={mark} data-selected={sel ? '' : undefined} data-off={off ? '' : undefined} data-over={drag && drag.over === i && drag.id !== n.id ? '' : undefined} aria-label={name}>
                    <div className="night-target-head">
                      {!ro && <span className="night-grip" data-testid="night-grip" aria-hidden="true" data-off={locked ? '' : undefined}
                        onPointerDown={(e) => { if (locked || busy) return; e.currentTarget.setPointerCapture(e.pointerId); setDrag({ id: n.id, over: i }) }}
                        onPointerMove={(e) => { if (drag) { const over = overOf(e.clientY); if (over !== drag.over) setDrag({ ...drag, over }) } }}
                        onPointerUp={(e) => { if (!drag) return; const over = overOf(e.clientY); setDrag(null); if (over !== i && !lockedAt(over)) void save(edits.moveTo(drag.id, over)) }}
                        onPointerCancel={() => setDrag(null)}>{'\u2261'}</span>}
                      <TargetDisc n={i + 1} />
                      <button type="button" className="night-line night-name" data-testid="night-target-pick" onClick={() => pick(planDoc, n.id)}><b>{name}</b>{catalogue && catalogue !== name && <small>{mz ? t('mosaic.catalogue', { catalogue, columns: String(mz.columns), rows: String(mz.rows) }) : catalogue}</small>}{mz && !(catalogue && catalogue !== name) && <small>{t('mosaic.chip_grid', { columns: String(mz.columns), rows: String(mz.rows) })}</small>}</button>
                      <span className={`badge${badge === 'now' ? ' night-now' : badge === 'done' ? ' ok' : badge === 'needs' || badge === 'skipped' ? ' warn' : ''}`} data-testid="night-badge">{badge === 'not_tonight' ? t('limits.not_tonight') : t(`seq.badge.${badge}`)}</span>
                      {badge === 'not_tonight' && <FirstNight plan={planDoc} target={n.id} />}
                      {mark && <span className="sr-only" data-testid="seq-mark" data-mark={mark}>{t(`seq.mark.${mark}`)}</span>}
                      {ct?.start && ct.end && <span className="night-window" data-testid="night-window">{t('plan.list.window', { start: serverTime(ct.start.t_local), end: serverTime(ct.end.t_local) })}</span>}
                      {issues.length > 0 && <span className="night-warn-n" data-testid="night-warn-n" data-blocking={issues.some((x) => x.blocking) ? '' : undefined}>{t('seq.night.warnings', { count: issues.length })}</span>}
                      {!ro && (
                        <Menu label={t('seq.night.target_menu', { name })} text={'\u22ef'} testid="night-target-menu" className="night-more" width={220}>{(close) => (
                          <div className="plan-actions-list">
                            <button type="button" role="menuitem" data-testid="plan-up" disabled={busy || locked || i <= 0 || lockedAt(i - 1)} onClick={() => { close(); void save(edits.move(n.id, -1)) }}>{t('plan.row.up')}</button>
                            <button type="button" role="menuitem" data-testid="plan-down" disabled={busy || locked || i >= targets.length - 1} onClick={() => { close(); void save(edits.move(n.id, 1)) }}>{t('plan.row.down')}</button>
                            <button type="button" role="menuitem" data-testid="plan-sort" disabled={busy || !startsOutOfOrder(targets)} onClick={() => { close(); void save(edits.sortByStart()) }}>{t('plan.row.sort')}</button>
                            <button type="button" role="menuitemcheckbox" aria-checked={!off} data-testid="plan-enable" disabled={busy || locked} onClick={() => { close(); void save(edits.enable(n.id, off)) }}>{t(off ? 'seq.night.turn_on' : 'seq.night.turn_off')}</button>
                            <button type="button" role="menuitem" data-testid="plan-remove" disabled={busy || locked} onClick={() => { close(); void save(edits.remove(n.id), target) }}>{t('plan.card.remove')}</button>
                            {locked && <p className="hint-text" data-why="">{runLockedWhy(target, p) ?? t('plan.why.detached')}</p>}
                          </div>
                        )}</Menu>
                      )}
                    </div>
                    <ul className="night-rows">{rows.map((r) => {
                      const got = done.get(r.id) ?? 0
                      const total = mz ? r.count * enabledPanels(mz).length : r.count
                      const goal = target.goal_h?.[r.filter]
                      const before = kept?.nights.reduce((s, x) => s + (x.kept_s[r.filter] ?? 0), 0) ?? 0
                      return (
                        <li key={r.id}>
                          <button type="button" className="night-line night-row" data-testid="night-row" data-node={r.id} data-selected={view.selected === r.id ? '' : undefined} onClick={() => pick(planDoc, r.id)}>
                            <FilterBadge name={r.filter} />
                            <span className="night-bar" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={got} aria-label={t('seq.night.progress', { done: got, total })}><span style={{ width: `${total ? Math.min(100, (100 * got) / total) : 0}%` }} /></span>
                            <span data-testid={done.has(r.id) ? 'night-row-done' : undefined} data-done={done.get(r.id)}>{mz ? t('mosaic.row', { count: r.count, seconds: String(Math.round(r.seconds * 100) / 100) }) : t('seq.night.row', { done: got, count: r.count, seconds: String(Math.round(r.seconds * 100) / 100) })}</span>
                            <span className="night-goal" data-testid="night-row-goal">{goal ? t('seq.night.goal', { hours: String(goal) }) : ''}{goal && before ? <span className="sr-only">{t('seq.insp.goal_kept', { time: span(before) })}</span> : null}</span>
                          </button>
                        </li>
                      )
                    })}</ul>
                    <LimitLine check={check} target={target} testid="night-target-limit" />
                    {mz && <p className="night-mosaic" data-testid="night-mosaic"><MiniGrid m={mz} done={(id) => !!panelSpan(ct, id)?.done && badge === 'done'} />{' '}{mosaicLine(mz, ct)}</p>}
                    <Issues issues={issues} testid="night-target-issues" />
                  </section>
                )
              })}
            </div>
            {addBtn && <div className="night-tail">{addBtn}</div>}
            {step('end', t('seq.tree.end'), endLine(planDoc, check))}
            {step('night', t('seq.tree.triggers'), nightLine(planDoc, c.status))}
          </>
        )}
      {!ro && <button type="button" className="linklike night-steps" data-testid={view.mode === 'steps' ? 'night-mode-targets' : 'night-mode-steps'} onClick={() => setMode(view.mode === 'steps' ? 'targets' : 'steps')}>{t(view.mode === 'steps' ? 'seq.night.mode_targets' : 'seq.night.mode_steps')}</button>}
      {sheet}
    </div>
  )
}
