import { useState } from 'react'
import { api } from '../../api'
import { ModeSwitch } from '../../components/LongExposure'
import { ErrorLine, Field, Segmented, Switch, useAction } from '../../components/ui'
import { Term } from '../../components/Term'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import { openSky } from '../../sky/route'
import { focusMapSearch } from '../../sky/searchFocus'
import type { PanelCtx } from '../../shell/types'
import { checkIssues, selectTarget, useCheck, usePlans, type Problem } from '../plan/api'
import { Conflict, Issues } from '../plan/PlanTargets'
import { Blocks } from './Blocks'
import { Centre } from './Centre'
import { NumberField } from './NumberField'
import { editLock, flipWhy, totals, useCore, useStart, activeBlocks } from './model'
import { PlanSettings, StartEnd } from './PlanSettings'
import { SolveSync } from './SolveSync'
import { exposureOf, span } from './store'

const startText = (s: { rule?: string; at_local?: string | null } | undefined) => (s?.rule === 'at_time' && s.at_local ? s.at_local : s?.rule === 'when_up' ? t('deepsky.start_when_up_short') : t('deepsky.start_at_once_short'))

/** The selected target of the active plan, as a form (U3 of plan-workspace.md): every edit is a write to the plan document; with no target a draft in memory keeps a run by hand possible. */
export function TargetForm({ c }: { c: PanelCtx }) {
  const status = c.status
  const cam = status?.camera
  const m = status?.mount
  const core = useCore()
  const p = usePlans()
  const { why, still, start, err: startErr, busy: starting, frames } = useStart(status)
  const { err, busy, run } = useAction()
  const [problem, setProblem] = useState<Problem | null>(null)
  const recording = !!status && status.capture.state !== 'idle'
  const check = useCheck(recording)
  const idle = !status || status.capture.state === 'idle'
  const lock = editLock(core, c.phone)
  const off = !idle || !!lock
  const tg = core.target
  const exp = exposureOf(status)
  const seconds = exp ? exp.value / 1e6 : 0
  const tot = totals(core, seconds)
  const parked = m?.park === 'parked' || m?.park === 'parking'
  const fw = flipWhy(status, core.planned)
  const ditherWhy = !m ? t('deepsky.dither_no_mount') : status && status.profile !== 'other' ? t('deepsky.dither_profile') : null
  const targets = p.doc?.form.targets ?? []
  // each edit is one write; the box's reason (a conflict, a run going, a value it refuses) is said under the form
  const edit = (f: Parameters<typeof core.edit>[0]) => void core.edit(f).then(setProblem)
  const format = (core.form.defaults?.format ?? 'fits') as 'fits' | 'ser'
  const solverOk = !!status?.solver?.ready
  const hasFocuser = !!status?.focuser
  const af = tg.autofocus ?? {}
  const issues = checkIssues(check, core.planned ? tg.id : null)
  const setCore = { ...core, edit: async (f: Parameters<typeof core.edit>[0]) => { const r = await core.edit(f); setProblem(r); return r } }
  return (
    <div className="tform" data-testid="ds-target-form">
      <Conflict />
      {targets.length > 0 && (
        <Field label={t('deepsky.chooser')}>
          {(id) => (
            <select id={id} data-testid="ds-target-chooser" value={core.planned ? tg.id : ''} onChange={(e) => selectTarget(e.target.value)}>
              {targets.map((x, i) => <option key={x.id} value={x.id}>{t('deepsky.chooser_option', { n: i + 1, name: x.object.name, start: startText(x.start) })}</option>)}
            </select>
          )}
        </Field>
      )}
      <p className="ds-facts" role="status" data-testid="ds-current-target">
        {core.planned ? t('deepsky.current_target', { name: tg.object.name, plan: p.doc?.name ?? '' }) : p.loaded ? t('deepsky.no_target') : ''}
      </p>
      {!core.planned && p.loaded && (
        <div className="btnrow">
          <button type="button" data-testid="ds-open-plan" onClick={() => goTo('#/plan')}>{t('deepsky.open_plan')}</button>
        </div>
      )}
      {!core.planned && p.loaded && <p className="hint-text" data-testid="ds-draft-note">{t('deepsky.draft_note')}</p>}
      {tg.detached && <p className="hint-text" role="note" data-testid="ds-detached">{t('deepsky.detached_note')}</p>}
      {lock && core.planned && <p className="hint-text" data-why="" data-testid="ds-form-lock">{lock}</p>}
      <Field label={t('deepsky.name')} hint={t('deepsky.name_hint')}>
        {(id) => <input id={id} type="text" maxLength={60} value={core.name} disabled={!idle} onChange={(e) => core.setName(e.target.value)} />}
      </Field>
      <div className="btnrow">
        <button type="button" onClick={() => { if (!focusMapSearch()) openSky() }}>{t('deepsky.find_target')}</button>
        {core.named && core.planned && <button type="button" disabled={!idle} onClick={() => core.setName(null)}>{t('deepsky.use_name', { name: tg.object.name })}</button>}
      </div>
      <Centre status={status} idle={idle} still={still} />
      <SolveSync status={status} idle={idle} still={still} />
      {!m && <p className="hint-text" role="note">{t('deepsky.no_mount')}</p>}
      {parked && <p className="hint-text" role="note">{t('deepsky.parked')}</p>}
      {m && !parked && !m.tracking && (
        <div className="tform-needs" role="note">
          <p>{t('deepsky.tracking_off')}</p>
          <button type="button" disabled={busy} onClick={() => void run(() => api('POST', '/mount/tracking', { rate: 'sidereal', enabled: true }))}>{t('deepsky.tracking_on')}</button>
        </div>
      )}
      {status && status.profile !== 'other' && (
        <div className="tform-needs" role="note" data-testid="ds-profile">
          <p>{t('deepsky.profile_note')}</p>
          <button type="button" disabled={busy || !idle} onClick={() => void run(() => api('PUT', '/profile', { id: 'other' }))}>{t('deepsky.profile_other')}</button>
        </div>
      )}
      {!cam && <p className="pf-why" data-why="">{t('deepsky.why_no_camera')}</p>}
      {(
        <>
          {cam && exp && <ModeSwitch status={status} />}
          <Blocks status={status} core={setCore} locked={!!lock} idle={idle} />
          <StartEnd core={setCore} off={off} />
          <div className="tform-night" data-testid="ds-target-moves">
            <Switch label={t('deepsky.centre_start')} hint={solverOk ? t('deepsky.centre_start_hint') : t('plan.why.no_solver')} checked={tg.centre_on_start !== false} disabled={off || !solverOk} onChange={(on) => edit((x) => { x.centre_on_start = on })} />
            <Switch label={t('deepsky.af_start')} hint={hasFocuser ? undefined : t('plan.why.no_focuser')} checked={af.at_start === true} disabled={off || !hasFocuser} onChange={(on) => edit((x) => { x.autofocus = { ...(x.autofocus ?? {}), at_start: on } })} />
            <Switch label={t('deepsky.af_every')} hint={hasFocuser ? undefined : t('plan.why.no_focuser')} checked={af.every_frames != null} disabled={off || !hasFocuser} onChange={(on) => edit((x) => { x.autofocus = { ...(x.autofocus ?? {}), every_frames: on ? 20 : null } })} />
            {af.every_frames != null && <NumberField label={t('deepsky.af_every_n')} value={af.every_frames} min={1} max={10000} disabled={off || !hasFocuser} onSet={(v) => edit((x) => { x.autofocus = { ...(x.autofocus ?? {}), every_frames: Math.round(v) } })} />}
            <p className="hint-text" data-testid="ds-af-note">{t('plan.autofocus_note')}</p>
            <p className="ds-facts"><Term id="dither" /></p>
            <Switch label={t('deepsky.dither')} hint={ditherWhy ?? t('deepsky.dither_hint')} checked={!!tg.dither && !ditherWhy} disabled={off || !!ditherWhy} onChange={(on) => edit((x) => { x.dither = on ? { every_frames: 1, arcsec: 10, settle_s: 5 } : null })} />
            {tg.dither && !ditherWhy && (
              <div className="tform-grid">
                <NumberField label={t('deepsky.dither_every')} value={tg.dither.every_frames} min={1} max={100} disabled={off} onSet={(v) => edit((x) => { if (x.dither) x.dither.every_frames = Math.round(v) })} />
                <NumberField label={t('deepsky.dither_arcsec')} value={tg.dither.arcsec} min={1} max={60} disabled={off} onSet={(v) => edit((x) => { if (x.dither) x.dither.arcsec = Math.round(v) })} />
                <NumberField label={t('deepsky.dither_settle')} value={tg.dither.settle_s} min={0} max={120} disabled={off} onSet={(v) => edit((x) => { if (x.dither) x.dither.settle_s = Math.round(v) })} />
              </div>
            )}
          </div>
          <Segmented label={t('deepsky.files')} value={format} options={[{ id: 'fits', label: t('deepsky.files_fits') }, { id: 'ser', label: t('deepsky.files_ser') }]} onChange={(v) => edit((_, fm) => { fm.defaults = { ...(fm.defaults ?? {}), format: v } })} disabled={off} />
          <p className="hint-text">{t(format === 'fits' ? 'deepsky.files_fits_note' : 'deepsky.files_ser_note')}</p>
          <PlanSettings status={status} core={setCore} off={off} />
          <p className="ds-facts" data-testid="ds-total">{t('deepsky.total', { frames: tot.frames, each: span(activeBlocks(tg).length === 1 ? activeBlocks(tg)[0].exposure_s || seconds : tot.frames ? tot.seconds / tot.frames : seconds), total: span(tot.seconds) })}</p>
          <p className="hint-text">{t('deepsky.unguided_note')}</p>
        </>
      )}
      <Issues issues={issues} testid="ds-target-issues" />
      {fw && core.planned && <p className="hint-text" data-testid="ds-flip-why">{fw}</p>}
      <ErrorLine error={err || startErr || (problem && problem.kind !== 'stale' ? problem.text : null)} />
      <button type="button" className="primary" data-testid="ds-form-start" disabled={!!why || starting} aria-describedby={why ? 'ds-form-why' : undefined} onClick={() => void start()}>{t('deepsky.start', { count: frames })}</button>
      {why && <p className="hint-text" id="ds-form-why" data-why="">{why}</p>}
    </div>
  )
}
