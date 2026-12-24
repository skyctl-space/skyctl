// The deep-sky panel catalogue: every panel of the design, registered where it belongs. Those without behaviour yet say so and what will be there.
import { registerPanel, registerRunBar, registerToolbarSlot } from '../shell/registry'
import { registerHelp } from '../shell/helpTopics'
import type { PanelSpec, Placement } from '../shell/types'
import { alerts } from './alerts'
import { liveStack, liveView, runState } from './real'
import { calibration, cameraExtras, cover, devices, optics } from './devices'
import { EquipmentHeader, EquipmentInspector, InspectorBadge, inspectorActions, InspectorTitle } from './devices/Equipment'
import { audit, diagnostics, journal, mountLog } from './logs'
import { focus } from './focus'
import { imageHistory } from './history'
import { targets } from './targets/Targets'
import { objectPane } from './targets/ObjectPane'
import { framePicture } from './frame/Picture'
import { framingCard } from './frame/Card'
import { FrameBar } from './frame/Bar'
import { mount, rotator } from './mount'
import { PlanBar } from './plan/PlanBar'
import { Tonight } from './plan/Tonight'
import { LastSolve } from './capture/LastSolve'
import { Projects } from './plan/Projects'
import { polar } from './polar'
import { RunBar } from './runbar/RunBar'
import { nightReview, reviewFiles, reviewTonight } from './review'
import { Inspector } from './sequence/Inspector'
import { SequenceBar } from './sequence/SequenceBar'
import { Night } from './sequence/Night'
import { Soon } from './Soon'
import { guiding } from './guiding'
import { monitorTonight } from './monitor/TonightCard'
import { skyFocus } from './monitor/SkyFocus'
import { takeFrames } from './monitor/FocusCards'
import { grewOf } from './limits/grew'
import { pictureFocus } from '../shell/pictureMode'
import { PhoneStatus } from './phone/PhoneStatus'

type Extra = Partial<Omit<PanelSpec, 'id' | 'title' | 'icon' | 'workspaces' | 'phone'>>
function panel(id: string, icon: string, workspaces: Placement[], phone: PanelSpec['phone'], extra: Extra = {}) {
  registerPanel({ id: `ds.${id}`, title: `deepsky.p_${id}`, icon, workspaces, phone, minRole: 'controller', data: {}, actions: [], state: () => ({ kind: 'ready' }), render: () => <Soon line={`deepsky.p_${id}_soon`} />, ...extra, unbuilt: !extra.render })
  // a built panel has its help (`help.panel.<id>`, the "?" of the header) and the manual page it belongs to; one that is not built has none to give
  if (extra.render) registerHelp({ id: `ds.${id}`, title: `deepsky.p_${id}`, key: `help.panel.${id}`, manual: MANUAL[id] ?? 'deep-sky', ...(id === 'inspector' ? { match: '[data-tab="inspector"]' } : {}) })
}

/** The manual page (under docs/guide) of each built panel; the ones not named are in deep-sky.md. */
const SKY = 'deep-sky#targets-and-frame', SEQ = 'deep-sky#the-night-screen', MON = 'deep-sky#the-monitor-and-focus-assist', EQ = 'deep-sky#cooler-filter-names-and-focuser-in-equipment', LOGS = 'deep-sky#logs-and-storage-in-words', REV = 'deep-sky#review-what-the-night-made'
const MANUAL: Record<string, string> = {
  live_view: MON, run_state: MON, focus: MON, monitor_tonight: MON, sky_focus: MON, take_frames: MON, guiding: 'deep-sky#the-guide-camera', image_history: 'deep-sky#image-history',
  targets: SKY, object: SKY, framing: SKY, framing_card: SKY, tonight: SKY, last_solve: SKY, mount: SKY, rotator: SKY, projects: SKY,
  sequence_tree: SEQ, inspector: SEQ,
  devices: EQ, device_inspector: EQ, optics: EQ, polar: EQ, camera_extras: EQ, calibration: 'deep-sky#darks-and-flats-in-equipment', cover: 'deep-sky#darks-and-flats-in-equipment',
  journal: LOGS, mount_log: LOGS, audit: LOGS, diagnostics: LOGS, night_review: REV, review_tonight: REV, review_files: REV,
}


/** Sequence: the Night is the main area; the right column's tabs are one stack (the Inspector, and the strips under it), the shown tab is remembered with the layout. */
const TABS = 'ds.inspector'

export function registerDeepSkyPanels() {
  panel('live_view', 'live', [{ workspace: 'monitor', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'frame', order: 60, defaultDock: { '*': 'hidden' } }, { workspace: 'review', order: 60, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'live', readOnly: true }, { canHide: false, minSize: { '*': { w: 480, h: 320 } }, ...liveView })
  // the phone's status card (K9): what the night does, the next step, the four health chips and the problems with what to do; no placement on a wide screen
  panel('phone_status', 'glance', [], { kind: 'glance', order: 0 }, { data: { status: ['capture.*', 'plan_run', 'run_recovery', 'camera.*', 'mount.*', 'guide.*', 'guide_camera.*', 'focuser.*', 'star_focus', 'usb_trouble'] }, render: (c) => <PhoneStatus c={c} /> })
  // the phone's rescue card only (no wide-screen placement: the run bar and the Monitor's numbers carry the run)
  panel('run_state', 'run', [], { kind: 'glance', order: 1 }, { canHide: false, ...runState })
  panel('live_stack', 'live', [{ workspace: 'monitor', order: 25, defaultDock: { '*': 'hidden' } }], { kind: 'glance', order: 2 }, liveStack)
  // the Monitor's column follows the picture's view (approved visual design): Tonight, Guiding and Sky and focus while it follows the run; Focuser, Take frames and Tonight in Focus assist
  panel('monitor_tonight', 'sequence', [{ workspace: 'monitor', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, monitorTonight)
  panel('take_frames', 'live', [{ workspace: 'monitor', order: 15, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { ...takeFrames, absent: (c) => c.place === 'monitor' && !pictureFocus() })
  panel('sky_focus', 'review', [{ workspace: 'monitor', order: 50, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { ...skyFocus, absent: (c) => c.place === 'monitor' && pictureFocus() })
  panel('guiding', 'monitor', [{ workspace: 'monitor', order: 30, defaultDock: { '*': { region: 'right' } } }, { workspace: 'equipment', order: 60, defaultDock: { '*': 'hidden' } }], { kind: 'glance', order: 3 }, { ...guiding, /* while *Stars grew* is up its card has the room, as drawn (limits/04); Not now brings Guiding back */ absent: (c) => c.place === 'monitor' && (pictureFocus() || (!!grewOf(c.status) && !grewOf(c.status)!.silenced)) })
  panel('flip', 'sequence', [{ workspace: 'monitor', order: 40, defaultDock: { '*': { region: 'right', collapsed: true }, tablet: { region: 'right' }, desktop: { region: 'right' } } }, { workspace: 'sequence', order: 60, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'glance', order: 2 })
  panel('image_history', 'review', [{ workspace: 'review', order: 50, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'more', readOnly: true }, imageHistory)
  panel('focus', 'frame', [{ workspace: 'monitor', order: 12, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { ...focus, absent: (c) => c.place === 'monitor' && !pictureFocus() })
  panel('safety', 'alerts', [{ workspace: 'monitor', order: 70, defaultDock: { '*': 'hidden', desktop: { region: 'right', collapsed: true } } }, { workspace: 'equipment', order: 70, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('journal', 'logs', [{ workspace: 'logs', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'monitor', order: 80, defaultDock: { '*': 'hidden', desktop: { region: 'right', collapsed: true } } }], { kind: 'screen', destination: 'more', readOnly: true }, journal)
  // the three planning screens (approved 2026-12-23, docs/project/deep-sky/planning/): Targets (the list or the sky, the object beside it) and Frame (the picture and its framing)
  panel('targets', 'plan', [{ workspace: 'plan', order: 10, defaultDock: { '*': { region: 'main' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { canHide: false, minSize: { '*': { w: 480, h: 420 } }, ...targets })
  panel('object', 'plan', [{ workspace: 'plan', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { canHide: false, ...objectPane })
  panel('framing', 'frame', [{ workspace: 'frame', order: 10, defaultDock: { '*': { region: 'main' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { canHide: false, minSize: { '*': { w: 480, h: 360 } }, ...framePicture })
  panel('framing_card', 'frame', [{ workspace: 'frame', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { canHide: false, ...framingCard })
  panel('target_planner', 'plan', [{ workspace: 'plan', order: 30, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'more', readOnly: true })
  panel('tonight', 'sequence', [{ workspace: 'plan', order: 40, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'more', readOnly: true }, { data: { status: ['capture.state'] }, actions: [], render: (c) => <Tonight c={c} /> })
  panel('last_solve', 'glance', [{ workspace: 'frame', order: 30, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, {
    data: { status: ['solve.*', 'solver.*', 'camera.*', 'mount.*', 'capture.state', 'goto'] },
    actions: [
      { id: 'solve', route: 'POST /api/solve', tag: 'session', confirm: 'none' },
      { id: 'cancel', route: 'POST /api/solve/cancel', tag: 'session', confirm: 'none' },
      { id: 'sync', route: 'POST /api/solve/sync', tag: 'moves', confirm: 'inline' },
    ],
    render: (c) => <LastSolve c={c} />,
  })
  panel('mount', 'scopes', [{ workspace: 'frame', order: 40, defaultDock: { '*': { region: 'right', collapsed: true } } }, { workspace: 'monitor', order: 95, defaultDock: { '*': 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' }, mount)
  panel('rotator', 'theme', [{ workspace: 'frame', order: 50, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, { ...rotator, absent: (c) => !c.status?.rotator })
  panel('sequence_tree', 'sequence', [{ workspace: 'sequence', order: 10, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'run', readOnly: true }, {
    canHide: false,
    data: { status: ['plan_run', 'run_recovery', 'capture.state'] },
    actions: [],
    render: (c) => <Night c={c} />,
  })
  panel('inspector', 'more', [{ workspace: 'sequence', order: 20, defaultDock: { '*': { region: 'right', stack: TABS } } }], { kind: 'none', why: 'deepsky.phone_none' }, {
    data: { status: ['plan_run', 'camera.*', 'filter_wheel', 'capture.state'] },
    actions: [
      { id: 'edit', route: 'PUT /api/plans/{id}', tag: 'settings', confirm: 'none' },
      { id: 'run_edit', route: 'POST /api/run/{id}/edit', tag: 'session', confirm: 'none' },
    ],
    render: (c) => <Inspector c={c} />,
  })
  // Review (mockup 09-review): what the night made in the main area; tonight's targets and where the files are beside it. No file manager here: Settings > Storage.
  panel('night_review', 'review', [{ workspace: 'review', order: 10, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'more', readOnly: true }, { canHide: false, ...nightReview })
  panel('review_tonight', 'sequence', [{ workspace: 'review', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'screen', destination: 'more', readOnly: true }, reviewTonight)
  panel('review_files', 'review', [{ workspace: 'review', order: 30, defaultDock: { '*': { region: 'right' } } }], { kind: 'screen', destination: 'more', readOnly: true }, reviewFiles)
  panel('ready', 'glance', [{ workspace: 'equipment', order: 5, defaultDock: { '*': { region: 'right', collapsed: true } } }, { workspace: 'sequence', order: 70, defaultDock: { '*': 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('devices', 'equipment', [{ workspace: 'equipment', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'monitor', order: 90, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'more', readOnly: true }, { canHide: false, phoneIn: ['equipment'], ...devices,
    heading: (c) => (c.phone ? null : c.status?.optics?.setup?.active ?? null), header: (c) => (c.phone ? null : <EquipmentHeader c={c} />) })
  // the Inspector of the list: the chosen row's controls (K7); the panels below are its bodies, with no frame of their own
  panel('device_inspector', 'more', [{ workspace: 'equipment', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { canHide: false, data: { status: ['camera.*', 'guide_camera.*', 'guide.*', 'guiding.state', 'mount.*', 'focuser.*', 'filter_wheel.*', 'rotator.*', 'flat_cover.*', 'optics.*', 'star_focus', 'capture.state', 'solver.*', 'darks.*', 'flats.*'] }, actions: inspectorActions(), heading: () => <InspectorTitle />, header: (c) => <InspectorBadge c={c} />, render: (c) => <EquipmentInspector c={c} /> })
  panel('optics', 'live', [], { kind: 'none', why: 'deepsky.phone_none' }, optics)
  panel('calibration', 'review', [], { kind: 'none', why: 'deepsky.phone_none' }, calibration)
  panel('polar', 'plan', [], { kind: 'none', why: 'deepsky.phone_none' }, polar)
  panel('topology', 'scopes', [{ workspace: 'equipment', order: 90, defaultDock: { '*': { region: 'right', collapsed: true } } }, { workspace: 'monitor', order: 99, defaultDock: { '*': 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('guide_log', 'monitor', [{ workspace: 'logs', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'screen', destination: 'more', readOnly: true })
  // Mount commands, the security log and the diagnostics have no card of their own: the Logs screen's menu opens them beside the story
  panel('mount_log', 'logs', [], { kind: 'none', why: 'deepsky.phone_none' }, mountLog)
  panel('audit', 'logs', [], { kind: 'none', why: 'deepsky.phone_none' }, { minRole: 'admin', ...audit })
  panel('diagnostics', 'help', [], { kind: 'none', why: 'deepsky.phone_none' }, diagnostics)
  panel('roof', 'equipment', [{ workspace: 'equipment', order: 91, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('power_box', 'equipment', [{ workspace: 'equipment', order: 92, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('cover', 'equipment', [], { kind: 'none', why: 'deepsky.phone_none' }, cover)
  panel('camera_extras', 'equipment', [], { kind: 'none', why: 'deepsky.phone_none' }, cameraExtras)
  panel('connect', 'equipment', [{ workspace: 'equipment', order: 95, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('uploads', 'equipment', [{ workspace: 'review', order: 60, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('projects', 'plan', [{ workspace: 'plan', order: 50, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, { summary: () => ({ text: { key: 'deepsky.projects_strip' } }), data: { status: ['capture.state'] }, actions: [{ id: 'night', route: 'PUT /api/plans/{id}', tag: 'settings', confirm: 'none' }], render: (c) => <Projects c={c} /> })
  panel('saved_targets', 'plan', [{ workspace: 'plan', order: 60, defaultDock: { '*': 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('decision_log', 'logs', [{ workspace: 'sequence', order: 70, defaultDock: { '*': { region: 'right', collapsed: true }, tablet: 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('fleet', 'scopes', [{ workspace: 'fleet', order: 10, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'scopes', readOnly: true })
  panel('alerts', 'alerts', [{ workspace: 'fleet', order: 20, defaultDock: { '*': { region: 'right' } } }, { workspace: 'monitor', order: 85, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'alerts', readOnly: true }, alerts)
  // the run bar and the Check are not panels; the "?" finds them by where the person touched
  registerHelp({ id: 'runbar', title: 'help.title.runbar', key: 'help.panel.runbar', manual: SEQ, match: '[data-testid="runbar"]' })
  registerHelp({ id: 'check', title: 'help.title.check', key: 'help.panel.check', manual: SEQ, match: '.dry-chip, [data-testid="dry-run"]' })
  registerToolbarSlot('plan', PlanBar)
  registerToolbarSlot('frame', FrameBar)
  registerToolbarSlot('sequence', SequenceBar)
  registerRunBar(RunBar)
}
