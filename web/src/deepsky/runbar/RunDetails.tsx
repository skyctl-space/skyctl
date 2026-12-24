import type { Status } from '../../api'
import { t } from '../../i18n'
import { formatTime } from '../../timeofday'
import { RunLines } from '../capture/RunLines'
import { RunRecovery } from '../capture/RunRecovery'
import { recoveryFor } from '../plan/recovery'
import { activeRun, runHeadline, waitingLine } from '../plan/run'

/** The recovery the person has to hear about: none while a plan run goes on by itself. */
export function barRecovery(status: Status | null) {
  const run = activeRun(status)
  return run && run.waiting_for !== 'resume' ? null : recoveryFor(status)
}

/** Whether there is anything more to say than the bar's one sentence. */
export function hasDetails(status: Status | null): boolean {
  const p = status?.filter_plan
  return !!activeRun(status) || !!barRecovery(status) || p?.phase === 'running' || (!!p && p.phase !== 'stopped') || !!p?.dither || !!p?.flip?.stages.length
}

/**
 * The run in full, opened from the run bar on a screen with one (it replaced the Run state card): what the box found after a restart, the target of how many, the
 * frames, what the night waits for, when it ends, and the flip and the dither in the box's words. It only reports; Resume and Wait are on the bar.
 */
export function RunDetails({ status, onClose }: { status: Status | null; onClose: () => void }) {
  const run = activeRun(status)
  const rec = barRecovery(status)
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const wait = run ? waitingLine(run, status?.server_time_unix_ms) : null
  return (
    <div className="tform-needs runbar-sheet run-details" role="dialog" aria-label={t('runbar.details_label')} data-testid="run-details">
      {rec && <RunRecovery r={rec} serverMs={status?.server_time_unix_ms} phone={false} resume={false} grace={false} />}
      {run && (
        <div className="plan-run-state" data-testid="plan-run" data-state={run.state}>
          <p className="hint-text" data-testid="plan-run-target">{run.panel ? t('mosaic.chip', { target: run.target_name ?? '', n: String(run.panel.n), total: String(run.panel.of) }) : t('plan.run.target_of', { n: run.target_index, total: run.targets_total, target: run.target_name ?? '' })}</p>
          {fp && <p className="hint-text" data-testid="plan-run-frames">{t('deepsky.plan_running', { step: fp.step, steps: fp.steps_total, filter: fp.filter ?? t('deepsky.plan_no_filter'), done: fp.frames_done, total: fp.frames_total })}</p>}
          {wait && <p className="hint-text" data-testid="plan-run-headline">{runHeadline(run)}</p>}
          {wait && <p className="hint-text" data-testid="plan-run-next">{wait}</p>}
        </div>
      )}
      {fp?.ends_at_unix != null && <dl className="ds-facts" data-testid="run-ends"><dt>{t('deepsky.run_row_ends')}</dt><dd>{formatTime(new Date(fp.ends_at_unix * 1000))}</dd></dl>}
      <RunLines status={status} />
      <div className="btnrow"><button type="button" autoFocus data-testid="run-details-close" onClick={onClose}>{t('runbar.details_close')}</button></div>
    </div>
  )
}
