// The deep-sky panel catalogue: every panel of the design, registered where it belongs. Those without behaviour yet say so and what will be there.
import { registerMapOnly, registerPanel, registerToolbarSlot } from '../shell/registry'
import type { PanelSpec, Placement } from '../shell/types'
import { liveView, runState, targetForm } from './real'
import { calibration, cameraExtras, cover, devices, optics } from './devices'
import { audit, diagnostics, journal, mountLog } from './logs'
import { focus } from './focus'
import { framing } from './framing'
import { mount, rotator } from './mount'
import { PlanTargets } from './plan/PlanTargets'
import { TargetCard } from './plan/TargetCard'
import { PlanBar } from './plan/PlanBar'
import { PlanViews } from './plan/Month'
import { DryRun } from './plan/DryRun'
import { Tonight } from './plan/Tonight'
import { Projects } from './plan/Projects'
import { polar } from './polar'
import { library, storage, viewer } from './review'
import { Inspector } from './sequence/Inspector'
import { SequenceBar } from './sequence/SequenceBar'
import { SequenceTree } from './sequence/Tree'
import { GuidingSoon, Soon } from './Soon'

type Extra = Partial<Omit<PanelSpec, 'id' | 'title' | 'icon' | 'workspaces' | 'phone'>>
function panel(id: string, icon: string, workspaces: Placement[], phone: PanelSpec['phone'], extra: Extra = {}) {
  registerPanel({ id: `ds.${id}`, title: `deepsky.p_${id}`, icon, workspaces, phone, minRole: 'controller', data: {}, actions: [], state: () => ({ kind: 'ready' }), render: () => <Soon line={`deepsky.p_${id}_soon`} />, ...extra })
}

/** Plan's toolbar: the plan picker, the night and the chips, then *Tonight* and *Month* (L8a). */
const PlanToolbar = () => <><PlanBar /><PlanViews /></>

/** Sequence, layout A: the side panel's tabs are one stack (Target form, Inspector, Dry run, Tonight; the tree is the second tab, Q10 of sky-map.md is still open), the shown tab is remembered with the layout. */
const TABS = 'ds.target_form'

export function registerDeepSkyPanels() {
  panel('live_view', 'live', [{ workspace: 'monitor', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'frame', order: 60, defaultDock: { '*': 'hidden' } }, { workspace: 'review', order: 60, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'live', readOnly: true }, { canHide: false, minSize: { '*': { w: 480, h: 320 } }, ...liveView })
  panel('run_state', 'run', [{ workspace: 'monitor', order: 20, defaultDock: { '*': { region: 'right' } } }, { workspace: 'sequence', order: 30, defaultDock: { '*': { region: 'right' } } }], { kind: 'glance', order: 1 }, { canHide: false, ...runState })
  panel('guiding', 'monitor', [{ workspace: 'monitor', order: 30, defaultDock: { '*': { region: 'right' } } }, { workspace: 'equipment', order: 60, defaultDock: { '*': 'hidden' } }], { kind: 'glance', order: 3 }, { data: { status: ['guide_camera.*'] }, render: (c) => <GuidingSoon phone={c.phone} status={c.status} /> })
  panel('flip', 'sequence', [{ workspace: 'monitor', order: 40, defaultDock: { '*': { region: 'right', collapsed: true }, tablet: { region: 'right' }, desktop: { region: 'right' } } }, { workspace: 'sequence', order: 60, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'glance', order: 2 })
  panel('image_history', 'review', [{ workspace: 'monitor', order: 50, defaultDock: { '*': { region: 'right', collapsed: true }, tablet: { region: 'right' }, desktop: { region: 'main' } } }, { workspace: 'review', order: 50, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('focus', 'frame', [{ workspace: 'monitor', order: 60, defaultDock: { '*': 'hidden', desktop: { region: 'right', collapsed: true } } }, { workspace: 'equipment', order: 50, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, focus)
  panel('safety', 'alerts', [{ workspace: 'monitor', order: 70, defaultDock: { '*': 'hidden', desktop: { region: 'right', collapsed: true } } }, { workspace: 'equipment', order: 70, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('journal', 'logs', [{ workspace: 'logs', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'monitor', order: 80, defaultDock: { '*': 'hidden', desktop: { region: 'right', collapsed: true } } }], { kind: 'screen', destination: 'more', readOnly: true }, journal)
  panel('framing', 'frame', [{ workspace: 'frame', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'plan', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'sequence', order: 1, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'more', readOnly: true }, { canHide: false, phoneIn: ['plan', 'frame'], minSize: { '*': { w: 560, h: 420 } }, ...framing })
  panel('plan_targets', 'plan', [{ workspace: 'plan', order: 15, defaultDock: { '*': { region: 'right' } } }], { kind: 'screen', destination: 'more', readOnly: true }, {
    data: { status: ['capture.state'] },
    actions: [
      { id: 'edit', route: 'PUT /api/plans/{id}', tag: 'settings', confirm: 'none' },
      { id: 'switch', route: 'PUT /api/plans/active', tag: 'settings', confirm: 'none' },
    ],
    render: (c) => <PlanTargets c={c} />,
  })
  panel('target_planner', 'plan', [{ workspace: 'plan', order: 20, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'screen', destination: 'more', readOnly: true })
  panel('target_card', 'plan', [{ workspace: 'plan', order: 30, defaultDock: { '*': { region: 'right' } } }], { kind: 'screen', destination: 'more', readOnly: true }, {
    data: { status: ['mount.*', 'camera.*', 'capture.state', 'goto', 'site', 'optics.*'] },
    actions: [{ id: 'targets', route: 'POST /api/plans/{id}/targets', tag: 'settings', confirm: 'none' }],
    render: (c) => <TargetCard c={c} />,
  })
  panel('tonight', 'sequence', [{ workspace: 'plan', order: 40, defaultDock: { '*': { region: 'right', collapsed: true }, laptop: { region: 'right' }, desktop: { region: 'right' } } }, { workspace: 'sequence', order: 50, defaultDock: { '*': { region: 'right', stack: TABS } } }], { kind: 'screen', destination: 'more', readOnly: true }, { data: { status: ['capture.state'] }, actions: [], render: (c) => <Tonight c={c} /> })
  panel('framing_numbers', 'more', [{ workspace: 'frame', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, { minSize: { '*': { w: 420, h: 220 } } })
  panel('last_solve', 'glance', [{ workspace: 'frame', order: 30, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('mount', 'scopes', [{ workspace: 'frame', order: 40, defaultDock: { '*': { region: 'right', collapsed: true } } }, { workspace: 'monitor', order: 95, defaultDock: { '*': 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' }, mount)
  panel('rotator', 'theme', [{ workspace: 'frame', order: 50, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, rotator)
  panel('sequence_tree', 'sequence', [{ workspace: 'sequence', order: 10, defaultDock: { '*': { region: 'right', stack: TABS } } }], { kind: 'none', why: 'deepsky.phone_none' }, {
    data: { status: ['plan_run', 'run_recovery'] },
    actions: [],
    render: (c) => <SequenceTree c={c} />,
  })
  panel('target_form', 'plan', [{ workspace: 'sequence', order: 5, defaultDock: { '*': { region: 'right', stack: TABS } } }], { kind: 'none', why: 'deepsky.phone_none' }, targetForm)
  panel('inspector', 'more', [{ workspace: 'sequence', order: 20, defaultDock: { '*': { region: 'right', stack: TABS } } }], { kind: 'none', why: 'deepsky.phone_none' }, {
    data: { status: ['plan_run', 'camera.*', 'filter_wheel', 'capture.state'] },
    actions: [
      { id: 'edit', route: 'PUT /api/plans/{id}', tag: 'settings', confirm: 'none' },
      { id: 'run_edit', route: 'POST /api/run/{id}/edit', tag: 'session', confirm: 'none' },
    ],
    render: (c) => <Inspector c={c} />,
  })
  panel('dry_run', 'run', [{ workspace: 'sequence', order: 40, defaultDock: { '*': { region: 'right', stack: TABS } } }], { kind: 'none', why: 'deepsky.phone_none' }, {
    data: { status: ['capture.state'] },
    actions: [],
    render: (c) => <DryRun c={c} />,
  })
  panel('library', 'review', [{ workspace: 'review', order: 10, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'more', readOnly: true }, library)
  panel('viewer', 'live', [{ workspace: 'review', order: 20, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'more', readOnly: true }, viewer)
  panel('session_report', 'logs', [{ workspace: 'review', order: 30, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'more', readOnly: true })
  panel('storage', 'equipment', [{ workspace: 'review', order: 40, defaultDock: { '*': { region: 'right' } } }, { workspace: 'equipment', order: 80, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'screen', destination: 'more', readOnly: true }, storage)
  panel('ready', 'glance', [{ workspace: 'equipment', order: 5, defaultDock: { '*': { region: 'right', collapsed: true } } }, { workspace: 'sequence', order: 70, defaultDock: { '*': 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('devices', 'equipment', [{ workspace: 'equipment', order: 10, defaultDock: { '*': { region: 'main' } } }, { workspace: 'monitor', order: 90, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'more', readOnly: true }, devices)
  panel('optics', 'live', [{ workspace: 'equipment', order: 30, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, optics)
  panel('calibration', 'review', [{ workspace: 'equipment', order: 40, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, calibration)
  panel('polar', 'plan', [{ workspace: 'equipment', order: 20, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, polar)
  panel('topology', 'scopes', [{ workspace: 'equipment', order: 90, defaultDock: { '*': { region: 'right', collapsed: true } } }, { workspace: 'monitor', order: 99, defaultDock: { '*': 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('guide_log', 'monitor', [{ workspace: 'logs', order: 20, defaultDock: { '*': { region: 'right' } } }], { kind: 'screen', destination: 'more', readOnly: true })
  panel('mount_log', 'logs', [{ workspace: 'logs', order: 30, defaultDock: { '*': { region: 'right' } } }], { kind: 'none', why: 'deepsky.phone_none' }, mountLog)
  panel('audit', 'logs', [{ workspace: 'logs', order: 40, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, { minRole: 'admin', ...audit })
  panel('diagnostics', 'help', [{ workspace: 'logs', order: 50, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, diagnostics)
  panel('roof', 'equipment', [{ workspace: 'equipment', order: 91, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('power_box', 'equipment', [{ workspace: 'equipment', order: 92, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('cover', 'equipment', [{ workspace: 'equipment', order: 93, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, cover)
  panel('camera_extras', 'equipment', [{ workspace: 'equipment', order: 94, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, cameraExtras)
  panel('connect', 'equipment', [{ workspace: 'equipment', order: 95, defaultDock: { '*': { region: 'main', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('uploads', 'equipment', [{ workspace: 'review', order: 60, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('projects', 'plan', [{ workspace: 'plan', order: 50, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' }, { data: { status: ['capture.state'] }, actions: [{ id: 'night', route: 'PUT /api/plans/{id}', tag: 'settings', confirm: 'none' }], render: (c) => <Projects c={c} /> })
  panel('saved_targets', 'plan', [{ workspace: 'plan', order: 60, defaultDock: { '*': { region: 'right', collapsed: true } } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('decision_log', 'logs', [{ workspace: 'sequence', order: 70, defaultDock: { '*': { region: 'right', collapsed: true }, tablet: 'hidden' } }], { kind: 'none', why: 'deepsky.phone_none' })
  panel('fleet', 'scopes', [{ workspace: 'fleet', order: 10, defaultDock: { '*': { region: 'main' } } }], { kind: 'screen', destination: 'scopes', readOnly: true })
  panel('alerts', 'alerts', [{ workspace: 'fleet', order: 20, defaultDock: { '*': { region: 'right' } } }, { workspace: 'monitor', order: 85, defaultDock: { '*': 'hidden' } }], { kind: 'screen', destination: 'alerts', readOnly: true })
  registerToolbarSlot('plan', PlanToolbar)
  registerMapOnly('sequence', 'ds.run_state')
  registerToolbarSlot('sequence', SequenceBar)
}
