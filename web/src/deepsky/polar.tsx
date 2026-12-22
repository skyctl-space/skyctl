import { LINE, PolarRun } from '../components/PolarRun'
import type { PanelSpec } from '../shell/types'

/**
 * Polar alignment (docs/project/deep-sky/polar-alignment.md): the box's run, drawn from `status.polar` (the Inspector's body for the Equipment row). Before a
 * run it lists what is needed, each line with its reason; the Start button says why it is greyed. Stop motion is always on the screen while the box turns.
 */
export const polar: Partial<PanelSpec> = {
  data: { status: ['mount.*', 'camera.*', 'solver.*', 'solve', 'site', 'polar', 'capture.state', 'guiding.state'] },
  actions: [
    { id: 'start', route: 'POST /api/polar/start', tag: 'moves', confirm: 'inline' },
    { id: 'continue', route: 'POST /api/polar/continue', tag: 'moves', confirm: 'none' },
    { id: 'return', route: 'POST /api/polar/return', tag: 'moves', confirm: 'inline' },
    { id: 'measure_again', route: 'POST /api/polar/measure-again', tag: 'moves', confirm: 'inline' },
    { id: 'updates', route: 'POST /api/polar/updates', tag: 'session', confirm: 'none' },
    { id: 'finish', route: 'POST /api/polar/finish', tag: 'session', confirm: 'none' },
    { id: 'stop_motion', route: 'POST /api/mount/stop', tag: 'session', confirm: 'none', rescue: true },
  ],
  summary: (c) => {
    const run = c.status?.polar
    if (run) return { text: { key: LINE[run.state], params: { point: run.point ?? 1, total: run.points_total } }, tone: run.state === 'failed' ? 'bad' : run.state === 'adjusting' || run.state === 'done' ? 'ok' : 'info' }
    const why = !c.status?.mount ? 'polaralign.connect_the_mount' : !c.status.camera ? 'polaralign.open_the_camera' : !c.status.solver?.ready ? 'polaralign.solver_not_ready' : null
    return { text: { key: why ?? 'polaralign.summary_idle' }, tone: why ? 'warn' : 'ok' }
  },
  render: (c) => c.status ? <PolarRun status={c.status} /> : null,
}
