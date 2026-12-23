import type { Status } from '../../api'
import { t, tr } from '../../i18n'

/** The run's own lines that have no other place: how the filter plan ended, the flip's stages, and the dither. The phone's card and the run bar's details show them. */
export function RunLines({ status }: { status: Status | null }) {
  const plan = status?.filter_plan
  if (!plan) return null
  return (
    <>
      {plan.phase !== 'running' && plan.phase !== 'stopped' && <p className="hint-text" role="status" data-testid="ds-plan-end">{tr(plan.message_key, plan.message_params, plan.message)}</p>}
      {plan.flip && plan.flip.stages.length > 0 && (
        <ol className="hint-text" data-testid="ds-flip-timeline" aria-label={t('deepsky.flip_timeline')}>
          {plan.flip.stages.map((x, i) => <li key={i}>{tr(x.message_key, x.message_params, x.message)}</li>)}
        </ol>
      )}
      {plan.flip?.phase === 'not_armed' && <p className="hint-text" role="status" data-testid="ds-flip-not-armed">{t('deepsky.flip_not_armed')}</p>}
      {plan.dither && <p className="hint-text" role="status" data-testid="ds-dither-state">{tr(plan.dither.message_key, plan.dither.message_params, plan.dither.message)}</p>}
    </>
  )
}
