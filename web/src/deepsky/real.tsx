import type { PanelSpec } from '../shell/types'
import { openSettings } from '../boxsettings/route'
import { LiveViewBody } from './capture/LiveView'
import { RunFoot, RunState } from './capture/RunState'
import { TargetForm } from './capture/TargetForm'

/** The panels that show and do something on the box. */
export const liveView: Partial<PanelSpec> = {
  data: { status: ['camera.*', 'capture.state'] },
  actions: [{ id: 'expose', route: 'POST /api/camera/expose', tag: 'session', confirm: 'none' }],
  state: (c) => (c.status?.camera ? { kind: 'ready' } : { kind: 'empty', text: { key: 'deepsky.no_camera' }, next: { label: { key: 'deepsky.box_settings' }, go: () => openSettings('box') } }),
  render: (c) => <LiveViewBody c={c} />,
}

export const runState: Partial<PanelSpec> = {
  data: { status: ['capture.*', 'camera.*'] },
  actions: [
    { id: 'stop_motion', route: 'POST /api/mount/stop', tag: 'session', confirm: 'none', rescue: true },
    { id: 'start', route: 'POST /api/capture/sequence', tag: 'session', confirm: 'none' },
    { id: 'pause', route: 'POST /api/capture/pause', tag: 'session', confirm: 'none', rescue: true },
    { id: 'resume', route: 'POST /api/capture/resume', tag: 'session', confirm: 'none' },
    { id: 'abort', route: 'POST /api/capture/stop', tag: 'session', confirm: 'inline', rescue: true },
  ],
  summary: (c) => ({ text: { key: c.status && c.status.capture.state !== 'idle' ? 'deepsky.capturing' : 'deepsky.idle' } }),
  render: (c) => <RunState c={c} />,
  foot: (c) => <RunFoot c={c} />,
}

export const targetForm: Partial<PanelSpec> = {
  data: { status: ['capture.state', 'camera.*', 'mount.*'] },
  actions: [{ id: 'start', route: 'POST /api/capture/sequence', tag: 'session', confirm: 'none' }],
  render: (c) => <TargetForm c={c} />,
}
