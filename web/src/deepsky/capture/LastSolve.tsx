import type { PanelCtx } from '../../shell/types'
import { t } from '../../i18n'
import { clock } from '../../sky/skyCard'
import { SolveSync } from './SolveSync'

/**
 * Last solve (`ds.last_solve`, Frame): when the picture was last solved and its angle, and the ONE home of *Solve* and *Sync to this solve*
 * (owner's decision of 2026-12-21: the Target form no longer has them). Sync asks first and moves nothing; the buttons are greyed with their reason.
 */
export function LastSolve({ c }: { c: PanelCtx }) {
  const st = c.status
  const solve = st?.solve
  const idle = !st || st.capture.state === 'idle'
  const still = !!st?.camera?.manual_exposure
  const solved = solve?.phase === 'solved'
  return (
    <div className="last-solve" data-testid="ds-last-solve">
      <p className="ds-facts" data-testid="ds-last-solve-state">
        {solved ? t('deepsky.last.when', { time: clock(solve.at_unix, st?.server_tz?.name), seconds: solve.seconds == null ? '-' : String(Math.round(solve.seconds)) }) : t('deepsky.last.none')}
        {solved && solve.rotation_deg != null ? ` ${t('deepsky.last.angle', { angle: solve.rotation_deg.toFixed(1) })}` : ''}
      </p>
      <SolveSync status={st} idle={idle} still={still} />
    </div>
  )
}
