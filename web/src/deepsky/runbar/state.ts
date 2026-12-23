import type { Status } from '../../api'
import { recoveryFor } from '../plan/recovery'
import { activeRun, endedRun } from '../plan/run'

export type RunBarState = 'ready' | 'cannot' | 'waiting' | 'running' | 'unguided' | 'unsafe' | 'paused' | 'needs' | 'ended' | 'failed'

/** The one badge of the run, for the run bar and the Run card alike: what the box says, and for an idle box whether Start would be refused (`why`, from `startWhy`). */
export function runBarState(status: Status | null, why: string | null): RunBarState {
  const cap = status?.capture
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const planRun = activeRun(status)
  const rec = recoveryFor(status)
  const ended = endedRun(status)
  const running = (!!cap && cap.state !== 'idle') || !!fp || !!planRun
  return rec?.phase === 'waiting_for_resume' ? 'needs'
    : planRun?.unsafe ? 'unsafe'
    : rec || planRun?.state === 'waiting' || planRun?.state === 'holding' ? 'waiting'
    : cap?.paused || planRun?.state === 'paused' ? 'paused'
    : running && planRun?.unguided ? 'unguided'
    : running ? 'running'
    : ended?.state === 'failed' ? 'failed'
    : ended ? 'ended'
    : why ? 'cannot' : 'ready'
}
