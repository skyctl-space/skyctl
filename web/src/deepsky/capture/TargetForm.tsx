import { api } from '../../api'
import { ModeSwitch } from '../../components/LongExposure'
import { FilterPick } from '../../components/FilterPick'
import { ErrorLine, Field, Segmented, Switch, useAction } from '../../components/ui'
import { Term } from '../../components/Term'
import { t } from '../../i18n'
import { openSky } from '../../sky/route'
import type { PanelCtx } from '../../shell/types'
import { Centre } from './Centre'
import { ExposureSelect } from './Exposure'
import { NumberField } from './NumberField'
import { exposureOf, span, usePlan, useStart, type ExtraStep } from './store'

/** One target by hand: its name, the exposure, how many frames, which files, and Start. The sequencer (dusk to dawn, filters, triggers) is not built. */
export function TargetForm({ c }: { c: PanelCtx }) {
  const status = c.status
  const cam = status?.camera
  const m = status?.mount
  const { plan, name, recent, set } = usePlan()
  const { why, still, start, err: startErr, busy: starting } = useStart(status)
  const { err, busy, run } = useAction()
  const idle = !status || status.capture.state === 'idle'
  const exp = exposureOf(status)
  const gain = cam?.controls.find((x) => x.id === 'gain')
  const seconds = exp ? exp.value / 1e6 : 0
  const allFrames = (plan.frames + plan.extra.reduce((a, x) => a + x.frames, 0)) * plan.rounds
  const allSeconds = (plan.frames * seconds + plan.extra.reduce((a, x) => a + x.frames * (x.seconds ?? seconds), 0)) * plan.rounds
  const parked = m?.park === 'parked' || m?.park === 'parking'
  const setStep = (i: number, p: Partial<ExtraStep>) => set({ extra: plan.extra.map((x, j) => (j === i ? { ...x, ...p } : x)) })
  const setControl = (id: string, value: number) => void run(() => api('PUT', '/camera/control', { id, value }))
  return (
    <div className="tform" data-testid="ds-target-form">
      <Field label={t('deepsky.name')} hint={t('deepsky.name_hint')}>
        {(id) => <input id={id} type="text" maxLength={60} value={name} disabled={!idle} onChange={(e) => set({ name: e.target.value })} />}
      </Field>
      <div className="btnrow">
        <button type="button" onClick={() => openSky()}>{t('deepsky.find_target')}</button>
        {plan.name !== null && recent && plan.name !== recent && <button type="button" disabled={!idle} onClick={() => set({ name: null })}>{t('deepsky.use_name', { name: recent })}</button>}
      </div>
      <Centre status={status} idle={idle} still={still} />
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
      {cam && exp && (
        <>
          <ModeSwitch status={status} />
          <div className="tform-grid">
            <Field label={t('longexposure.long_exposure_time')}>{(id) => <ExposureSelect status={status} id={id} disabled={!idle || !still} run={(f) => void run(f)} />}</Field>
            <NumberField label={t('deepsky.seconds')} value={Math.round(seconds * 1000) / 1000} min={exp.min / 1e6} max={exp.max / 1e6} disabled={!idle || !still} onSet={(s) => setControl('exposure_us', s * 1e6)} />
            {gain && <NumberField label={t('deepsky.gain')} value={gain.value} min={gain.min} max={gain.max} disabled={!idle} onSet={(v) => setControl('gain', v)} />}
            <NumberField label={t('deepsky.frames')} value={plan.frames} min={1} max={9999} disabled={!idle} onSet={(v) => set({ frames: Math.round(v) })} />
            <FilterPick status={status} label={t('deepsky.filter')} value={plan.filter} onChange={(filter) => set({ filter })} />
          </div>
          <div className="tform-steps" data-testid="ds-steps">
            {plan.extra.map((x, i) => (
              <div className="tform-grid" key={i} data-testid="ds-step">
                <FilterPick status={status} label={t('deepsky.step_filter', { n: i + 2 })} value={x.filter} onChange={(filter) => setStep(i, { filter })} />
                <NumberField label={t('deepsky.step_frames', { n: i + 2 })} value={x.frames} min={1} max={9999} disabled={!idle} onSet={(v) => setStep(i, { frames: Math.round(v) })} />
                <NumberField label={t('deepsky.step_seconds', { n: i + 2 })} value={x.seconds ?? Math.round(seconds * 1000) / 1000} min={exp.min / 1e6} max={exp.max / 1e6} disabled={!idle} onSet={(v) => setStep(i, { seconds: v })} />
                <button type="button" disabled={!idle} aria-label={t('deepsky.step_remove', { n: i + 2 })} onClick={() => set({ extra: plan.extra.filter((_, j) => j !== i) })}>{t('deepsky.step_remove_short')}</button>
              </div>
            ))}
            <div className="btnrow">
              <button type="button" data-testid="ds-add-step" disabled={!idle || plan.extra.length >= 11} onClick={() => set({ extra: [...plan.extra, { filter: '', frames: plan.frames, seconds: null }] })}>{t('deepsky.step_add')}</button>
              <span className="ds-facts" data-testid="ds-plan-term"><Term id="filter-plan" /></span>
            </div>
            {plan.extra.length > 0 && <NumberField label={t('deepsky.rounds')} value={plan.rounds} min={1} max={100} disabled={!idle} onSet={(v) => set({ rounds: Math.round(v) })} />}
            <p className="hint-text">{t(plan.extra.length > 0 ? 'deepsky.steps_note' : 'deepsky.steps_note_one')}</p>
          </div>
          <div className="tform-night" data-testid="ds-night-ends">
            <p className="ds-facts"><Term id="night-ends" /></p>
            <Switch label={t('deepsky.end_dawn')} hint={status?.sky_sun ? t('deepsky.end_dawn_hint') : t('deepsky.end_dawn_no_site')} checked={plan.endDawn && !!status?.sky_sun} disabled={!idle || !status?.sky_sun} onChange={(endDawn) => set({ endDawn })} />
            <Switch label={t('deepsky.end_low')} hint={m?.pointing?.altitude_deg != null ? t('deepsky.end_low_hint') : t('deepsky.end_low_no_mount')} checked={plan.minAlt !== null && m?.pointing?.altitude_deg != null} disabled={!idle || m?.pointing?.altitude_deg == null} onChange={(on) => set({ minAlt: on ? 30 : null })} />
            {plan.minAlt !== null && m?.pointing?.altitude_deg != null && <NumberField label={t('deepsky.end_low_deg')} value={plan.minAlt} min={0} max={80} disabled={!idle} onSet={(v) => set({ minAlt: Math.round(v) })} />}
            <Segmented label={t('deepsky.then')} value={plan.then} options={[{ id: 'none', label: t('deepsky.then_none') }, { id: 'home', label: t('deepsky.then_home') }, { id: 'park', label: t('deepsky.then_park') }]} onChange={(v) => set({ then: v })} disabled={!idle || !m} />
          </div>
          <Segmented label={t('deepsky.files')} value={plan.format} options={[{ id: 'fits', label: t('deepsky.files_fits') }, { id: 'ser', label: t('deepsky.files_ser') }]} onChange={(format) => set({ format })} disabled={!idle} />
          <p className="hint-text">{t(plan.format === 'fits' ? 'deepsky.files_fits_note' : 'deepsky.files_ser_note')}</p>
          <p className="ds-facts" data-testid="ds-total">{t('deepsky.total', { frames: allFrames, each: span(seconds), total: span(allSeconds) })}</p>
          <p className="hint-text">{t('deepsky.unguided_note')}</p>
        </>
      )}
      <ErrorLine error={err || startErr} />
      <button type="button" className="primary" data-testid="ds-form-start" disabled={!!why || starting} aria-describedby={why ? 'ds-form-why' : undefined} onClick={() => void start()}>{t('deepsky.start', { count: allFrames })}</button>
      {why && <p className="hint-text" id="ds-form-why" data-why="">{why}</p>}
    </div>
  )
}
