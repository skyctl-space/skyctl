import { useEffect, useState } from 'react'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import { openSettings } from '../../boxsettings/route'
import { GotoFoot } from '../../sky/GotoFoot'
import { fieldRect } from '../../sky/mapLogic'
import { goReason, useCard } from '../../sky/skyCard'
import { edits, editPlan, restore, runLockedWhy, usePlans, type PlanDoc, type Problem } from '../plan/api'
import { PlanActions } from '../plan/PlanActions'
import { Conflict, lockWhy } from '../plan/PlanTargets'
import { normAngle, plannedOf, round1, sameFraming, setDraft, useDraft, type Framed } from './draft'
import { useFrameObject } from './Picture'
import './frame.css'

/**
 * Framing (`ds.framing_card`): the twins of the rectangle on the picture. The sky angle and the centre's offset are a draft until *Use this framing for n*
 * (one request to the plan, with *Undo*); *Go there now* asks and the box decides (ADR 0070). Nothing here moves the mount by looking.
 */
const ACK_MS = 10_000
const num = (s: string) => Number(s.trim().replace(',', '.'))

function Field({ label, value, testid, disabled, onSet }: { label: string; value: number | null; testid: string; disabled: boolean; onSet: (v: number | null) => void }) {
  return (
    <label className="frm-field"><span>{label}</span>
      <input key={value ?? ''} type="text" inputMode="decimal" size={6} defaultValue={value ?? ''} disabled={disabled} data-testid={testid} placeholder={t('frame.angle_none')}
        onBlur={(e) => { const s = e.currentTarget.value.trim(); if (s === '') { onSet(null); return } const v = num(s); if (Number.isFinite(v)) onSet(v) }} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
    </label>
  )
}

export function FramingBody({ c }: { c: PanelCtx }) {
  const id = useFrameObject()
  const card = useCard(id)
  const p = usePlans()
  const draft = useDraft()
  const [done, setDone] = useState<{ before: PlanDoc; n: number } | null>(null)
  const [err, setErr] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => { setDone(null); setErr(null) }, [id])
  useEffect(() => {
    if (!done) return
    const h = window.setTimeout(() => setDone(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [done])
  if (!id) return <p className="hint-text sky-empty">{t('deepsky.frame.empty')}</p>
  if (!card || card.s === 'loading') return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  if (card.s === 'problem') return <p className="hint-text sky-empty" role="status">{t('deepsky.frame.no_object')}</p>
  const o = card.a.object, v = card.a.visibility
  const doc = p.doc
  const idx = doc ? doc.form.targets.findIndex((x) => x.object.id === o.id) : -1
  const x = doc && idx >= 0 ? doc.form.targets[idx] : null
  const why = c.phone ? lockWhy(true, !!doc) : x ? runLockedWhy(x, p) : null
  const locked = !!why || p.conflict
  const planned = plannedOf(x)
  const shown: Framed = draft && draft.id === o.id ? draft : planned
  const dirty = !sameFraming(shown, planned)
  const set = (f: Partial<Framed>) => setDraft({ id: o.id, angle: shown.angle, east: shown.east, north: shown.north, ...f })
  const use = async () => {
    if (!x) return
    setBusy(true); setErr(null)
    const r = await editPlan(edits.framing(x.id, shown.angle, shown.east, shown.north))
    setBusy(false)
    if (!r.ok) { setErr(r.problem); return }
    setDone({ before: r.before, n: idx + 1 }); setDraft(null)
  }
  const undo = async () => {
    if (!done) return
    setBusy(true)
    const e = await restore(done.before)
    setBusy(false); setDone(null); setErr(e)
  }
  const useWhy = !x ? null : !dirty ? t('frame.why_same') : why
  const offset = shown.east || shown.north ? { offset_east_arcmin: shown.east, offset_north_arcmin: shown.north } : undefined
  return (
    <div className="frm-card" data-testid="frame-tab">
      <Conflict />
      {dirty && <span className="badge frm-draft" data-testid="frame-draft">{t('frame.draft')}</span>}
      <span className="sr-only" data-testid="frame-name">{o.name}</span>
      <div className="frm-angle" role="group" aria-label={t('plan.card.angle')}>
        <Field label={t('plan.card.angle')} value={shown.angle} testid="frame-angle" disabled={locked} onSet={(n) => set({ angle: n === null ? null : normAngle(n) })} />
        <button type="button" aria-label={t('plan.card.angle_less')} disabled={locked} data-testid="frame-angle-less" onClick={() => set({ angle: normAngle((shown.angle ?? 0) - 1) })}>{'\u2212'}</button>
        <button type="button" aria-label={t('plan.card.angle_more')} disabled={locked} data-testid="frame-angle-more" onClick={() => set({ angle: normAngle((shown.angle ?? 0) + 1) })}>+</button>
        <button type="button" data-testid="frame-along" disabled={locked || o.pa_deg == null} title={o.pa_deg == null ? t('deepsky.frame.along_why') : undefined} onClick={() => o.pa_deg != null && set({ angle: normAngle(o.pa_deg) })}>{t('deepsky.frame.along')}</button>
      </div>
      <fieldset className="frm-offset"><legend>{t('frame.moved_by')}</legend>
        <Field label={t('frame.north')} value={shown.north} testid="frame-north" disabled={locked} onSet={(n) => set({ north: round1(n ?? 0) })} />
        <Field label={t('frame.east')} value={shown.east} testid="frame-east" disabled={locked} onSet={(n) => set({ east: round1(n ?? 0) })} />
        <button type="button" data-testid="frame-back" disabled={locked || (!shown.east && !shown.north)} onClick={() => set({ east: 0, north: 0 })}>{t('frame.back')}</button>
      </fieldset>
      {dirty && <p className="hint-text" data-testid="frame-draft-note">{t('frame.draft_note')}</p>}
      {x ? <div className="btnrow"><button type="button" data-testid="frame-use" disabled={busy || locked || !dirty} aria-describedby={useWhy ? 'frame-use-why' : undefined} onClick={() => void use()}>{t('deepsky.frame.use_for', { n: idx + 1 })}</button></div>
        : <><p className="hint-text" data-testid="frame-not-in-plan">{t('frame.not_in_night')}</p><PlanActions id={o.id} name={o.name} phone={c.phone} addOnly /></>}
      {x && useWhy && <p className="hint-text" id="frame-use-why" data-why="">{useWhy}</p>}
      {done && <p className="hint-text" role="status" data-testid="frame-used">{t('deepsky.frame.used', { n: done.n })}{' '}<button type="button" data-testid="frame-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>}
      <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
      {!fieldRect(c.status) && <div className="btnrow"><button type="button" data-testid="frame-equipment" onClick={() => goTo('#/equipment')}>{t('frame.open_equipment')}</button></div>}
      {!c.phone && <GotoFoot plain id={o.id} name={o.name} offset={offset} why={goReason(c.status, v, o.name, c.status?.server_tz?.name)} status={c.status} vis={v} toAim={() => goTo('#/equipment')} openSite={() => openSettings('site')} />}
    </div>
  )
}

export const framingCard: Partial<PanelSpec> = {
  data: { status: ['mount.*', 'camera.*', 'optics.*', 'capture.state', 'goto', 'site', 'plan_run'] },
  actions: [
    { id: 'edit', route: 'PUT /api/plans/{id}', tag: 'settings', confirm: 'none' },
    { id: 'goto', route: 'POST /api/mount/goto', tag: 'moves', confirm: 'inline' },
  ],
  render: (c) => <FramingBody c={c} />,
}
