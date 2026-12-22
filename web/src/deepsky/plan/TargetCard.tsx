import { useEffect, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { serverTime } from '../../timeofday'
import { goTo } from '../../shell/route'
import { setSelection, useSelection } from '../../shell/selection'
import type { PanelCtx } from '../../shell/types'
import { ObjectCard, ProblemNote, clock, useCard } from '../../sky/skyCard'
import type { Visibility } from '../../sky/skyApi'
import { checkIssues, checkTarget, edits, editPlan, restore, runLockedWhy, selectTarget, startPlans, useCheck, usePlans, type PlanDoc, type PlanTargetDoc, type Problem } from './api'
import { PlanActions } from './PlanActions'
import { Conflict, Issues, lockWhy } from './PlanTargets'
import './plan.css'

const ACK_MS = 10_000
const W = 300, H = 96, PADL = 22, PADB = 14

/** Tonight's altitude through the night (`visibility.curve`: 25 points from sunset to sunrise) with the dark hours shaded, the lowest altitude the plan accepts as a dashed line, the time the plan images it as a band, its start as a mark and now as a mark. Numbers only: the words are the caption's. */
export function Curve({ v, minAlt, band, startAt, nowS, tz }: { v: Visibility; minAlt: number; band: [number, number] | null; startAt: number | null; nowS: number | null; tz?: string }) {
  const pts = v.curve ?? []
  if (pts.length < 2) return null
  const t0 = pts[0][0], t1 = pts[pts.length - 1][0]
  const x = (s: number) => PADL + ((Math.min(Math.max(s, t0), t1) - t0) / (t1 - t0)) * (W - PADL - 2)
  const y = (a: number) => 2 + (1 - (Math.min(Math.max(a, 0), 90)) / 90) * (H - PADB - 4)
  const line = pts.map(([s, a]) => `${x(s).toFixed(1)},${y(a).toFixed(1)}`).join(' ')
  const mark = (s: number | null, cls: string, id: string) => s != null && s >= t0 && s <= t1 ? <line key={id} className={cls} x1={x(s)} x2={x(s)} y1={2} y2={H - PADB} data-testid={`plan-curve-${id}`} /> : null
  return (
    <figure className="plan-curve" data-testid="plan-curve">
      <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t('plan.card.curve')} preserveAspectRatio="none">
        {(v.dark_windows ?? []).map((w, i) => <rect key={i} className="pc-dark" x={x(w.start)} width={Math.max(0, x(w.end) - x(w.start))} y={2} height={H - PADB - 4} />)}
        {band && <rect className="pc-band" data-testid="plan-curve-band" x={x(band[0])} width={Math.max(0, x(band[1]) - x(band[0]))} y={2} height={H - PADB - 4} />}
        <line className="pc-min" x1={PADL} x2={W - 2} y1={y(minAlt)} y2={y(minAlt)} />
        <polyline className="pc-line" points={line} fill="none" />
        {mark(startAt, 'pc-start', 'start')}
        {mark(nowS, 'pc-now', 'now')}
        <text className="pc-axis" x={PADL - 3} y={y(0) + 3} textAnchor="end">0</text>
        <text className="pc-axis" x={PADL - 3} y={y(60) + 3} textAnchor="end">60</text>
        <text className="pc-axis" x={PADL} y={H - 2}>{clock(t0, tz)}</text>
        <text className="pc-axis" x={W - 2} y={H - 2} textAnchor="end">{clock(t1, tz)}</text>
      </svg>
      <figcaption className="hint-text">{t('plan.card.curve_note')}</figcaption>
    </figure>
  )
}

/** The target's own place in the plan: its number, when the plan images it, its blocks, its note and sky angle, and the check's words about it. */
function InPlan({ doc, x, n, locked, why }: { doc: PlanDoc; x: PlanTargetDoc; n: number; locked: boolean; why: string | null }) {
  const p = usePlans()
  const info = checkTarget(p.check, x.id)
  const [done, setDone] = useState<{ before: PlanDoc } | null>(null)
  const [err, setErr] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => { setDone(null); setErr(null) }, [x.id])
  useEffect(() => {
    if (!done) return
    const h = window.setTimeout(() => setDone(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [done])
  const save = async (f: ReturnType<(typeof edits)['note']>, removed = false) => {
    setErr(null)
    const r = await editPlan(f)
    if (!r.ok) { setErr(r.problem); return }
    if (removed) { if (!p.running) setDone({ before: r.before }); setSelection('plan', null) }
  }
  const angle = x.framing?.angle_deg ?? null
  const setAngle = (v: number | null) => void save(edits.angle(x.id, v === null ? null : ((Math.round(v * 10) / 10) % 360 + 360) % 360))
  const undo = async () => {
    if (!done) return
    setBusy(true)
    const e = await restore(done.before)
    setBusy(false)
    setDone(null); setErr(e)
  }
  return (
    <div className="plan-in" data-testid="plan-card-in">
      <p className="plan-in-head" data-testid="plan-card-position">{t('plan.card.target_of', { n, total: doc.form.targets.length, plan: doc.name })}{x.enabled === false ? ` ${t('plan.card.off')}` : ''}</p>
      {info?.start && info.end && <p className="plan-in-when" data-testid="plan-card-window">{t('plan.list.window', { start: serverTime(info.start.t_local), end: serverTime(info.end.t_local) })}</p>}
      <div className="plan-blocks">
        {(x.blocks ?? []).filter((b) => b.enabled !== false).map((b) => <span key={b.id} className="plan-block">{t(b.filter ? 'plan.list.block' : 'plan.list.block_no_filter', { filter: b.filter, count: b.count, seconds: Number.isInteger(b.exposure_s) ? String(b.exposure_s) : String(Math.round(b.exposure_s * 100) / 100) })}</span>)}
      </div>
      <Issues issues={checkIssues(p.check, x.id)} testid="plan-card-issues" />
      <label className="plan-note">
        <span>{t('plan.card.note')}</span>
        <input key={`${x.id}-${x.note ?? ''}`} type="text" maxLength={200} defaultValue={x.note ?? ''} disabled={locked} data-testid="plan-card-note"
          onBlur={(e) => { if (e.currentTarget.value !== (x.note ?? '')) void save(edits.note(x.id, e.currentTarget.value)) }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
      </label>
      <div className="plan-angle" role="group" aria-label={t('plan.card.angle')}>
        <span>{t('plan.card.angle')}</span>
        <button type="button" aria-label={t('plan.card.angle_less')} disabled={locked} data-testid="plan-angle-less" onClick={() => setAngle((angle ?? 0) - 1)}>{'\u2212'}</button>
        <input key={`${x.id}-${angle ?? ''}`} type="text" inputMode="decimal" size={6} defaultValue={angle ?? ''} placeholder={t('plan.card.angle_none')} disabled={locked} data-testid="plan-card-angle"
          onBlur={(e) => { const s = e.currentTarget.value.trim(); if (s === '') { if (angle !== null) setAngle(null); return } const v = Number(s.replace(',', '.')); if (Number.isFinite(v) && v !== angle) setAngle(v) }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
        <button type="button" aria-label={t('plan.card.angle_more')} disabled={locked} data-testid="plan-angle-more" onClick={() => setAngle((angle ?? 0) + 1)}>{'+'}</button>
      </div>
      <div className="btnrow">
        <button type="button" data-testid="plan-edit-seq" disabled={doc.form.targets.length === 0} onClick={() => { selectTarget(x.id); goTo('#/sequence') }}>{t('plan.card.edit_seq')}</button>
        <button type="button" data-testid="plan-card-remove" disabled={locked} aria-describedby={why ? 'plan-card-why' : undefined} onClick={() => void save(edits.remove(x.id), true)}>{t('plan.card.remove')}</button>
      </div>
      {why && <p className="hint-text" id="plan-card-why" data-why="">{why}</p>}
      {done && <p className="hint-text" role="status" data-testid="plan-card-removed">{t('plan.removed', { name: x.object.name, plan: doc.name })}{' '}<button type="button" data-testid="plan-card-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>}
      <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
    </div>
  )
}

/** The Target tab of the map panel (`ds.framing`, ADR 0084; the panel `ds.target_card` it replaces is retired): the object card of what is selected in `ws` (the map's tap, a row or a search pick), with tonight's altitude curve and, when the object is in the plan, the target's place in it (plan-workspace.md, (d)). */
export function TargetCard({ c, ws = 'plan' }: { c: PanelCtx; ws?: 'plan' | 'frame' }) {
  const [selected, select] = useSelection(ws)
  const card = useCard(selected)
  const p = usePlans()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  useEffect(() => { startPlans() }, [])
  if (!selected) return <p className="hint-text sky-empty" data-testid="plan-card-empty">{t('plan.card.empty')}</p>
  if (!card || card.s === 'loading') return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  if (card.s === 'problem') return <><ProblemNote p={card.problem} id={selected} /><div className="btnrow"><button type="button" onClick={() => select(null)}>{t('sky.back_to_search')}</button></div></>
  const o = card.a.object
  const doc = p.doc
  const idx = doc ? doc.form.targets.findIndex((x) => x.object.id === o.id) : -1
  const x = doc && idx >= 0 ? doc.form.targets[idx] : null
  const why = lockWhy(c.phone, !!doc) ?? (x ? runLockedWhy(x, p) : null)
  const locked = !!why || p.conflict
  const v = card.a.visibility
  const info = x ? checkTarget(check, x.id) : null
  const nowS = c.status?.server_time_unix_ms ? c.status.server_time_unix_ms / 1000 : null
  const facts = v ? (
    <Curve v={v} minAlt={x?.constraints?.min_alt_deg ?? v.limit_deg} band={info?.start && info.end ? [info.start.t, info.end.t] : null}
      startAt={x?.start?.rule === 'at_time' && info?.start ? info.start.t : null} nowS={nowS} tz={c.status?.server_tz?.name} />
  ) : null
  return (
    <div className="plan-card" data-testid="plan-card" data-in-plan={x ? '' : undefined}>
      <Conflict />
      <ObjectCard a={card.a} status={c.status} close={() => select(null)} toAim={() => goTo('#/equipment')} readOnly={c.phone} listMenu
        slots={{ facts, actions: <>{x && doc && <InPlan doc={doc} x={x} n={idx + 1} locked={locked} why={why} />}<PlanActions id={o.id} name={o.name} phone={c.phone} quiet={!!(x && doc)} /></> }} />
    </div>
  )
}
