import { runBarState } from './runbar/state'
import type { PanelSpec } from '../shell/types'
import { goTo } from '../shell/route'
import { LiveViewBody, ViewSwitch } from './capture/LiveView'
import { RunState } from './capture/RunState'
import { LiveStackBody } from './capture/LiveStack'

/** The panels that show and do something on the box. */
export const liveView: Partial<PanelSpec> = {
  data: { status: ['camera.*', 'capture.state'] },
  actions: [{ id: 'expose', route: 'POST /api/camera/expose', tag: 'session', confirm: 'none' }],
  state: (c) => (c.status?.camera ? { kind: 'ready' } : { kind: 'empty', text: { key: 'deepsky.no_camera' }, next: { label: { key: 'deepsky.open_equipment' }, go: () => goTo('#/equipment') } }),
  header: (c) => (c.phone || c.workspace !== 'monitor' && c.workspace !== 'equipment' ? null : <ViewSwitch c={c} />),
  render: (c) => <LiveViewBody c={c} />,
}

export const runState: Partial<PanelSpec> = {
  data: { status: ['capture.*', 'camera.*'] },
  actions: [
    { id: 'stop_motion', route: 'POST /api/mount/stop', tag: 'session', confirm: 'none', rescue: true },
    { id: 'pause', route: 'POST /api/capture/pause', tag: 'session', confirm: 'none', rescue: true },
    { id: 'resume', route: 'POST /api/capture/resume', tag: 'session', confirm: 'none' },
    { id: 'abort', route: 'POST /api/capture/stop', tag: 'session', confirm: 'inline', rescue: true },
  ],
  summary: (c) => {
    // the run bar's word for the night (a plan run counts: it may wait with no recording)
    const state = runBarState(c.status, null)
    return c.status && c.status.capture.state !== 'idle' ? { text: { key: 'deepsky.capturing' }, tone: 'info' }
      : state === 'ready' || state === 'cannot' || state === 'ended' ? { text: { key: 'runbar.state_ready' }, tone: 'off' }
      : { text: { key: `runbar.state_${state}` }, tone: state === 'failed' || state === 'unsafe' ? 'bad' : state === 'running' ? 'info' : 'warn' }
  },
  render: (c) => <RunState c={c} />,
}

export const liveStack: Partial<PanelSpec> = {
  data: { status: ['live_stack', 'camera.*', 'capture.state', 'plan_run', 'filter_plan', 'guiding.state'] },
  actions: [
    { id: 'start', route: 'POST /api/live-stack/start', tag: 'session', confirm: 'none' },
    { id: 'stop', route: 'POST /api/live-stack/stop', tag: 'session', confirm: 'none' },
    { id: 'display', route: 'PUT /api/live-stack/display', tag: 'session', confirm: 'none' },
    { id: 'reset', route: 'POST /api/live-stack/reset', tag: 'session', confirm: 'none' },
    { id: 'undo', route: 'POST /api/live-stack/undo', tag: 'session', confirm: 'none' },
    { id: 'snapshot', route: 'POST /api/live-stack/snapshot', tag: 'session', confirm: 'none' },
  ],
  summary: (c) => c.status?.live_stack?.state === 'running' ? { text: { key: 'deepsky.ls.state_running' }, tone: 'info' } : { text: { key: 'deepsky.ls.state_idle' }, tone: 'off' },
  render: (c) => <LiveStackBody c={c} />,
}
