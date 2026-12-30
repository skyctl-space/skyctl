import { Badge } from '../../components/Badge'
import { Fragment, useState, useSyncExternalStore, type ReactNode } from 'react'
import type { Status } from '../../api'
import { FilterWheelPanel } from '../../components/FilterWheelPanel'
import { Disclosure, ErrorLine, Switch, ToneIcon, useAction, type Tone } from '../../components/ui'
import { ChoiceControl } from '../../components/ChoiceControl'
import { Slider } from '../../components/CameraTab'
import { api } from '../../api'
import { ProfilePicker } from '../../components/Profile'
import { GainCheck } from '../../components/GainCheck'
import { isSun, profileOf } from '../../profile'
import { controlLabel, t } from '../../i18n'
import { openSettings } from '../../boxsettings/route'
import { setSelection, useSelection } from '../../shell/selection'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { focus } from '../focus'
import { mount, rotator } from '../mount'
import { polar } from '../polar'
import { Device, KINDS, type Kind } from './Device'
import { GuideCameraDevice } from './GuideCamera'
import { FocuserInspector, focuserSettingsActions } from './FocuserInspector'
import { GuideInspector } from './GuideInspector'
import { guiding } from '../guiding'
import { calibration, cameraExtras, cover, optics } from './index'
import { liveView } from '../real'
import { BeforeNight, useTaskBadges } from './BeforeNight'
import { useBox } from './box'
import { CameraDisconnect, DarksMatch } from './CameraInspector'
import { deviceCount, drawingName, Rig } from './Rig'
import { useRigSpec } from './rigSpec'
import { deviceState } from './state'

/**
 * Equipment is the rig drawn with a callout per device and the evening's tasks under it (approved visual design, `03-equipment.html`), or, by the Picture / List
 * switch, one list (cohesion K7: screen readers, a tablet held upright). Either way ONE Inspector shows the chosen device. Nothing here sends a command by itself.
 */
export type RowId = 'optics' | 'camera' | 'guide_camera' | 'mount' | 'focuser' | 'filter_wheel' | 'rotator' | 'flat_cover' | 'box' | 'polar' | 'autofocus' | 'calibration'
interface RowDef { id: RowId; group: 'optics' | 'devices' | 'tasks'; title: string; line: (s: Status | null) => string | null; connected?: (s: Status) => boolean; state?: (s: Status) => TaskState }
/** A task row's state: a tone (shape and word, never colour alone), a key and its parameters. Read from fields the status already has; nothing is remembered here. */
export interface TaskState { tone: Tone; key: string; params?: Record<string, string | number> }

const msg = (spec: Partial<PanelSpec>, s: Status | null) => {
  const m = spec.summary?.({ status: s })
  return m ? t(m.text.key, m.text.params) : null
}
const kindRow = (k: Kind, line: RowDef['line']): RowDef => ({ id: k.id, group: 'devices', title: `deepsky.devices.${k.id}`, line, connected: (s) => k.name(s) !== null })

/** Polar alignment keeps no result in the status: the row says only whether it can start (the mount, the camera and the solver). */
export const polarState = (s: Status): TaskState => s.polar ? { tone: s.polar.state === 'failed' ? 'bad' : s.polar.state === 'stopped' ? 'warn' : s.polar.state === 'done' ? 'ok' : 'rec', key: s.polar.state === 'failed' ? 'deepsky.equipment.state_failed' : s.polar.state === 'stopped' ? 'deepsky.equipment.state_stopped' : s.polar.state === 'done' ? 'deepsky.equipment.state_ready' : 'deepsky.equipment.state_running' } : s.mount && s.camera && s.solver?.ready ? { tone: 'ok', key: 'deepsky.equipment.state_ready' } : { tone: 'off', key: 'deepsky.equipment.state_not_ready' }
/** Autofocus: from `star_focus` (the last run since the box started) and the focuser. */
export const autofocusState = (s: Status, now: Date = new Date()): TaskState => {
  const f = s.star_focus
  if (!s.focuser) return { tone: 'off', key: 'deepsky.equipment.state_not_ready' }
  if (!f) return { tone: 'info', key: 'deepsky.equipment.state_not_run' }
  if (f.phase === 'running') return { tone: 'rec', key: 'deepsky.equipment.state_running' }
  if (f.phase === 'failed') return { tone: 'bad', key: 'deepsky.equipment.state_failed' }
  if (f.phase === 'stopped') return { tone: 'warn', key: 'deepsky.equipment.state_stopped' }
  const at = f.ended_unix != null ? new Date(f.ended_unix * 1000) : null
  return at && at.toDateString() === now.toDateString() ? { tone: 'ok', key: 'deepsky.equipment.state_done_today' } : { tone: 'warn', key: 'deepsky.equipment.state_done_earlier' }
}
/** Darks and flats: a master that is missing, or applied but not fitting the camera now (`differs`, `matches_camera`), or all in place. */
export const calibrationState = (s: Status): TaskState => {
  if (!s.camera) return { tone: 'off', key: 'deepsky.equipment.state_not_ready' }
  const d = s.darks, f = s.flats
  const missing = (d?.available ? 0 : 1) + (f?.available ? 0 : 1)
  if (missing) return { tone: 'warn', key: 'deepsky.equipment.state_missing', params: { count: missing } }
  if ((d?.applied && !d.matches_camera) || (f?.applied && f.differs.length > 0)) return { tone: 'warn', key: 'deepsky.equipment.state_redo' }
  return { tone: 'ok', key: 'deepsky.equipment.state_ready' }
}
const ROWS: RowDef[] = [
  { id: 'optics', group: 'optics', title: 'deepsky.p_optics', line: (s) => msg(optics, s) },
  kindRow(KINDS.camera, (s) => (s?.camera ? msg(cameraExtras, s) : null)),
  { id: 'guide_camera', group: 'devices', title: 'deepsky.devices.guide_camera', line: (s) => s?.guide_camera?.scale_arcsec_px != null ? t('deepsky.devices.guide_scale_line', { scale: s.guide_camera.scale_arcsec_px.toFixed(2) }) : s?.guide_camera ? t('deepsky.devices.guide_scale_unset') : null, connected: (s) => !!s.guide_camera },
  kindRow(KINDS.mount, (s) => (s?.mount ? msg(mount, s) : null)),
  kindRow(KINDS.focuser, (s) => (s?.focuser ? msg(focus, s) : null)),
  kindRow(KINDS.filter_wheel, (s) => (s?.filter_wheel ? s.filter_wheel.filters.join(' ') : null)),
  kindRow(KINDS.rotator, (s) => (s?.rotator ? msg(rotator, s) : null)),
  kindRow(KINDS.flat_cover, () => null),
  { id: 'box', group: 'devices', title: 'deepsky.rig.box', line: () => null, connected: () => true },
  { id: 'polar', group: 'tasks', title: 'deepsky.p_polar', line: (s) => msg(polar, s), state: polarState },
  { id: 'autofocus', group: 'tasks', title: 'deepsky.equipment.autofocus', line: (s) => msg(focus, s), state: autofocusState },
  { id: 'calibration', group: 'tasks', title: 'deepsky.equipment.darks_flats', line: (s) => msg(calibration, s), state: calibrationState },
]
const GROUPS: RowDef['group'][] = ['optics', 'devices', 'tasks']

/**
 * The task sheet (cohesion design K7, `09-tasks.html`): a task row (polar alignment, autofocus, darks and flats) opens its body as a sheet in the column, and the
 * Live view takes the place of the list beside it, so the stars stay in view while the person works. Close gives the list back. A task never starts by being opened.
 */
const TASK_ROWS: RowId[] = ['polar', 'autofocus', 'calibration']
let taskOpen = false
const taskListeners = new Set<() => void>()
const setTaskOpen = (v: boolean) => { if (taskOpen !== v) { taskOpen = v; taskListeners.forEach((f) => f()) } }
const useTaskOpen = () => useSyncExternalStore((f) => { taskListeners.add(f); return () => { taskListeners.delete(f) } }, () => taskOpen)
const DEFAULT: RowId = 'camera'

type View = 'picture' | 'list'
const VIEW_KEY = 'skyctl.equipment.view'
let view: View | null = (() => { try { const v = localStorage.getItem(VIEW_KEY); return v === 'picture' || v === 'list' ? v : null } catch { return null } })()
const viewListeners = new Set<() => void>()
const setView = (v: View) => { view = v; try { localStorage.setItem(VIEW_KEY, v) } catch { /* kept for this page */ } viewListeners.forEach((f) => f()) }
/** The person's choice, else the picture; a tablet held upright starts with the list. */
const useView = (c: PanelCtx): View => useSyncExternalStore((f) => { viewListeners.add(f); return () => { viewListeners.delete(f) } }, () => view) ?? (c.size === 'tablet' && c.orientation === 'portrait' ? 'list' : 'picture')

const useRow = (): [RowId, (id: RowId) => void] => {
  const [sel] = useSelection('equipment')
  const id = (ROWS.find((r) => r.id === sel)?.id ?? DEFAULT) as RowId
  return [id, (v) => { setSelection('equipment', v); setTaskOpen(TASK_ROWS.includes(v)) }]
}

/** A phone reads the devices and what is connected; it does not act (the solar screen's rule), so it keeps the plain rows. */
function PhoneList({ c }: { c: PanelCtx }) {
  const s = c.status!
  return (
    <div className="ds-devices">
      {Object.values(KINDS).map((k) => (
        <Fragment key={k.id}>
          <Device kind={k} status={s} readOnly />
          {k.id === 'camera' && <GuideCameraDevice status={s} />}
        </Fragment>
      ))}
    </div>
  )
}

function Row({ r, c, on, pick, task }: { r: RowDef; c: PanelCtx; on: boolean; pick: () => void; task?: { tone: Tone; text: string } }) {
  const s = c.status
  const line = r.line(s)
  const name = r.group === 'devices' && r.id !== 'box' ? (s && r.id !== 'guide_camera' ? KINDS[r.id as Kind['id']].name(s) : s?.guide_camera?.name ?? null) : null
  const up = !!s && !!r.connected?.(s)
  const st = s ? r.state?.(s) : undefined
  return (
    <li>
      <button type="button" className={`eq-row${on ? ' on' : ''}`} data-testid={`eq-row-${r.id}`} data-device={r.group === 'devices' ? r.id : undefined} aria-pressed={on} onClick={pick}>
        <span className="eq-name">{t(r.title)}</span>
        {r.group === 'optics' && s?.rig?.setup && <Badge className="eq-badge" data-testid="eq-state-optics">{t('deepsky.rig.in_use')}</Badge>}
        {r.group === 'devices' && (
          <Badge tone={up ? 'ok' : 'plain'} className="eq-badge" icon={<ToneIcon tone={up ? 'ok' : 'off'} size={10} />}>{up ? t('deepsky.equipment.connected') : t('deepsky.devices.not_connected')}</Badge>
        )}
        {r.group === 'tasks' && st && task && <span className={`badge eq-badge ${task.tone}`} data-testid={`eq-state-${r.id}`} data-state={st.key.split('state_')[1]}><ToneIcon tone={task.tone} size={10} /> {task.text}</span>}
        {(name || line) && <span className="eq-line">{[name, line].filter(Boolean).join(' · ')}</span>}
      </button>
    </li>
  )
}

/** The list (`ds.devices`): optics, devices and tasks, one row each. */
export function EquipmentList({ c }: { c: PanelCtx }) {
  const [sel, pick] = useRow()
  // a tablet held upright has no column beside the list (the shell docks it only beside): the chosen row's Inspector opens as a sheet over the list instead
  const upright = c.size === 'tablet' && c.orientation === 'portrait'
  const [sheet, setSheet] = useState(false)
  const task = useTaskOpen() && TASK_ROWS.includes(sel)
  const shown = useView(c)
  // only the list draws these: the drawing's tiles read their own
  const tasks = useTaskBadges(shown === 'list' && !task && !c.phone ? c.status ?? null : null)
  if (!c.status) return null
  if (c.phone) return <PhoneList c={c} />
  if (task && !upright) return <div className="eq-live" data-testid="eq-live">{liveView.render!(c)}</div>
  if (upright && sheet) return (
    <div className="eq-sheet" role="dialog" aria-label={t(ROWS.find((x) => x.id === sel)!.title)} data-testid="eq-sheet">
      <button type="button" className="eq-sheet-close" data-testid="eq-sheet-close" onClick={() => setSheet(false)}>{t('deepsky.close')}</button>
      <EquipmentInspector c={c} />
    </div>
  )
  if (shown === 'picture') {
    const choose = (id: RowId) => { pick(id); setSheet(true) }
    return (
      <div className="rig-view" data-testid="eq-picture">
        <div className="rig-card"><Rig c={c} selected={sel} pick={choose} /></div>
        <BeforeNight status={c.status} open={choose} />
      </div>
    )
  }
  return (
    <div className="eq-list" data-testid="eq-list">
      {GROUPS.map((g) => (
        <section key={g} aria-label={t(`deepsky.equipment.group_${g}`)}>
          <h3>{t(`deepsky.equipment.group_${g}`)}</h3>
          <ul>{ROWS.filter((r) => r.group === g).map((r) => <Row key={r.id} r={r} c={c} task={tasks[r.id]} on={r.id === sel} pick={() => { pick(r.id); setSheet(true) }} />)}</ul>
        </section>
      ))}
      <p className="hint-text"><button type="button" className="quiet" data-testid="eq-storage" onClick={() => openSettings('storage')}>{t('deepsky.equipment.storage_link')}</button></p>
    </div>
  )
}

/**
 * The camera's Advanced fold: every control the camera lists but the exposure (the plan and the Frame own that), the binning and the readout choices, behind ONE fold
 * with the values in its summary. The same sliders and routes as the solar screen's Camera tab; nothing is dropped, nothing is sent from here.
 */
function CameraAdvanced({ s }: { s: Status }) {
  const cam = s.camera
  const { err, run } = useAction()
  if (!cam) return null
  const ctl = cam.controls.filter((c) => c.id !== 'exposure_us')
  const summary = ctl.map((c) => t('deepsky.equipment.adv_item', { label: controlLabel(c.id, c.label).split(' (')[0], value: String(Math.round(c.value * 100) / 100) })).join(', ')
  return (
    <div data-testid="eq-camera-advanced">
      <Disclosure title={t('deepsky.equipment.advanced')} summary={summary}>
        <div data-testid="eq-profile"><ProfilePicker status={s} /></div>
        {cam.cooler?.available && cam.cooler.fan != null && <Switch label={t('coolerpanel.fan')} checked={cam.cooler.fan} onChange={(fan) => { void run(() => api('PUT', '/camera/cooler', { fan })) }} />}
        {cam.cooler?.available && cam.cooler.heater != null && <Switch label={t('coolerpanel.anti_dew_heater')} checked={cam.cooler.heater} onChange={(heater) => { void run(() => api('PUT', '/camera/cooler', { heater })) }} hint={t('coolerpanel.warms_the_window_so_it')} />}
        {cam.cooler?.available && <p className="hint-text">{t('coolerpanel.switching_the_cooler_off_is')}</p>}
        <ErrorLine error={err} />
        {ctl.map((c) => <Slider key={c.id} c={c} run={s.capture.calibration?.kind} />)}
        <ChoiceControl status={s} />
      </Disclosure>
    </div>
  )
}

/**
 * What is imaged (ADR 0087): the profile picker the solar screen has in its Camera tab, here in the camera's row. A box on a Sun profile is OFFERED the Deep sky
 * profile in one line and one button; nothing switches by itself and the person's choice is never overwritten (ADR 0021).
 */
function DeepSkyProfile({ s }: { s: Status }) {
  const p = profileOf(s)
  const { err, run } = useAction()
  return (
    <div className="eq-profile">
      {!s.camera && <div data-testid="eq-profile"><ProfilePicker status={s} /></div>}
      <GainCheck status={s} />
      {isSun(p) && (
        <p className="hint-text" data-testid="eq-profile-offer" role="note">
          {t('profile.offer_deep_sky')}{' '}
          <button type="button" className="quiet" data-testid="eq-profile-switch" onClick={() => { void run(() => api('PUT', '/profile', { id: 'deep_sky' })) }}>{t('profile.offer_switch')}</button>
        </p>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/** The camera: picture first (cooler, its history, the darks), the settings behind Advanced, Disconnect last. */
function Camera({ c }: { c: PanelCtx }) {
  const s = c.status!
  const cam = s.camera
  if (!cam) return <><Device kind={KINDS.camera} status={s} bare /><DeepSkyProfile s={s} />{cameraExtras.render!(c)}</>
  const px = s.optics?.pixel_size_um
  return (
    <>
      <div className="eq-cam"><b>{cam.name}</b>{cam.width > 0 && <span>{px != null ? t('deepsky.rig.sensor_px', { width: cam.width, height: cam.height, pixel: px }) : t('deepsky.rig.sensor_size', { width: cam.width, height: cam.height })}</span>}</div>
      {cameraExtras.render!(c)}
      <DarksMatch status={s} />
      <DeepSkyProfile s={s} />
      <CameraAdvanced s={s} />
      <CameraDisconnect status={s} />
    </>
  )
}

function BoxBody({ c }: { c: PanelCtx }) {
  const b = useBox(c)
  return (
    <div data-testid="eq-box">
      {b && <><p><b>{b.where}</b></p><p className={b.tight ? 'warn' : 'hint-text'}>{b.line}</p></>}
      <button type="button" className="quiet" data-testid="eq-storage" onClick={() => openSettings('storage')}>{t('deepsky.equipment.storage_link')}</button>
    </div>
  )
}

function body(id: RowId, c: PanelCtx): ReactNode {
  const s = c.status!
  switch (id) {
    case 'optics': return optics.render!(c)
    case 'camera': return <Camera c={c} />
    case 'box': return <BoxBody c={c} />
    case 'guide_camera': return <GuideInspector c={c} />
    case 'mount': return s.mount ? mount.render!(c) : <Device kind={KINDS.mount} status={s} bare />
    case 'focuser': return <FocuserInspector c={c} />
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
  const [sel, pick] = useRow()
  const r = ROWS.find((x) => x.id === sel)!
  const upright = c.size === 'tablet' && c.orientation === 'portrait'
  const task = useTaskOpen() && TASK_ROWS.includes(sel) && !c.phone && !upright
  if (!c.status) return null
  if (task) return (
    <div className="eq-task" data-testid="eq-task-sheet" data-row={sel} role="region" aria-label={t(r.title)}>
      <div className="eq-task-head">
        <h3>{t(r.title)}</h3>
        <button type="button" data-testid="eq-task-close" onClick={() => { setTaskOpen(false); pick(DEFAULT) }}>{t('deepsky.close')}</button>
      </div>
      <div className="eq-inspector" data-testid="eq-inspector" data-row={sel}>{body(sel, c)}</div>
    </div>
  )
  return (
    <div className="eq-inspector" data-testid="eq-inspector" data-row={sel}>
      {upright && <h3>{t(r.title)}</h3>}
      {body(sel, c)}
    </div>
  )
}

/** The Inspector's header: the chosen device's name, and its state as a badge. */
export function InspectorTitle() {
  const [sel] = useRow()
  return <>{t(ROWS.find((x) => x.id === sel)!.title)}</>
}
export function InspectorBadge({ c }: { c: PanelCtx }) {
  const [sel] = useRow()
  const box = useBox(c)
  const st = c.status && deviceState(sel, c.status, !!box?.tight)
  return st ? <span className={`badge eq-ins-badge ${st.tone}`} data-testid="eq-ins-state"><ToneIcon tone={st.tone} size={10} /> {t(st.key)}</span> : null
}

/** The drawing's header: how many devices, which drawing, and the Picture / List switch. */
export function EquipmentHeader({ c }: { c: PanelCtx }) {
  const shown = useView(c)
  const task = useTaskOpen()
  if (!c.status || task) return null
  return (
    <div className="eq-head">
      <HeaderFacts status={c.status} />
      <div className="seg" role="group" aria-label={t('deepsky.rig.view')}>
        {(['picture', 'list'] as const).map((v) => <button key={v} type="button" className={shown === v ? 'on' : ''} aria-pressed={shown === v} data-testid={`eq-view-${v}`} onClick={() => setView(v)}>{t(v === 'picture' ? 'deepsky.rig.picture' : 'deepsky.rig.list')}</button>)}
      </div>
    </div>
  )
}
function HeaderFacts({ status }: { status: Status }) {
  const rig = useRigSpec(status)
  const facts = [t('deepsky.rig.devices', { count: deviceCount(status) }), t('deepsky.rig.drawing', { drawing: drawingName(rig) }), rig.oag ? t('deepsky.rig.guiding_oag') : null].filter(Boolean).join(' · ')
  return <span data-testid="eq-head-facts" title={facts}>{facts}</span>
}

/** What the Inspector may send is what the panels it shows may send: their actions, listed under the Inspector's own ids. */
export const inspectorActions = (): PanelSpec['actions'] => ([
  ['optics', optics], ['camera_extras', cameraExtras], ['mount', mount], ['rotator', rotator], ['focus', focus], ['cover', cover], ['polar', polar], ['calibration', calibration], ['guiding', guiding],
] as const).flatMap(([p, spec]) => (spec as Partial<PanelSpec>).actions!.map((a) => ({ ...a, id: `${p}_${a.id}` }))).concat(focuserSettingsActions)
