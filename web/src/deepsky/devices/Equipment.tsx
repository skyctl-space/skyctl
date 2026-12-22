import { Fragment, type ReactNode } from 'react'
import type { Status } from '../../api'
import { FilterWheelPanel } from '../../components/FilterWheelPanel'
import { ToneIcon } from '../../components/ui'
import { t } from '../../i18n'
import { openSettings } from '../../boxsettings/route'
import { setSelection, useSelection } from '../../shell/selection'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { focus } from '../focus'
import { mount, rotator } from '../mount'
import { polar } from '../polar'
import { Device, KINDS, type Kind } from './Device'
import { GuideCameraDevice } from './GuideCamera'
import { calibration, cameraExtras, cover, optics } from './index'

/**
 * Equipment is one list and one Inspector (cohesion design K7, `08-equipment.html`): the list names what is there, each row with one line and its state; the Inspector shows
 * the chosen row with the controls the panels had before (the same components, the same routes). Tasks are rows too. Nothing here sends a command by itself.
 */
export type RowId = 'optics' | 'camera' | 'guide_camera' | 'mount' | 'focuser' | 'filter_wheel' | 'rotator' | 'flat_cover' | 'polar' | 'autofocus' | 'calibration'
interface RowDef { id: RowId; group: 'optics' | 'devices' | 'tasks'; title: string; line: (s: Status | null) => string | null; connected?: (s: Status) => boolean }

const msg = (spec: Partial<PanelSpec>, s: Status | null) => {
  const m = spec.summary?.({ status: s })
  return m ? t(m.text.key, m.text.params) : null
}
const kindRow = (k: Kind, line: RowDef['line']): RowDef => ({ id: k.id, group: 'devices', title: `deepsky.devices.${k.id}`, line, connected: (s) => k.name(s) !== null })

const ROWS: RowDef[] = [
  { id: 'optics', group: 'optics', title: 'deepsky.p_optics', line: (s) => msg(optics, s) },
  kindRow(KINDS.camera, (s) => (s?.camera ? msg(cameraExtras, s) : null)),
  { id: 'guide_camera', group: 'devices', title: 'deepsky.devices.guide_camera', line: (s) => s?.guide_camera?.scale_arcsec_px != null ? t('deepsky.devices.guide_scale_line', { scale: s.guide_camera.scale_arcsec_px.toFixed(2) }) : s?.guide_camera ? t('deepsky.devices.guide_scale_unset') : null, connected: (s) => !!s.guide_camera },
  kindRow(KINDS.mount, (s) => (s?.mount ? msg(mount, s) : null)),
  kindRow(KINDS.focuser, (s) => (s?.focuser ? msg(focus, s) : null)),
  kindRow(KINDS.filter_wheel, (s) => (s?.filter_wheel ? s.filter_wheel.filters.join(' ') : null)),
  kindRow(KINDS.rotator, (s) => (s?.rotator ? msg(rotator, s) : null)),
  kindRow(KINDS.flat_cover, () => null),
  { id: 'polar', group: 'tasks', title: 'deepsky.p_polar', line: (s) => msg(polar, s) },
  { id: 'autofocus', group: 'tasks', title: 'deepsky.equipment.autofocus', line: (s) => msg(focus, s) },
  { id: 'calibration', group: 'tasks', title: 'deepsky.equipment.darks_flats', line: (s) => msg(calibration, s) },
]
const GROUPS: RowDef['group'][] = ['optics', 'devices', 'tasks']
const DEFAULT: RowId = 'camera'

const useRow = (): [RowId, (id: RowId) => void] => {
  const [sel] = useSelection('equipment')
  const id = (ROWS.find((r) => r.id === sel)?.id ?? DEFAULT) as RowId
  return [id, (v) => setSelection('equipment', v)]
}

/** A phone reads the devices and what is connected; it does not act (the solar screen's rule), so it keeps the plain rows. */
function PhoneList({ c }: { c: PanelCtx }) {
  const s = c.status!
  return (
    <div className="ds-devices">
      {Object.values(KINDS).map((k) => (
        <Fragment key={k.id}>
          <Device kind={k} status={s} readOnly />
          {k.id === 'camera' && <GuideCameraDevice status={s} readOnly />}
        </Fragment>
      ))}
    </div>
  )
}

function Row({ r, c, on, pick }: { r: RowDef; c: PanelCtx; on: boolean; pick: () => void }) {
  const s = c.status
  const line = r.line(s)
  const name = r.group === 'devices' ? (s && r.id !== 'guide_camera' ? KINDS[r.id as Kind['id']].name(s) : s?.guide_camera?.name ?? null) : null
  const up = !!s && !!r.connected?.(s)
  return (
    <li>
      <button type="button" className={`eq-row${on ? ' on' : ''}`} data-testid={`eq-row-${r.id}`} data-device={r.group === 'devices' ? r.id : undefined} aria-pressed={on} onClick={pick}>
        <span className="eq-name">{t(r.title)}</span>
        {r.group === 'devices' && (
          <span className="eq-badge"><ToneIcon tone={up ? 'ok' : 'off'} size={12} /> {up ? t('deepsky.equipment.connected') : t('deepsky.devices.not_connected')}</span>
        )}
        {(name || line) && <span className="eq-line">{[name, line].filter(Boolean).join(' · ')}</span>}
      </button>
    </li>
  )
}

/** The list (`ds.devices`): optics, devices and tasks, one row each. */
export function EquipmentList({ c }: { c: PanelCtx }) {
  const [sel, pick] = useRow()
  if (!c.status) return null
  if (c.phone) return <PhoneList c={c} />
  return (
    <div className="eq-list" data-testid="eq-list">
      {GROUPS.map((g) => (
        <section key={g} aria-label={t(`deepsky.equipment.group_${g}`)}>
          <h3>{t(`deepsky.equipment.group_${g}`)}</h3>
          <ul>{ROWS.filter((r) => r.group === g).map((r) => <Row key={r.id} r={r} c={c} on={r.id === sel} pick={() => pick(r.id)} />)}</ul>
        </section>
      ))}
      <p className="hint-text"><button type="button" className="quiet" data-testid="eq-storage" onClick={() => openSettings('storage')}>{t('deepsky.equipment.storage_link')}</button></p>
    </div>
  )
}

function Focuser({ c }: { c: PanelCtx }) {
  const s = c.status!
  return (
    <>
      <Device kind={KINDS.focuser} status={s} bare />
      {s.focuser && <button type="button" data-testid="eq-open-autofocus" onClick={() => setSelection('equipment', 'autofocus')}>{t('deepsky.equipment.open_autofocus')}</button>}
    </>
  )
}

function body(id: RowId, c: PanelCtx): ReactNode {
  const s = c.status!
  switch (id) {
    case 'optics': return optics.render!(c)
    case 'camera': return <><Device kind={KINDS.camera} status={s} bare />{cameraExtras.render!(c)}</>
    case 'guide_camera': return <GuideCameraDevice status={s} bare />
    case 'mount': return s.mount ? mount.render!(c) : <Device kind={KINDS.mount} status={s} bare />
    case 'focuser': return <Focuser c={c} />
    case 'filter_wheel': return (
      <Device kind={KINDS.filter_wheel} status={s} bare>
        {s.filter_wheel && <div className="ds-device-extra" data-testid="ds-filter-names"><FilterWheelPanel status={s} inList /></div>}
      </Device>
    )
    case 'rotator': return rotator.render!(c)
    case 'flat_cover': return cover.render!(c)
    case 'polar': return polar.render!(c)
    case 'autofocus': return focus.render!(c)
    case 'calibration': return calibration.render!(c)
  }
}

/** The Inspector (`ds.device_inspector`): the chosen row's controls, titled by the row. */
export function EquipmentInspector({ c }: { c: PanelCtx }) {
  const [sel] = useRow()
  const r = ROWS.find((x) => x.id === sel)!
  if (!c.status) return null
  return (
    <div className="eq-inspector" data-testid="eq-inspector" data-row={sel}>
      <h3>{t(r.title)}</h3>
      {body(sel, c)}
    </div>
  )
}

/** What the Inspector may send is what the panels it shows may send: their actions, listed under the Inspector's own ids. */
export const inspectorActions = (): PanelSpec['actions'] => ([
  ['optics', optics], ['camera_extras', cameraExtras], ['mount', mount], ['rotator', rotator], ['focus', focus], ['cover', cover], ['polar', polar], ['calibration', calibration],
] as const).flatMap(([p, spec]) => (spec as Partial<PanelSpec>).actions!.map((a) => ({ ...a, id: `${p}_${a.id}` })))
