import { api } from '../../api'
import { ModeSwitch } from '../../components/LongExposure'
import { FilterPick } from '../../components/FilterPick'
import { ErrorLine, Field, Segmented, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { openSky } from '../../sky/route'
import type { PanelCtx } from '../../shell/types'
import { ExposureSelect } from './Exposure'
import { NumberField } from './NumberField'
import { exposureOf, span, usePlan, useStart } from './store'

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
  const parked = m?.park === 'parked' || m?.park === 'parking'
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
          <Segmented label={t('deepsky.files')} value={plan.format} options={[{ id: 'fits', label: t('deepsky.files_fits') }, { id: 'ser', label: t('deepsky.files_ser') }]} onChange={(format) => set({ format })} disabled={!idle} />
          <p className="hint-text">{t(plan.format === 'fits' ? 'deepsky.files_fits_note' : 'deepsky.files_ser_note')}</p>
          <p className="ds-facts" data-testid="ds-total">{t('deepsky.total', { frames: plan.frames, each: span(seconds), total: span(plan.frames * seconds) })}</p>
          <p className="hint-text">{t('deepsky.unguided_note')}</p>
        </>
      )}
      <ErrorLine error={err || startErr} />
      <button type="button" className="primary" data-testid="ds-form-start" disabled={!!why || starting} aria-describedby={why ? 'ds-form-why' : undefined} onClick={() => void start()}>{t('deepsky.start', { count: plan.frames })}</button>
      {why && <p className="hint-text" id="ds-form-why" data-why="">{why}</p>}
    </div>
  )
}
