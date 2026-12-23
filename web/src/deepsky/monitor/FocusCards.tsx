import { useState } from 'react'
import { api, type Status } from '../../api'
import { useExposureProgress } from '../../components/LongExposure'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { usePlans } from '../plan/api'
import { notReadyWhy } from '../singleExposures'
import { ExposureSelect } from '../capture/Exposure'
import { AutofocusControl } from '../capture/FocusAssist'
import { NumberField } from '../capture/NumberField'
import { focuserWhy } from './data'

const STEPS = [-100, -10, 10, 100]

/** The four nudges of the approved drawings (the Monitor's card and Equipment's Focuser Inspector), greyed with their reason. */
export function FocuserNudges({ status, act }: { status: Status | null; act: ReturnType<typeof useAction> }) {
  const f = status?.focuser
  const why = focuserWhy(status)
  return (
    <>
      <div className="mon-steps">
        {STEPS.map((n) => <button key={n} type="button" data-testid={`mon-step-${n}`} disabled={!!why || !f || act.busy || (n < 0 ? f.position <= 0 : f.position >= f.max_step)} aria-describedby={why ? 'mon-focuser-why' : undefined} onClick={() => void act.run(() => api('POST', '/focuser/move', { by: n }))}>{n > 0 ? `+${n}` : `−${-n}`}</button>)}
      </div>
      {why && <p className="hint-text" id="mon-focuser-why" data-why="">{why}</p>}
    </>
  )
}

/** The Monitor's Focuser card (visual/08-monitor-focus): the position, four steps, Autofocus. The full pad and the curve stay in Equipment. */
export function FocuserCard({ c }: { c: PanelCtx }) {
  const status = c.status
  const f = status?.focuser
  const act = useAction()
  const filter = status?.filter_wheel?.filter
  return (
    <div className="mon-focuser" data-testid="mon-focuser">
      {f && <p className="mon-big"><b data-testid="mon-focuser-at">{f.position}</b><span>{f.temperature_c != null ? t('deepsky.mon.steps_temp', { temp: f.temperature_c.toFixed(1) }) : t('deepsky.mon.steps')}</span></p>}
      <FocuserNudges status={status} act={act} />
      <AutofocusControl status={status} />
      {!!f && filter && <p className="hint-text">{t('deepsky.mon.autofocus_filter', { filter })}</p>}
      <ErrorLine error={act.err} />
    </div>
  )
}

/** Test frames from the Focus assist view: the filter (the wheel turns to it), the exposure and how many; *Take one* is not saved. */
function TakeFramesBody({ c }: { c: PanelCtx }) {
  const status = c.status
  const cam = status?.camera
  const wheel = status?.filter_wheel
  const progress = useExposureProgress(status)
  const { err, busy, run } = useAction()
  const [frames, setFrames] = useState(10)
  const format = usePlans().doc?.form.defaults?.format ?? 'fits'
  const idle = status?.capture.state === 'idle'
  const why = !cam ? t('deepsky.why_no_camera') : !idle ? t('deepsky.why_recording') : status?.capture.paused ? t('deepsky.why_paused') : status?.guiding.state === 'calibrating' ? t('deepsky.why_calibrating') : notReadyWhy(status)
  return (
    <div className="mon-take" data-testid="mon-take">
      <div className="mon-fields">
        {wheel && (
          <label>{t('deepsky.mon.filter')}
            <select data-testid="mon-filter" disabled={!idle || busy || wheel.moving} value={wheel.filter ?? ''} onChange={(e) => void run(() => api('POST', '/filter-wheel/select', { name: e.target.value }))}>
              {!wheel.filter && <option value="">{t('deepsky.plan_no_filter')}</option>}
              {wheel.filters.filter(Boolean).map((f) => <option key={f} value={f}>{f}</option>)}
            </select>
          </label>
        )}
        <div><span>{t('deepsky.mon.exposure')}</span><ExposureSelect status={status} disabled={!idle} run={(f) => void run(f)} /></div>
        <NumberField label={t('deepsky.mon.frames_label')} value={frames} min={1} max={100000} disabled={!idle} onSet={(v) => setFrames(Math.round(v))} />
      </div>
      <div className="mon-two">
        <button type="button" data-testid="ds-expose" disabled={!!why || busy || !!progress} aria-describedby={why ? 'mon-take-why' : undefined} onClick={() => void run(() => api('POST', '/camera/expose'))}>{t('deepsky.test_exposure')}</button>
        <button type="button" data-testid="ds-save-frames" disabled={!!why || busy} aria-describedby={why ? 'mon-take-why' : undefined} onClick={() => void run(() => api('POST', '/capture/sequence', { frames, format }))}>{t('deepsky.save_frames', { count: frames })}</button>
      </div>
      {why ? <p className="hint-text" id="mon-take-why" data-why="">{why}</p> : <p className="hint-text">{t('deepsky.mon.take_note')}</p>}
      <ErrorLine error={err} />
    </div>
  )
}

export const takeFrames: Partial<PanelSpec> = {
  data: { status: ['camera.*', 'filter_wheel.*', 'capture.state'] },
  actions: [
    { id: 'expose', route: 'POST /api/camera/expose', tag: 'session', confirm: 'none' },
    { id: 'take', route: 'POST /api/capture/sequence', tag: 'session', confirm: 'none' },
    { id: 'filter', route: 'POST /api/filter-wheel/select', tag: 'session', confirm: 'none' },
  ],
  render: (c) => <TakeFramesBody c={c} />,
}
