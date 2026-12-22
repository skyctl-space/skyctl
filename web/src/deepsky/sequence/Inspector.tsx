import { useEffect, useState } from 'react'
import type { Status } from '../../api'
import { FilterPick } from '../../components/FilterPick'
import { ErrorLine, Field, Switch } from '../../components/ui'
import { t, tr } from '../../i18n'
import { serverTime, serverTimes } from '../../timeofday'
import type { PanelCtx } from '../../shell/types'
import { Term } from '../../components/Term'
import { Blocks } from '../capture/Blocks'
import { Centre } from '../capture/Centre'
import type { Core } from '../capture/model'
import { NumberField } from '../capture/NumberField'
import { StartEnd, TimeField } from '../capture/PlanSettings'
import { useExposureMode } from '../../exposureMode'
import { goTo } from '../../shell/route'
import { setSelection } from '../../shell/selection'
import { useCard } from '../../sky/skyCard'
import { Curve } from '../plan/TargetCard'
import { checkIssues, checkTarget, edits, editPlan, restore, runLockedWhy, startPlans, undoRunEdit, useCheck, useObject, usePlans, type CheckDoc, type PlanDoc, type PlanTargetDoc, type Problem } from '../plan/api'
import { PickMap } from '../PickMap'
import { Conflict, Issues, lockWhy } from '../plan/PlanTargets'
import { useRunSync } from '../plan/run'
import { advancedFields, allNightFields, clockOf, specOf, type Field as FieldSpec, type Spec } from './inspect'
import { PRESETS, presetBlocks, presetMissing, type PresetId } from './presets'
import { findNode, nodeLine, selectNode, selectedNode, targetOfNode, treeOf, triggerLine, useTreeView, type TreeNode } from './model'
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

export function Control({ f, doc, status, off, onEdit }: { f: FieldSpec; doc: PlanDoc; status: Status | null; off: boolean; onEdit: (mutate: (form: PlanDoc['form']) => void) => void }) {
  const form = doc.form
  const missing = f.needs === 'gain' ? (status?.camera?.controls.some((x) => x.id === 'gain') ? null : t('plan.why.no_gain'))
    : f.needs === 'focuser' ? (status?.focuser ? null : t('plan.why.no_focuser'))
    : f.needs === 'dither' ? (!status?.mount ? t('deepsky.dither_no_mount') : status.profile !== 'other' && status.profile !== 'deep_sky' ? t('deepsky.dither_profile') : null)
    : f.needs === 'solver' ? (status?.solver?.ready ? null : t('plan.why.no_solver')) : null
  if (missing && f.kind !== 'number') return <div data-testid={`insp-field-${f.id}`}>{f.kind === 'switch' ? <Switch label={f.label} hint={missing} checked={f.get(form)} disabled onChange={() => {}} /> : null}</div>
  switch (f.kind) {
    case 'number':
      return <div data-testid={`insp-field-${f.id}`}><Num f={f} value={f.get(form)} disabled={off || !!missing} why={missing ?? undefined} onSet={(v) => onEdit((fm) => f.set(fm, v))} /></div>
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


/** The built-in presets: choosing one fills the table with its filters (matched to the wheel's names); one the wheel cannot serve is greyed and says which filter it lacks. */
function Presets({ status, target, off, onEdit }: { status: Status | null; target: PlanTargetDoc; off: boolean; onEdit: (m: (f: PlanDoc['form']) => void) => void }) {
  const wheel = status?.filter_wheel?.filters ?? null
  return (
    <div data-testid="insp-presets">
      <Field label={t('seq.insp.preset')}>
        {(id) => (
          <select id={id} data-testid="insp-preset" value="" disabled={off} onChange={(e) => {
            const pid = e.target.value as PresetId
            if (!pid) return
            onEdit((f) => { const x = f.targets.find((y) => y.id === target.id); if (x) x.blocks = presetBlocks(pid, wheel, x.blocks ?? []) })
          }}>
            <option value="">{t('seq.insp.preset_custom')}</option>
            {PRESETS.map((p) => {
              const miss = presetMissing(p.id, wheel)
              const why = !miss ? '' : 'nowheel' in miss ? t('seq.insp.preset_no_wheel') : t('seq.insp.preset_no_filter', { filter: miss.filter })
              return <option key={p.id} value={p.id} disabled={!!miss} data-why={why || undefined}>{why ? `${t(`seq.insp.preset_${p.id}`)} (${why})` : t(`seq.insp.preset_${p.id}`)}</option>
            })}
          </select>
        )}
      </Field>
    </div>
  )
}

/** The target's place in the plan, edited here and nowhere else (the rows and cards only select): on or off, earlier or later, its note and sky angle, and Remove (which the Inspector can undo). */
function InPlanEdit({ doc, target, off, onRemoved, onProblem }: { doc: PlanDoc; target: PlanTargetDoc; off: boolean; onRemoved: (before: PlanDoc, name: string) => void; onProblem: (p: Problem | null) => void }) {
  const p = usePlans()
  const list = doc.form.targets
  const n = list.findIndex((x) => x.id === target.id)
  const prevLocked = n > 0 && !!runLockedWhy(list[n - 1], p)
  const save = async (f: ReturnType<(typeof edits)['note']>, removed = false) => {
    onProblem(null)
    const r = await editPlan(f)
    if (!r.ok) { onProblem(r.problem); return }
    if (removed) { if (!p.running) onRemoved(r.before, target.object.name); setSelection('plan', null); selectNode(null) }
  }
  const angle = target.framing?.angle_deg ?? null
  const setAngle = (v: number | null) => void save(edits.angle(target.id, v === null ? null : ((Math.round(v * 10) / 10) % 360 + 360) % 360))
  const timed = list.some((x) => x.start?.rule === 'at_time')
  return (
    <div className="plan-in" data-testid="insp-in-plan">
      <Switch label={t('seq.insp.target_on')} checked={target.enabled !== false} disabled={off} onChange={(on) => void save(edits.enable(target.id, on))} />
      <div className="btnrow">
        <button type="button" data-testid="plan-up" disabled={off || n <= 0 || prevLocked} onClick={() => void save(edits.move(target.id, -1))}>{t('plan.row.up')}</button>
        <button type="button" data-testid="plan-down" disabled={off || n < 0 || n >= list.length - 1} onClick={() => void save(edits.move(target.id, 1))}>{t('plan.row.down')}</button>
        <button type="button" data-testid="plan-sort" disabled={off || !timed} onClick={() => void save(edits.sortByStart())}>{t('plan.row.sort')}</button>
      </div>
      <label className="plan-note">
        <span>{t('plan.card.note')}</span>
        <input key={`${target.id}-${target.note ?? ''}`} type="text" maxLength={200} defaultValue={target.note ?? ''} disabled={off} data-testid="plan-card-note"
          onBlur={(e) => { if (e.currentTarget.value !== (target.note ?? '')) void save(edits.note(target.id, e.currentTarget.value)) }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
      </label>
      <div className="plan-angle" role="group" aria-label={t('plan.card.angle')}>
        <span>{t('plan.card.angle')}</span>
        <button type="button" aria-label={t('plan.card.angle_less')} disabled={off} data-testid="plan-angle-less" onClick={() => setAngle((angle ?? 0) - 1)}>{'\u2212'}</button>
        <input key={`${target.id}-${angle ?? ''}`} type="text" inputMode="decimal" size={6} defaultValue={angle ?? ''} placeholder={t('plan.card.angle_none')} disabled={off} data-testid="plan-card-angle"
          onBlur={(e) => { const s = e.currentTarget.value.trim(); if (s === '') { if (angle !== null) setAngle(null); return } const v = Number(s.replace(',', '.')); if (Number.isFinite(v) && v !== angle) setAngle(v) }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
        <button type="button" aria-label={t('plan.card.angle_more')} disabled={off} data-testid="plan-angle-more" onClick={() => setAngle((angle ?? 0) + 1)}>{'+'}</button>
      </div>
      <div className="btnrow"><button type="button" data-testid="plan-remove" disabled={off} onClick={() => void save(edits.remove(target.id), true)}>{t('plan.card.remove')}</button></div>
    </div>
  )
}

/** A target's Inspector: tonight's curve, a preset, the exposure table, the start and the end; everything else is behind ONE Advanced fold whose closed line says what is inside. */
function TargetBody({ c, doc, target, off, check, onProblem, onRemoved }: { c: PanelCtx; doc: PlanDoc; target: PlanTargetDoc; off: boolean; check: CheckDoc | null; onProblem: (p: Problem | null) => void; onRemoved: (before: PlanDoc, name: string) => void }) {
  const status = c.status
  const card = useCard(target.object.id)
  const [mode] = useExposureMode()
  const info = checkTarget(check, target.id)
  const v = card && card.s === 'ok' ? card.a.visibility : null
  const nowS = status?.server_time_unix_ms ? status.server_time_unix_ms / 1000 : null
  const core: Core = {
    planned: true, target, form: doc.form, name: target.object.name, named: false, setName: () => {},
    edit: async (f) => { const r = await editPlan((fm) => { const x = fm.targets.find((y) => y.id === target.id); if (x) f(x, fm) }); const pr = r.ok ? null : r.problem; onProblem(pr); return pr },
  }
  const onEdit = (m: (f: PlanDoc['form']) => void) => void editPlan(m).then((r) => onProblem(r.ok ? null : r.problem))
  const idle = !status || status.capture.state === 'idle'
  const still = mode === 'long' && !!status?.camera?.manual_exposure
  const adv = advancedFields(target)
  const [picking, setPicking] = useState(false)
  const choose = async (id: string, name: string) => { setPicking(false); const r = await useObject(id, name, 'add', target.id); onProblem(r.ok ? null : r.problem) }
  return (
    <div className="tform" data-testid="insp-target">
      {picking && <PickMap status={status} phone={c.phone} onPick={(id, name) => void choose(id, name)} onClose={() => setPicking(false)} replacing />}
      {v && <Curve v={v} minAlt={target.constraints?.min_alt_deg ?? v.limit_deg} band={info?.start && info.end ? [info.start.t, info.end.t] : null} startAt={target.start?.rule === 'at_time' && info?.start ? info.start.t : null} nowS={nowS} tz={status?.server_tz?.name} />}
      <div className="btnrow"><button type="button" data-testid="insp-choose" disabled={off} onClick={() => setPicking(true)}>{t('seq.insp.choose_on_map')}</button><button type="button" data-testid="insp-show-plan" onClick={() => { setSelection('plan', target.object.id); goTo('#/plan') }}>{t('seq.insp.show_in_plan')}</button></div>
      <Presets status={status} target={target} off={off} onEdit={onEdit} />
      <Blocks status={status} core={core} locked={off} idle />
      <StartEnd core={core} off={off} />
      <InPlanEdit doc={doc} target={target} off={off} onRemoved={onRemoved} onProblem={onProblem} />
      <details className="seq-advanced" data-testid="insp-advanced">
        <summary>{t('seq.insp.advanced')}<small data-testid="insp-advanced-list">{t('seq.insp.advanced_list')}</small></summary>
        <p className="ds-facts"><Term id="dither" /></p>
        {adv.map((f) => <Control key={`${target.id}-${f.id}`} f={f} doc={doc} status={status} off={off} onEdit={onEdit} />)}
        <p className="hint-text" data-testid="ds-af-note">{t('plan.autofocus_note')}</p>
        <Centre status={status} idle={idle} still={still} />
      </details>
    </div>
  )
}

/** What holds for the whole night (shown with its All night steps): autofocus every N frames for every target and the default for a failing step. */
function AllNight({ doc, status, off, onEdit }: { doc: PlanDoc; status: Status | null; off: boolean; onEdit: (m: (f: PlanDoc['form']) => void) => void }) {
  return (
    <details className="seq-advanced" data-testid="insp-advanced" open>
      <summary>{t('seq.insp.advanced')}<small data-testid="insp-advanced-list">{t('seq.insp.advanced_all_list')}</small></summary>
      <p className="ds-facts"><Term id="night-flip" /></p>
      {allNightFields().map((f) => <Control key={f.id} f={f} doc={doc} status={status} off={off} onEdit={onEdit} />)}
    </details>
  )
}

/** Why the selected step runs, waits or is skipped: the lines of the model night about this node, else the target's own status, and the check's words about the target. */
function Why({ node, target, check }: { node: TreeNode; target: PlanTargetDoc | null; check: CheckDoc | null }) {
  if (!check) return <p className="hint-text" data-testid="insp-why-loading">{t('plan.dry.loading')}</p>
  const lines = (check.timeline ?? []).filter((l) => l.node_id === node.id)
  const info = target ? checkTarget(check, target.id) : null
  const issues = target && node.kind === 'target' ? checkIssues(check, target.id) : []
  return (
    <div data-testid="insp-why">
      {lines.length > 0 && <ol className="dry-lines" data-testid="insp-why-lines">{lines.map((l, i) => <li key={`${l.t}-${i}`} data-guess={l.guess ? '' : undefined}><time className="dry-time">{serverTime(l.t_local)}</time><span className="dry-text">{serverTimes(tr(l.key, l.params, l.text))}</span>{l.guess && <span className="dry-guess" title={t('plan.dry.guess_why')}>{t('plan.dry.guess')}</span>}</li>)}</ol>}
      {info && node.kind === 'target' && <p data-testid="insp-why-status">{t(`seq.insp.status_${info.status}`)}{info.start && info.end ? ` ${t('plan.list.window', { start: serverTime(info.start.t_local), end: serverTime(info.end.t_local) })}` : ''}</p>}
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
  const [removed, setRemoved] = useState<{ before: PlanDoc; name: string } | null>(null)
  useEffect(() => { startPlans() }, [])
  useEffect(() => { setErr(null) }, [view.selected])
  useEffect(() => {
    if (!removed) return
    const h = window.setTimeout(() => setRemoved(null), 10_000)
    return () => window.clearTimeout(h)
  }, [removed])
  useRunSync(c.status)
  const doc = p.doc
  const tree = treeOf(doc)
  const node = findNode(tree, view.selected ?? selectedNode())
  const undoRemove = async () => {
    if (!removed) return
    setBusy(true)
    const e = await restore(removed.before)
    setBusy(false)
    setRemoved(null); setErr(e)
  }
  const removedNote = removed && doc ? <p className="hint-text" role="status" data-testid="plan-removed">{t('plan.removed', { name: removed.name, plan: doc.name })}{' '}<button type="button" data-testid="plan-undo-remove" disabled={busy} onClick={() => void undoRemove()}>{t('plan.undo')}</button></p> : null
  if (!doc) return <p className="hint-text" data-testid="insp-none">{p.loaded ? t('seq.tree.none') : t('seq.tree.loading')}</p>
  if (!node) return <><p className="hint-text" data-testid="insp-choose">{t('seq.insp.choose')}</p>{removedNote}<ErrorLine error={err && err.kind !== 'stale' ? err.text : null} /></>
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
      <Conflict />
      <p className="plan-name-line" data-testid="insp-title">{line}</p>
      <section className="seq-area" aria-label={t('seq.insp.settings')}>
        <h3>{t('seq.insp.settings')}</h3>
        {target
          ? <TargetBody c={c} doc={doc} target={target} off={off || busy} check={check} onProblem={setErr} onRemoved={(before, name) => setRemoved({ before, name })} />
          : spec
            ? spec.fields.map((f) => <Control key={`${node.id}-${f.id}`} f={f} doc={doc} status={c.status} off={off || busy} onEdit={(m) => void edit(m)} />)
            : <p className="hint-text" data-testid="insp-no-settings">{t('seq.insp.no_settings')}</p>}
        {!target && tree?.triggers.some((n) => n.id === node.id) && <AllNight doc={doc} status={c.status} off={off || busy} onEdit={(m) => void edit(m)} />}
        {(spec || target) && why && <p className="hint-text" data-why="" data-testid="insp-lock">{why}</p>}
        {p.running && p.edit && !c.phone && (
          <p className="hint-text" role="status" data-testid="insp-run-edited">{t('plan.run.edited')}{' '}
            <button type="button" data-testid="insp-run-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>
        )}
        {removedNote}
        <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
      </section>
      <section className="seq-area" aria-label={t('seq.insp.why')}>
        <h3>{t('seq.insp.why')}</h3>
        <Why node={node} target={target} check={check} />
      </section>
    </div>
  )
}
