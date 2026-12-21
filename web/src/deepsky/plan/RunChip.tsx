import { useStatus } from '../../api'
import { t } from '../../i18n'
import { activeRun, runChipText, runHeadline, useRunSync } from './run'
import './plan.css'

/** Plan's toolbar chip while a run of a plan goes: which target of how many, and where it is. A read only view, so a phone has it too. It also keeps the plan lock in step with the box. */
export function RunChip() {
  const { status } = useStatus()
  useRunSync(status)
  const r = activeRun(status)
  if (!r) return null
  return (
    <span className="plan-run-chip" role="status" data-testid="plan-run-chip" data-state={r.state} title={runHeadline(r)} aria-label={t('plan.run.chip_label', { text: runChipText(r), state: runHeadline(r) })}>
      {runChipText(r)}
    </span>
  )
}
