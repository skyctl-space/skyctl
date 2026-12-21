import { Fragment, useState } from 'react'
import { DarksFlatsBody } from '../../components/DarksFlats'
import { calibrationLine } from '../../components/CalibrationModal'
import { CoolerPanel } from '../../components/CoolerPanel'
import { FilterWheelPanel } from '../../components/FilterWheelPanel'
import { FlatCoverBody } from '../../components/FlatCoverCard'
import { OpticalSetupPicker, OpticalSetupsModal } from '../../components/OpticalSetups'
import { t } from '../../i18n'
import type { ActionSpec, PanelCtx, PanelSpec } from '../../shell/types'
import { Device, KINDS } from './Device'
import { GuideCameraDevice } from './GuideCamera'

const list = Object.values(KINDS)
const connects: ActionSpec[] = list.flatMap((k) => [
  { id: `open_${k.id}`, route: `POST /api${k.open ?? '/mount/connect'}`, tag: 'session' as const, confirm: 'none' as const },
  { id: `close_${k.id}`, route: `POST /api${k.close}`, tag: 'session' as const, confirm: 'none' as const },
])

export const devices: Partial<PanelSpec> = {
  data: { status: ['camera.*', 'guide_camera.*', 'mount.*', 'focuser.*', 'filter_wheel.*', 'rotator.*', 'flat_cover.*'] },
  actions: [...connects,
    { id: 'open_guide_camera', route: 'POST /api/guide-camera/connect', tag: 'session', confirm: 'none' },
    { id: 'close_guide_camera', route: 'POST /api/guide-camera/disconnect', tag: 'session', confirm: 'none' },
    { id: 'guide_camera_settings', route: 'PUT /api/guide-camera/settings', tag: 'settings', confirm: 'none' },
    { id: 'filter_settings', route: 'PUT /api/filter-wheel/settings', tag: 'settings', confirm: 'none' }],
  summary: (c) => ({ text: { key: 'deepsky.devices.connected_count', params: { count: c.status ? list.filter((k) => k.name(c.status!) !== null).length : 0 } } }),
  render: (c) => c.status && (
    <div className="ds-devices">
      {list.map((k) => (
        <Fragment key={k.id}>
          {/* the solar screen's filter names and slot count are inside the wheel's own card (a phone only reads) */}
          <Device kind={k} status={c.status!} readOnly={c.phone}>
            {k.id === 'filter_wheel' && c.status!.filter_wheel && !c.phone && <div className="ds-device-extra" data-testid="ds-filter-names"><FilterWheelPanel status={c.status} inList /></div>}
          </Device>
          {/* a second camera that only guides (ADR 0083): its own row under the main camera's */}
          {k.id === 'camera' && <GuideCameraDevice status={c.status!} readOnly={c.phone} />}
        </Fragment>
      ))}
    </div>
  ),
}

/** The camera's cooler, the solar screen's own section (switch, target, power, history, fan, anti-dew); the person's controls, never sent from code. */
export const cameraExtras: Partial<PanelSpec> = {
  data: { status: ['camera.cooler', 'camera.name'] },
  actions: [{ id: 'cooler', route: 'PUT /api/camera/cooler', tag: 'moves', confirm: 'none' }],
  summary: (c) => { const k = c.status?.camera?.cooler; return k?.available ? { text: { key: k.on ? 'deepsky.camera_extras_on' : 'deepsky.camera_extras_off' } } : { text: { key: 'deepsky.camera_extras_none' } } },
  render: (c) => {
    const k = c.status?.camera?.cooler
    if (!c.status?.camera) return <p className="hint-text" data-why="">{t('deepsky.camera_extras_no_camera')}</p>
    if (!k?.available) return <p className="hint-text" data-why="">{t('deepsky.camera_extras_none')}</p>
    return <div data-testid="ds-cooler"><CoolerPanel cooler={k} /></div>
  },
}

function Optics({ c }: { c: PanelCtx }) {
  const [manage, setManage] = useState(false)
  const o = c.status?.optics
  const row = (label: string, value: string | null) => <><dt>{t(label)}</dt><dd>{value ?? t('deepsky.devices.unknown')}</dd></>
  return (
    <div className="ds-optics">
      <OpticalSetupPicker status={c.status} openManager={() => setManage(true)} modalOpen={manage} />
      <dl className="ds-facts">
        {row('deepsky.devices.focal_length', o?.effective_focal_mm != null ? `${Math.round(o.effective_focal_mm)} mm` : null)}
        {row('deepsky.devices.pixel_size', o?.pixel_size_um != null ? `${o.pixel_size_um} µm` : null)}
        {row('deepsky.devices.scale', o?.scale_arcsec_per_px != null ? `${o.scale_arcsec_per_px.toFixed(2)}″/px` : null)}
      </dl>
      <p className="hint-text" data-why="">{t('deepsky.devices.offsets_soon')}</p>
      {manage && <OpticalSetupsModal status={c.status} onClose={() => setManage(false)} />}
    </div>
  )
}

export const optics: Partial<PanelSpec> = {
  data: { status: ['optics.*', 'capture.state'] },
  actions: [
    { id: 'apply', route: 'POST /api/optics/setups/:name/apply', tag: 'settings', confirm: 'none' },
    { id: 'save', route: 'PUT /api/optics/setups/:name', tag: 'settings', confirm: 'none' },
    { id: 'delete', route: 'DELETE /api/optics/setups/:name', tag: 'destructive', confirm: 'inline' },
  ],
  summary: (c) => c.status?.optics?.setup?.active ? { text: { key: 'deepsky.devices.setup_name', params: { name: c.status.optics.setup.active } } } : { text: { key: 'deepsky.devices.no_setup' } },
  render: (c) => <Optics c={c} />,
}

export const cover: Partial<PanelSpec> = {
  data: { status: ['flat_cover.*', 'capture.state'] },
  actions: [
    { id: 'connect', route: 'POST /api/flat-cover/connect', tag: 'session', confirm: 'none' },
    { id: 'disconnect', route: 'POST /api/flat-cover/disconnect', tag: 'session', confirm: 'none' },
    { id: 'cap', route: 'POST /api/flat-cover/cap', tag: 'moves', confirm: 'inline' },
    { id: 'light', route: 'POST /api/flat-cover/light', tag: 'session', confirm: 'none' },
  ],
  render: (c) => c.status && (
    <>
      {c.status.flat_cover && <FlatCoverBody status={c.status} ask />}
      <Device kind={KINDS.flat_cover} status={c.status} />
    </>
  ),
}

function Calibration({ c }: { c: PanelCtx }) {
  const [level, setLevel] = useState<'line' | 'library'>('line')
  return <div className="ds-calibration" data-testid="ds-calibration"><DarksFlatsBody status={c.status} level={level} setLevel={setLevel} /></div>
}

/** The solar screen's Darks and flats sheet in place: the three steps (Take new, Choose, Skip) and the library of masters (what each was taken with, whether it fits the camera now, applied or not). Same routes and guards; the person's own actions, never sent from code. */
export const calibration: Partial<PanelSpec> = {
  data: { status: ['camera.*', 'darks.*', 'flats.*', 'capture.state', 'optics.*', 'filter_wheel.filter'] },
  actions: [
    { id: 'plan', route: 'PUT /api/calibration/plan', tag: 'settings', confirm: 'none' },
    { id: 'dark_applied', route: 'PUT /api/darks/applied', tag: 'settings', confirm: 'none' },
    { id: 'flat_applied', route: 'PUT /api/flats/applied', tag: 'settings', confirm: 'none' },
    { id: 'darks', route: 'POST /api/capture/darks', tag: 'session', confirm: 'inline' },
    { id: 'flats', route: 'POST /api/capture/flats', tag: 'session', confirm: 'inline' },
    { id: 'flat_darks', route: 'POST /api/capture/flat-darks', tag: 'session', confirm: 'inline' },
  ],
  summary: (c) => c.status?.camera ? { text: { key: 'deepsky.calibration_line', params: { line: calibrationLine(c.status) } } } : { text: { key: 'deepsky.calibration_no_camera' } },
  render: (c) => c.status?.camera ? <Calibration c={c} /> : <p className="hint-text" data-why="">{t('deepsky.calibration_no_camera')}</p>,
}
