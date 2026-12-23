import { Fragment, useState, useSyncExternalStore, type ReactNode } from 'react'
import type { Status } from '../../api'
import { FilterWheelPanel } from '../../components/FilterWheelPanel'
import { Disclosure, ErrorLine, ToneIcon, useAction, type Tone } from '../../components/ui'
import { ChoiceControl } from '../../components/ChoiceControl'
import { Slider } from '../../components/CameraTab'
import { api } from '../../api'
import { ProfilePicker } from '../../components/Profile'
import { GainCheck } from '../../components/GainCheck'
import { StillOfferedBeside } from '../../components/StillButton'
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
import { calibration, cameraExtras, cover, optics } from './index'
import { liveView } from '../real'

/**
 * Equipment is one list and one Inspector (cohesion design K7, `08-equipment.html`): the list names what is there, each row with one line and its state; the Inspector shows
 * the chosen row with the controls the panels had before (the same components, the same routes). Tasks are rows too. Nothing here sends a command by itself.
 */
export type RowId = 'optics' | 'camera' | 'guide_camera' | 'mount' | 'focuser' | 'filter_wheel' | 'rotator' | 'flat_cover' | 'polar' | 'autofocus' | 'calibration'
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
  const st = s ? r.state?.(s) : undefined
  return (
    <li>
      <button type="button" className={`eq-row${on ? ' on' : ''}`} data-testid={`eq-row-${r.id}`} data-device={r.group === 'devices' ? r.id : undefined} aria-pressed={on} onClick={pick}>
        <span className="eq-name">{t(r.title)}</span>
        {r.group === 'devices' && (
          <span className="eq-badge"><ToneIcon tone={up ? 'ok' : 'off'} size={12} /> {up ? t('deepsky.equipment.connected') : t('deepsky.devices.not_connected')}</span>
        )}
        {r.group === 'tasks' && st && <span className="eq-badge" data-testid={`eq-state-${r.id}`} data-state={st.key.split('state_')[1]}><ToneIcon tone={st.tone} size={12} /> {t(st.key, st.params)}</span>}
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
  if (!c.status) return null
  if (c.phone) return <PhoneList c={c} />
  if (task && !upright) return (
    // autofocus and polar alignment have their own Switch to Still in the sheet: the live view beside them does not repeat it
    <div className="eq-live" data-testid="eq-live"><StillOfferedBeside.Provider value={sel !== 'calibration'}>{liveView.render!(c)}</StillOfferedBeside.Provider></div>
  )
  if (upright && sheet) return (
    <div className="eq-sheet" role="dialog" aria-label={t(ROWS.find((x) => x.id === sel)!.title)} data-testid="eq-sheet">
      <button type="button" className="eq-sheet-close" data-testid="eq-sheet-close" onClick={() => setSheet(false)}>{t('deepsky.close')}</button>
      <EquipmentInspector c={c} />
    </div>
  )
  return (
    <div className="eq-list" data-testid="eq-list">
      {GROUPS.map((g) => (
        <section key={g} aria-label={t(`deepsky.equipment.group_${g}`)}>
          <h3>{t(`deepsky.equipment.group_${g}`)}</h3>
          <ul>{ROWS.filter((r) => r.group === g).map((r) => <Row key={r.id} r={r} c={c} on={r.id === sel} pick={() => { pick(r.id); setSheet(true) }} />)}</ul>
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
  if (!cam) return null
  const ctl = cam.controls.filter((c) => c.id !== 'exposure_us')
  const hasChoices = (cam.binning_modes?.length ?? 0) > 1 || (cam.choices?.length ?? 0) > 0
  if (!ctl.length && !hasChoices) return null
  const summary = ctl.map((c) => t('deepsky.equipment.adv_item', { label: controlLabel(c.id, c.label).split(' (')[0], value: String(Math.round(c.value * 100) / 100) })).join(', ')
  return (
    <div data-testid="eq-camera-advanced">
      <Disclosure title={t('deepsky.equipment.advanced')} summary={summary}>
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
    <div className="eq-profile" data-testid="eq-profile">
      <ProfilePicker status={s} />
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
    case 'camera': return <><Device kind={KINDS.camera} status={s} bare /><DeepSkyProfile s={s} />{cameraExtras.render!(c)}<CameraAdvanced s={s} /></>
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
  const [sel, pick] = useRow()
  const r = ROWS.find((x) => x.id === sel)!
  const task = useTaskOpen() && TASK_ROWS.includes(sel) && !c.phone && !(c.size === 'tablet' && c.orientation === 'portrait')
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
      <h3>{t(r.title)}</h3>
      {body(sel, c)}
    </div>
  )
}

/** What the Inspector may send is what the panels it shows may send: their actions, listed under the Inspector's own ids. */
export const inspectorActions = (): PanelSpec['actions'] => ([
  ['optics', optics], ['camera_extras', cameraExtras], ['mount', mount], ['rotator', rotator], ['focus', focus], ['cover', cover], ['polar', polar], ['calibration', calibration],
] as const).flatMap(([p, spec]) => (spec as Partial<PanelSpec>).actions!.map((a) => ({ ...a, id: `${p}_${a.id}` })))
