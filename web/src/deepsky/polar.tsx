import { PolarAlign } from '../components/PolarAlign'
import type { PanelSpec } from '../shell/types'

/**
 * Polar alignment from plate solves: the same row, steps, advice and routes the solar screen had until it moved here (polar alignment belongs to the
 * deep-sky mode only). It is greyed with its reason, written under it, while the mount, the camera or the solver is missing.
 */
export const polar: Partial<PanelSpec> = {
  data: { status: ['mount.*', 'camera.*', 'solver.*', 'solve', 'goto', 'site'] },
  actions: [
    { id: 'solve', route: 'POST /api/solve', tag: 'session', confirm: 'none' },
    { id: 'goto', route: 'POST /api/mount/goto', tag: 'moves', confirm: 'inline' },
  ],
  summary: (c) => {
    const why = !c.status?.mount ? 'polaralign.connect_the_mount' : !c.status.camera ? 'polaralign.open_the_camera' : !c.status.solver?.ready ? 'polaralign.solver_not_ready' : null
    return { text: { key: why ?? 'polaralign.summary_idle' }, tone: why ? 'warn' : 'ok' }
  },
  render: (c) => c.status ? <PolarAlign status={c.status} bare /> : null,
}
