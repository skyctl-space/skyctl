import { useEffect, useState } from 'react'
import { ErrorLine } from '../../components/ui'
import { openSettings } from '../../boxsettings/route'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import { getSelection, setSelection, useSelection } from '../../shell/selection'
import type { PanelCtx } from '../../shell/types'
import { GotoFoot } from '../../sky/GotoFoot'
import { fieldRect } from '../../sky/mapLogic'
import { goReason, useCard } from '../../sky/skyCard'
import { edits, editPlan, restore, runLockedWhy, startPlans, usePlans, type PlanDoc, type Problem } from './api'
import { PlanActions } from './PlanActions'
import { lockWhy } from './PlanTargets'
import './plan.css'

const ACK_MS = 10_000
const norm = (v: number) => (((Math.round(v * 10) / 10) % 360) + 360) % 360

/**
 * The Frame tab of the map panel (`ds.framing`, ADR 0084, slice S5): the camera's field on the selected object, the sky angle as a draft that the map
 * draws at once (`draft`, kept by the panel), *Along the object*, *Use this framing for target n* (one request to the plan, with *Undo*), *Use as target*
 * for an object that is not in the plan, and *Go there now* (the card's foot: it asks, and the server decides, ADR 0070). Nothing here moves the mount by
 * looking. The nudge pad, the frame drag and the mosaic wait for a framing offset in the plan (see map-component.md).
 */
export function FrameTab({ c, ws, draft, setDraft }: { c: PanelCtx; ws: 'plan' | 'frame'; draft: number | null; setDraft: (v: number | null) => void }) {
  const [selected] = useSelection(ws)
  const card = useCard(selected)
  const p = usePlans()
  const [done, setDone] = useState<{ before: PlanDoc; n: number } | null>(null)
  const [err, setErr] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => { startPlans() }, [])
  // Frame opens on the target the plan is working on (D7): the plan's own selection, else its first target
  const firstId = p.doc?.form.targets[0]?.object.id ?? null
  useEffect(() => {
    if (ws === 'frame' && !getSelection('frame')) { const id = getSelection('plan') ?? firstId; if (id) setSelection('frame', id) }
  }, [ws, firstId])
  useEffect(() => { setDone(null); setErr(null) }, [selected])
  useEffect(() => {
    if (!done) return
    const h = window.setTimeout(() => setDone(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [done])
  if (!selected) return <p className="hint-text sky-empty" data-testid="frame-empty">{t('deepsky.frame.empty')}</p>
  if (!card || card.s === 'loading') return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  if (card.s === 'problem') return <p className="hint-text sky-empty" role="status">{t('deepsky.frame.no_object')}</p>
  const o = card.a.object, v = card.a.visibility
  const doc = p.doc
  const idx = doc ? doc.form.targets.findIndex((x) => x.object.id === o.id) : -1
  const x = doc && idx >= 0 ? doc.form.targets[idx] : null
  const why = c.phone ? lockWhy(true, !!doc) : (x ? runLockedWhy(x, p) : null)
  const locked = !!why || p.conflict
  const planned = x?.framing?.angle_deg ?? null
  const shown = draft ?? planned
  const dirty = draft !== null && draft !== planned
  const st = c.status
  const f = fieldRect(st)
  const focal = st?.optics?.effective_focal_mm, px = st?.optics?.pixel_size_um
  const scale = f && focal && px ? (px * Math.max(1, st?.camera?.binning ?? 1) / focal) * 206.265 : null
  const step = (d: number) => setDraft(norm((shown ?? 0) + d))
  const use = async () => {
    if (!x || draft === null) return
    setBusy(true); setErr(null)
    const r = await editPlan(edits.angle(x.id, draft))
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
  const useWhy = !x ? null : !dirty ? t('deepsky.frame.why_same') : why
  return (
    <div className="plan-frame" data-testid="frame-tab">
      <h3 className="frame-name" data-testid="frame-name">{o.name}</h3>
      {f && focal ? <p className="ds-facts" data-testid="frame-optics">{t('deepsky.frame.optics', { focal: Math.round(focal), w: f.w.toFixed(2), h: f.h.toFixed(2), scale: scale ? scale.toFixed(2) : '' })}</p>
        : <p className="hint-text" data-why="" data-testid="frame-no-optics">{t('deepsky.frame.no_optics')}</p>}
      <div className="plan-angle" role="group" aria-label={t('plan.card.angle')}>
        <span>{t('plan.card.angle')}</span>
        <button type="button" aria-label={t('plan.card.angle_less')} disabled={locked} data-testid="frame-angle-less" onClick={() => step(-1)}>{'\u2212'}</button>
        <input key={`${o.id}-${shown ?? ''}`} type="text" inputMode="decimal" size={6} defaultValue={shown ?? ''} placeholder={t('plan.card.angle_none')} disabled={locked} data-testid="frame-angle"
          onBlur={(e) => { const s = e.currentTarget.value.trim(); if (s === '') { setDraft(null); return } const n = Number(s.replace(',', '.')); if (Number.isFinite(n)) setDraft(norm(n)) }}
          onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
        <button type="button" aria-label={t('plan.card.angle_more')} disabled={locked} data-testid="frame-angle-more" onClick={() => step(1)}>{'+'}</button>
      </div>
      <div className="btnrow">
        <button type="button" data-testid="frame-along" disabled={locked || o.pa_deg == null} aria-describedby={o.pa_deg == null ? 'frame-along-why' : undefined} onClick={() => o.pa_deg != null && setDraft(norm(o.pa_deg))}>{t('deepsky.frame.along')}</button>
        {x && <button type="button" className="primary" data-testid="frame-use" disabled={busy || locked || !dirty} aria-describedby={useWhy ? 'frame-use-why' : undefined} onClick={() => void use()}>{t('deepsky.frame.use_for', { n: idx + 1 })}</button>}
      </div>
      {o.pa_deg == null && <p className="hint-text" id="frame-along-why" data-why="">{t('deepsky.frame.along_why')}</p>}
      {x && useWhy && <p className="hint-text" id="frame-use-why" data-why="">{useWhy}</p>}
      {!x && <><p className="hint-text" data-testid="frame-not-in-plan">{t('deepsky.frame.not_in_plan')}</p><PlanActions id={o.id} name={o.name} phone={c.phone} /></>}
      {done && <p className="hint-text" role="status" data-testid="frame-used">{t('deepsky.frame.used', { n: done.n })}{' '}<button type="button" data-testid="frame-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>}
      <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
      {!c.phone && <GotoFoot id={o.id} name={o.name} why={goReason(st, v, o.name, st?.server_tz?.name)} status={st} vis={v} toAim={() => goTo('#/equipment')} openSite={() => openSettings('site')} />}
    </div>
  )
}
