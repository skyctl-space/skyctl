import { useEffect, useState } from 'react'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import { openSettings } from '../../boxsettings/route'
import { GotoFoot } from '../../sky/GotoFoot'
import { fieldRect } from '../../sky/mapLogic'
import { goReason, useCard } from '../../sky/skyCard'
import { edits, editPlan, restore, runLockedWhy, useCheck, checkTarget, usePlans, type MosaicChoice, type PlanDoc, type Problem } from '../plan/api'
import { panelSpan } from '../mosaic/model'
import { span } from '../review/data'
import { offsetTo, useLayoutOf } from './mosaicData'
import { PlanActions } from '../plan/PlanActions'
import { Conflict, lockWhy } from '../plan/PlanTargets'
import { normAngle, plannedOf, round1, sameFraming, setDraft, useCell, useDraft, type Framed } from './draft'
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
  const cell = useCell()
  const check = useCheck(!!c.status && c.status.capture.state !== 'idle')
  useEffect(() => { setDone(null); setErr(null) }, [id])
  useEffect(() => {
    if (!done) return
    const h = window.setTimeout(() => setDone(null), ACK_MS)
    return () => window.clearTimeout(h)
  }, [done])
  const found = card && card.s === 'ok' ? card.a.object : null
  const saved = found && p.doc ? p.doc.form.targets.find((y) => y.object.id === found.id) ?? null : null
  const now: Framed = draft && found && draft.id === found.id ? draft : plannedOf(saved)
  const field = fieldRect(c.status)
  const laid = useLayoutOf(found && field && now.mosaic && found.ra_hours != null && found.dec_deg != null ? { ra_hours: found.ra_hours, dec_deg: found.dec_deg, angle: now.angle ?? saved?.framing?.mosaic?.sensor_angle_deg ?? null, east: now.east, north: now.north, mosaic: now.mosaic } : null, `${field?.w}|${field?.h}`)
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
  const set = (f: Partial<Framed>) => setDraft({ id: o.id, angle: shown.angle, east: shown.east, north: shown.north, mosaic: shown.mosaic, ...f })
  const use = async () => {
    if (!x) return
    setBusy(true); setErr(null)
    const r = await editPlan(edits.framing(x.id, shown.angle, shown.east, shown.north, shown.mosaic))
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
  const mz = shown.mosaic
  const setMz = (m: Partial<MosaicChoice>) => mz && set({ mosaic: { ...mz, ...m } })
  // a different grid has other cells: what was left out is forgotten
  const grid = (columns: number, rows: number) => { if (mz && columns >= 1 && columns <= 5 && rows >= 1 && rows <= 5 && columns * rows > 1) setMz({ columns, rows, off: [] }) }
  const cells = laid?.layout.panels ?? []
  const taken = mz ? mz.columns * mz.rows - mz.off.length : 0
  const leftOut = cells.filter((q) => mz?.off.includes(`${q.col},${q.row}`)).map((q) => `P${q.seq}`)
  const perPanel = x ? (x.blocks ?? []).filter((b) => b.enabled !== false).reduce((s, b) => s + b.count * b.exposure_s, 0) * (x.rounds ?? 1) : 0
  const ct = x && !dirty ? checkTarget(check, x.id) : null
  const fits = ct?.panels ? (x?.framing?.mosaic?.panels ?? []).filter((q) => q.enabled !== false && panelSpan(ct, q.id)?.done).length : null
  // Go there now goes to the chosen panel, else the first one taken (ADR 0070: the box decides)
  const at = mz ? cells.find((q) => `${q.col},${q.row}` === cell) ?? [...cells].sort((a, b) => a.seq - b.seq).find((q) => !mz.off.includes(`${q.col},${q.row}`)) : null
  const goOffset = mz ? (at && o.ra_hours != null && o.dec_deg != null ? offsetTo({ ra_hours: o.ra_hours, dec_deg: o.dec_deg }, at) : undefined) : shown.east || shown.north ? { offset_east_arcmin: shown.east, offset_north_arcmin: shown.north } : undefined
  const goName = at ? `${o.name} P${at.seq}` : o.name
  return (
    <div className="frm-card" data-testid="frame-tab">
      <Conflict />
      {dirty && <span className="badge frm-draft" data-testid="frame-draft">{t('frame.draft')}</span>}
      <span className="sr-only" data-testid="frame-name">{o.name}</span>
      <div className="frm-seg" role="group" aria-label={t('mosaic.mode')}>
        <button type="button" aria-pressed={!mz} disabled={locked || !x} data-testid="frame-one" onClick={() => mz && set({ mosaic: null })}>{t('mosaic.one_frame')}</button>
        <button type="button" aria-pressed={!!mz} disabled={locked || !x || !field} data-testid="frame-as-mosaic" onClick={() => !mz && set({ mosaic: { columns: 2, rows: 2, overlap: 15, order: 'west_first', off: [] } })}>{t('mosaic.mosaic')}</button>
      </div>
      {mz ? (
        <>
          <div className="frm-grid">
            {([['columns', mz.columns], ['rows', mz.rows]] as const).map(([k, v]) => (
              <div className="frm-step" key={k} role="group" aria-label={t(`mosaic.${k}`)}>
                <button type="button" aria-label={t(`mosaic.fewer_${k}`)} disabled={locked} data-testid={`frame-${k}-less`} onClick={() => (k === 'columns' ? grid(v - 1, mz.rows) : grid(mz.columns, v - 1))}>{'\u2212'}</button>
                <Field label={t(`mosaic.${k}`)} value={v} testid={`frame-${k}`} disabled={locked} onSet={(n) => n !== null && (k === 'columns' ? grid(Math.round(n), mz.rows) : grid(mz.columns, Math.round(n)))} />
                <button type="button" aria-label={t(`mosaic.more_${k}`)} disabled={locked} data-testid={`frame-${k}-more`} onClick={() => (k === 'columns' ? grid(v + 1, mz.rows) : grid(mz.columns, v + 1))}>+</button>
              </div>
            ))}
            <Field label={t('mosaic.overlap')} value={mz.overlap} testid="frame-overlap" disabled={locked} onSet={(n) => n !== null && setMz({ overlap: Math.min(50, Math.max(5, Math.round(n))) })} />
          </div>
      <div className="frm-angle" role="group" aria-label={t('plan.card.angle')}>
        <button type="button" aria-label={t('plan.card.angle_less')} disabled={locked} data-testid="frame-angle-less" onClick={() => set({ angle: normAngle((shown.angle ?? laid?.angle ?? 0) - 1) })}>{'\u2212'}</button>
        <Field label={t('plan.card.angle')} value={shown.angle} testid="frame-angle" disabled={locked} onSet={(n) => set({ angle: n === null ? null : normAngle(n) })} />
        <button type="button" aria-label={t('plan.card.angle_more')} disabled={locked} data-testid="frame-angle-more" onClick={() => set({ angle: normAngle((shown.angle ?? laid?.angle ?? 0) + 1) })}>+</button>
        <button type="button" data-testid="frame-along" disabled={locked || o.pa_deg == null} title={o.pa_deg == null ? t('deepsky.frame.along_why') : undefined} onClick={() => o.pa_deg != null && set({ angle: normAngle(o.pa_deg) })}>{t('deepsky.frame.along')}</button>
      </div>
          <label className="frm-field"><span>{t('mosaic.order')}</span>
            <select value={mz.order} disabled={locked} data-testid="frame-order" onChange={(e) => setMz({ order: e.target.value })}>
              {['west_first', 'east_first', 'columns', ...(mz.order === 'custom' ? ['custom'] : [])].map((v) => <option key={v} value={v}>{t(`mosaic.order_${v}`)}</option>)}
            </select>
          </label>
          {laid && (
            <p className="hint-text" data-testid="frame-mosaic-note">
              {t('mosaic.covers', { w: laid.layout.covered.width_deg.toFixed(1), h: laid.layout.covered.height_deg.toFixed(1), count: taken })}
              {perPanel > 0 && <> {t('mosaic.each_takes', { time: span(perPanel) })}</>}
              {fits !== null && <> {fits >= taken ? t('mosaic.tonight_all') : t('mosaic.tonight_some', { fits })}</>}
              {leftOut.length > 0 && <> {t('mosaic.named_left_out', { panels: leftOut.join(', ') })}</>}
            </p>
          )}
        </>
      ) : (
        <>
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
        </>
      )}
      {dirty && <p className="hint-text" data-testid="frame-draft-note">{t('frame.draft_note')}</p>}
      {x ? <div className="btnrow"><button type="button" data-testid="frame-use" disabled={busy || locked || !dirty} aria-describedby={useWhy ? 'frame-use-why' : undefined} onClick={() => void use()}>{t('deepsky.frame.use_for', { n: idx + 1 })}</button></div>
        : <><p className="hint-text" data-testid="frame-not-in-plan">{t('frame.not_in_night')}</p><PlanActions id={o.id} name={o.name} phone={c.phone} addOnly /></>}
      {x && useWhy && <p className="hint-text" id="frame-use-why" data-why="">{useWhy}</p>}
      {done && <p className="hint-text" role="status" data-testid="frame-used">{t('deepsky.frame.used', { n: done.n })}{' '}<button type="button" data-testid="frame-undo" disabled={busy} onClick={() => void undo()}>{t('plan.undo')}</button></p>}
      <ErrorLine error={err && err.kind !== 'stale' ? err.text : null} />
      {!fieldRect(c.status) && <div className="btnrow"><button type="button" data-testid="frame-equipment" onClick={() => goTo('#/equipment')}>{t('frame.open_equipment')}</button></div>}
      {!c.phone && <GotoFoot plain id={o.id} name={goName} offset={goOffset} why={goReason(c.status, v, o.name, c.status?.server_tz?.name)} status={c.status} vis={v} toAim={() => goTo('#/equipment')} openSite={() => openSettings('site')} />}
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
