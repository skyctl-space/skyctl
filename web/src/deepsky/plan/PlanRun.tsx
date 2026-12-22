import type { PanelCtx } from '../../shell/types'
import { tr } from '../../i18n'
import { RunRecovery } from '../capture/RunRecovery'
import { recoveryFor, recoveryHeadline } from './recovery'

/**
 * What the Plan tab says of a run that was cut and taken up again (persistent-run.md (d)): a run that waits for the person's *Resume* (the box read the devices and
 * the mount or the rotator must move: it says so here; *Resume* is in the run bar, asks first and lists what will move; only the confirmed tap sends it), and the line "carried on by itself" that stays
 * until another run starts. A phone reads the line and has no Resume (it moves the mount; the phone shows status only).
 */
export function PlanRun({ c }: { c: PanelCtx }) {
  const status = c.status
  const rec = recoveryFor(status ?? null)
  const carried = status?.run_carried_on
  return (
    <>
      {rec && (c.phone
        ? <p className="ds-run-text" role="status" data-testid="plan-recovery-line">{recoveryHeadline(rec)}</p>
        : <RunRecovery r={rec} serverMs={status?.server_time_unix_ms} phone={false} resume={false} />)}
      {carried && <p className="hint-text" role="status" data-testid="plan-carried-on">{tr(carried.message_key, carried.message_params, carried.message)}</p>}
    </>
  )
}
