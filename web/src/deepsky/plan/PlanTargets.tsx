import { useEffect, useState } from 'react'
import { ErrorLine, ToneIcon } from '../../components/ui'
import { t, tr } from '../../i18n'
import { serverTime, serverTimes } from '../../timeofday'
import { goTo } from '../../shell/route'
import { focusMapSearch } from '../../sky/searchFocus'
import { setSelection, useSelection } from '../../shell/selection'
import type { PanelCtx } from '../../shell/types'
import { checkIssues, checkTarget, edits, parseClock, reloadPlans, restore, runLockedWhy, selectTarget, undoRunEdit, showPlans, startsOutOfOrder, undoDelete, useCheck, useDeleted, usePlans, editPlan, rememberDeleted, type CheckIssue, type PlanDoc, type PlanTargetDoc, type Problem } from './api'
import { Menu } from './Menu'
import { PlanRun } from './PlanRun'
import { NightPicker } from './Month'
import { Tonight } from './Tonight'
import { useRunSync } from './run'
import './plan.css'

const ACK_MS = 10_000

/** Shown wherever the plan is edited: another device or page changed the plan first, so the change was not saved (`If-Match`). The person reads the plan again; nothing is written over theirs. */
export function Conflict() {
  const p = usePlans()
  if (!p.conflict) return null
  return (
    <div className="needs plan-conflict" role="alert" data-testid="plan-conflict">
      <p>{t('plan.conflict')}</p>
      <div className="btnrow"><button type="button" data-testid="plan-reload" onClick={() => void reloadPlans()}>{t('plan.reload')}</button></div>
    </div>
  )
}

/** One check message in the box's words, in the language of the page (the server sends the key and the parameters). */
export const issueText = (i: CheckIssue): string => serverTimes(tr(i.key, i.params, i.text))
export function Issues({ issues, testid }: { issues: CheckIssue[]; testid: string }) {
  if (!issues.length) return null
  return (
    <ul className="plan-issues" data-testid={testid}>
      {issues.map((i, n) => <li key={`${i.key}-${n}`} data-blocking={i.blocking ? '' : undefined}><ToneIcon tone={i.blocking ? 'bad' : 'warn'} size={14} /><span>{issueText(i)}</span></li>)}
    </ul>
  )
}

/** Why the plan cannot be changed here now, or null. A recording does not stop edits: the plan is a document (only the sky's part of its check waits, and says so). A live run does not stop them either: the targets that have not begun are edited through the run (`api.ts`, `editLive`), and the ones it protects are locked one by one (`runLockedWhy`). */
export function lockWhy(phone: boolean, hasPlan: boolean): string | null {
  if (phone) return t('plan.why.phone_read_only')
  return hasPlan ? null : t('plan.why.no_plan')
}

const num = (v: number) => (Number.isInteger(v) ? String(v) : String(Math.round(v * 100) / 100))

function Row({ x, n, total, locked: planLocked, imaging, prevLocked, selected, onDone, onError, onRowPick }: { onRowPick?: (objectId: string) => void; x: PlanTargetDoc; n: number; total: number; locked: boolean; imaging: boolean; prevLocked: boolean; selected: boolean; onDone: (d: PlanDoc, name: string) => void; onError: (p: Problem | null) => void }) {
  const p = usePlans()
  const [bad, setBad] = useState(false)
  const held = runLockedWhy(x, p)
  const locked = planLocked || !!held
  const info = checkTarget(p.check, x.id)
  const issues = checkIssues(p.check, x.id)
  const rule = x.start?.rule ?? 'asap'
  const at = rule === 'at_time' ? x.start?.at_local ?? '' : ''
  const off = x.enabled === false
  const run = async (f: ReturnType<(typeof edits)['move']>, removed = false) => {
    onError(null)
    const r = await editPlan(f)
    if (!r.ok) { onError(r.problem); return }
    if (removed && !p.running) onDone(r.before, x.object.name)
  }
  const pick = () => { onRowPick?.(x.object.id); selectTarget(x.id); setSelection('plan', x.object.id) }
  const commit = (text: string) => {
    const v = text.trim()
    if (v === '') { setBad(false); if (rule === 'at_time') void run(edits.start(x.id, null)); return }
    const hhmm = parseClock(v)
    if (!hhmm) { setBad(true); return }
    setBad(false)
    if (hhmm !== at) void run(edits.start(x.id, hhmm))
  }
  const name = x.object.name
  return (
    <li className="plan-row" data-testid="plan-row" data-target={x.id} data-object={x.object.id} data-off={off ? '' : undefined} data-locked={held ? '' : undefined} data-imaging={imaging ? '' : undefined} aria-current={selected ? 'true' : undefined}>
      <div className="plan-row-top">
        <button type="button" className="plan-pick" data-testid="plan-pick" onClick={pick}>
          <span className="plan-num" aria-hidden="true">{n}</span>
          <span className="plan-name" title={name}>{name}</span>
          {off && <span className="plan-off">{t('plan.list.off')}</span>}
          {imaging && <span className="plan-imaging" data-testid="plan-imaging">{t('plan.row.imaging')}</span>}
        </button>
        {issues.length > 0 && <span className="plan-count" data-testid="plan-issue-count" data-blocking={issues.some((i) => i.blocking) ? '' : undefined}>{t('plan.list.issues', { count: issues.length })}</span>}
        <Menu label={t('plan.row.menu', { name })} text={'\u22ef'} testid="plan-row-menu" className="plan-more">
          {(close) => {
            const item = (id: string, label: string, go: () => void, disabled = false) => <button key={id} type="button" role="menuitem" data-testid={`plan-${id}`} disabled={disabled || locked} onClick={() => { close(); go() }}>{label}</button>
            return (
              <>
                {item('up', t('plan.row.up'), () => void run(edits.move(x.id, -1)), n === 1 || prevLocked)}
                {item('down', t('plan.row.down'), () => void run(edits.move(x.id, 1)), n === total)}
                {item('sort', t('plan.row.sort'), () => void run(edits.sortByStart()))}
                {item('toggle', off ? t('plan.row.on') : t('plan.row.off'), () => void run(edits.enable(x.id, off)))}
                {item('remove', t('plan.row.remove'), () => void run(edits.remove(x.id), true))}
                {locked && <p className="hint-text" data-why="">{held ?? t('plan.row.locked')}</p>}
              </>
            )
          }}
        </Menu>
      </div>
      <div className="plan-row-when">
        <label className="plan-time">
          <span>{t('plan.list.not_before')}</span>
          <input key={at} type="text" inputMode="numeric" autoComplete="off" maxLength={5} size={5} defaultValue={at} disabled={locked} data-testid="plan-start"
            placeholder={rule === 'when_up' ? t('plan.list.when_up') : t('plan.list.at_once')} aria-invalid={bad || undefined} aria-describedby={bad ? `plan-bad-${x.id}` : undefined}
            onBlur={(e) => commit(e.currentTarget.value)} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
        </label>
        {info?.start && info.end && <span className="plan-window" data-testid="plan-window">{t('plan.list.window', { start: serverTime(info.start.t_local), end: serverTime(info.end.t_local) })}</span>}
      </div>
      {bad && <p className="err" id={`plan-bad-${x.id}`} role="alert">{t('plan.list.bad_time')}</p>}
      {held && <p className="hint-text" data-why="" data-testid="plan-row-why">{held}</p>}
      <div className="plan-blocks" data-testid="plan-blocks">
        {(x.blocks ?? []).filter((b) => b.enabled !== false).map((b) => <span key={b.id} className="plan-block">{t(b.filter ? 'plan.list.block' : 'plan.list.block_no_filter', { filter: b.filter, count: b.count, seconds: num(b.exposure_s) })}</span>)}
      </div>
    </li>
  )
}

/** The Plan tab of the map panel (`ds.framing`; the panel `ds.plan_targets` it replaces is retired): the plan's targets, numbered, in order (plan-workspace.md, (d)). Reorder, turn off and remove are in each row's menu (the twins of a drag); the start is a *not before* time. A phone reads it. */
export function PlanTargets({ c, onRowPick }: { c: PanelCtx; onRowPick?: (objectId: string) => void }) {
  const p = usePlans()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  const [selObj] = useSelection('plan')
  const deleted = useDeleted()
  const [done, setDone] = useState<{ before: PlanDoc; name: string } | null>(null)
  const [err, setErr] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => { showPlans() }, [])
  useEffect(() => {
    if (!done) return
    const h = window.setTimeout(() => setDone(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [done])
  const doc = p.doc
  const targets = doc?.form.targets ?? []
  useRunSync(c.status)
  const why = lockWhy(c.phone, !!doc)
  const locked = !!why || p.conflict
  const [undoErr, setUndoErr] = useState<Problem | null>(null)
  const undoRun = async () => {
    setBusy(true)
    setUndoErr(await undoRunEdit())
    setBusy(false)
  }
  const undo = async () => {
    if (!done) return
    setBusy(true)
    const e = await restore(done.before)
    setBusy(false)
    setDone(null); setErr(e)
  }
  const undoPlan = async () => {
    if (!deleted) return
    setBusy(true)
    const e = await undoDelete(deleted)
    setBusy(false)
    rememberDeleted(null); setErr(e)
  }
  const timed = targets.some((x) => x.start?.rule === 'at_time')
  const planWide = checkIssues(check, null)
  return (
    <div className="plan-list" data-testid="plan-list" data-check={check ? (check.sky_checked ? 'sky' : 'structure') : undefined}>
      <section className="plan-strip" data-testid="plan-night-strip" aria-label={t('seq.night.strip')}><NightPicker phone={c.phone} /><Tonight c={c} compact /></section>
      {doc ? <p className="plan-name-line" data-testid="plan-name">{t('plan.list.plan', { name: doc.name })}</p> : <p className="hint-text" data-testid="plan-none">{t('plan.list.none')}</p>}
      {c.phone && <p className="hint-text" data-testid="plan-phone-note">{t('plan.phone_note')}</p>}
      <Conflict />
      <PlanRun c={c} />
      {deleted && (
        <p className="hint-text" role="status" data-testid="plan-deleted">{t('plan.deleted', { name: deleted.name })}{' '}
          <button type="button" data-testid="plan-undo-delete" disabled={busy} onClick={() => void undoPlan()}>{t('plan.undo')}</button></p>
      )}
      {doc && targets.length === 0 && <p className="hint-text" data-testid="plan-empty">{t('plan.list.empty')}</p>}
      {targets.length > 0 && (
        <ol className="plan-rows" data-testid="plan-rows">
          {targets.map((x, i) => <Row key={x.id} x={x} n={i + 1} total={targets.length} locked={locked} imaging={!!p.running && !!c.status?.plan_run?.target_id && c.status.plan_run.target_id === x.id && c.status.plan_run.state === 'imaging'} prevLocked={i > 0 && !!runLockedWhy(targets[i - 1], p)} selected={selObj === x.object.id} onDone={(before, name) => setDone({ before, name })} onError={setErr} onRowPick={onRowPick} />)}
        </ol>
      )}
      {why && doc && <p className="hint-text" id="plan-list-why" data-why="" data-testid="plan-list-why">{why}</p>}
      {p.running && p.edit && !c.phone && (
        <p className="hint-text" role="status" data-testid="plan-run-edited">{t('plan.run.edited')}{' '}
          <button type="button" data-testid="plan-run-undo" disabled={busy} onClick={() => void undoRun()}>{t('plan.undo')}</button></p>
      )}
      <ErrorLine error={undoErr && undoErr.kind !== 'stale' ? undoErr.text : null} />
      {done && (
        <p className="hint-text" role="status" data-testid="plan-removed">{t('plan.removed', { name: done.name, plan: doc?.name ?? '' })}{' '}
          <button type="button" data-testid="plan-undo-remove" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>
      )}
      <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
      {timed && <p className="hint-text" data-testid="plan-starts-note">{t('plan.list.starts_note')}</p>}
      {startsOutOfOrder(targets) && <p className="hint-text" data-testid="plan-order-note">{t('plan.list.out_of_order')}</p>}
      <Issues issues={planWide} testid="plan-issues-plan" />
      {check?.sky_note && !check.sky_checked && <p className="hint-text" data-testid="plan-sky-note">{tr(check.sky_note.key, check.sky_note.params ?? null, check.sky_note.text)}</p>}
      {!c.phone && (
        <div className="btnrow">
          <button type="button" data-testid="plan-add-search" onClick={() => { if (!focusMapSearch()) goTo('#sky') }}>{t('plan.list.add_search')}</button>
        </div>
      )}
    </div>
  )
}
