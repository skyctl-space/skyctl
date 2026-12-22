import { useEffect, useState } from 'react'
import { api } from '../../api'
import { StopAsk, stopAsks, useAskTimeout } from '../../components/StatusStrip'
import { useExposureProgress } from '../../components/LongExposure'
import { endsText, ErrorLine, useAction } from '../../components/ui'
import { PolarLine } from '../../components/PolarRun'
import { t, tr } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { recoveryFor, recoveryHeadline, recoveryOf } from '../plan/recovery'
import { RunRecovery } from './RunRecovery'
import { activeRun, endedRun, planSize, runHeadline, startWhy, stopPlanRun, useRunSync, waitingLine } from '../plan/run'
import { useCheck, usePlans } from '../plan/api'
import { runBarState } from '../runbar/state'
import { goTo } from '../../shell/route'
import { formatTime } from '../../timeofday'
import { exposureOf, span } from './store'
import { motionNow } from '../motion'

/** The one line that says what runs (the panel's headline and the run bar's). */
export function runSentence(status: PanelCtx['status'], progress: ReturnType<typeof useExposureProgress>): string {
  const cap = status?.capture
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const paused = !!cap?.paused
  const running = (!!cap && cap.state !== 'idle') || !!fp
  const pr = activeRun(status ?? null)
  if (pr) return runHeadline(pr)
  const rec = recoveryOf(status ?? null)
  if (rec) return recoveryHeadline(rec)
  if (fp) return t('deepsky.plan_running', { step: fp.step, steps: fp.steps_total, filter: fp.filter ?? t('deepsky.plan_no_filter'), done: fp.frames_done, total: fp.frames_total })
  if (cap && (running || paused)) {
    const done = cap.total ? t('deepsky.run_frames', { done: cap.done, total: cap.total }) : t('deepsky.run_count', { done: cap.done })
    return paused ? t('deepsky.run_paused', { frames: done }) : cap.eta_s != null ? t('deepsky.run_recording_ends', { frames: done, ends: endsText(cap.eta_s) }) : t('deepsky.run_recording', { frames: done })
  }
  if (progress) return progress.into >= progress.total ? t('longexposure.waiting_for_the_picture') : t('longexposure.exposing_into_of_total', { into: progress.into.toFixed(0), total: span(progress.total) })
  return t('deepsky.idle')
}

/**
 * What runs now, as a report (cohesion review K2). Where a screen has the run bar the buttons are there, not here (Start the plan, Pause, Resume, Abort, Stop motion);
 * the phone has no bar, so its card keeps Pause, Abort and Stop motion. Park, Skip and Refocus are not drawn until their engine exists.
 */
export function RunState({ c }: { c: PanelCtx }) {
  const status = c.status
  const cap = status?.capture
  const act = useAction()
  const progress = useExposureProgress(status)
  const [asking, setAsking] = useState<'abort' | 'pause' | null>(null)
  useAskTimeout(asking, () => setAsking(null))
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const planRun = activeRun(status)
  const recovery = planRun && planRun.waiting_for !== 'resume' ? null : recoveryFor(status ?? null)
  const running = (!!cap && cap.state !== 'idle') || !!fp || !!planRun
  useRunSync(status)
  // a paused run is idle on the box, which keeps what is left of it
  const paused = !!cap?.paused
  useEffect(() => { if (!running) setAsking(null) }, [running])
  const exp = exposureOf(status)
  // the phone's Glance card carries the rescue set (Stop motion, Pause run, Abort) and, after a restart, Resume; what the night does is the status card's (K9)
  const all = true
  const stop = () => { setAsking(null); void act.run(() => (fp || planRun ? stopPlanRun() : api('POST', '/capture/stop'))) }
  const pause = () => { setAsking(null); void act.run(() => api('POST', paused ? '/capture/resume' : '/capture/pause')) }
  // pausing cuts the exposure that is running off: it asks when that is worth asking about (contract A.4)
  const spoils = !paused && !!exp && exp.value >= 10e6

  const sentence = runSentence(status, progress)
  const plans = usePlans()
  const check = useCheck(!!status && status.capture.state !== 'idle')
  const badge = runBarState(status ?? null, startWhy(status ?? null, plans.doc, plans.running, check))
  // a plan that can start now is said as such, with the way to its night (cohesion mockup 01-monitor, nothing running)
  const ready = !c.phone && badge === 'ready' && !running && !recovery && plans.doc ? planSize(plans.doc) : null
  const endsAt = fp?.ends_at_unix
  const pausable = !fp && (paused || (!!cap && cap.state === 'sequence' && !cap.stopping))

  return (
    <div className="runstate" data-testid="ds-run">
      {!c.phone && <span className={`runbar-badge ${badge} run-badge`} data-testid="run-badge">{t(`runbar.state_${badge}`)}</span>}
      {status?.polar && <PolarLine status={status} />}
      {recovery ? <RunRecovery r={recovery} serverMs={status?.server_time_unix_ms} phone={!!c.phone} resume={!!c.phone} /> : !c.phone && <p className="ds-run-text" role="status">{sentence}</p>}
      {ready && plans.doc && (
        <>
          <p className="hint-text" data-testid="run-ready">{t('deepsky.run_ready', { plan: plans.doc.name, count: ready.targets, frames: ready.frames })}</p>
          <div className="btnrow"><button type="button" data-testid="run-open-sequence" onClick={() => goTo('#/sequence')}>{t('deepsky.run_open_sequence')}</button></div>
        </>
      )}
      {!c.phone && running && endsAt != null && <dl className="ds-facts" data-testid="run-ends"><dt>{t('deepsky.run_row_ends')}</dt><dd>{formatTime(new Date(endsAt * 1000))}</dd></dl>}
      {planRun && !c.phone && (
        <div className="plan-run-state" data-testid="plan-run" data-state={planRun.state}>
          <p className="hint-text" data-testid="plan-run-target">{t('plan.run.target_of', { n: planRun.target_index, total: planRun.targets_total, target: planRun.target_name ?? '' })}</p>
          {fp && <p className="hint-text" data-testid="plan-run-frames">{t('deepsky.plan_running', { step: fp.step, steps: fp.steps_total, filter: fp.filter ?? t('deepsky.plan_no_filter'), done: fp.frames_done, total: fp.frames_total })}</p>}
          {waitingLine(planRun, status?.server_time_unix_ms) && <p className="hint-text" data-testid="plan-run-next">{waitingLine(planRun, status?.server_time_unix_ms)}</p>}
        </div>
      )}
      {!planRun && endedRun(status)?.state === 'failed' && <p className="hint-text" role="status" data-testid="plan-run-failed">{runHeadline(endedRun(status)!)}</p>}
      {status?.filter_plan && !fp && status.filter_plan.phase !== 'stopped' && <p className="hint-text" role="status" data-testid="ds-plan-end">{tr(status.filter_plan.message_key, status.filter_plan.message_params, status.filter_plan.message)}</p>}
      {status?.filter_plan?.flip && status.filter_plan.flip.stages.length > 0 && (
        <ol className="hint-text" data-testid="ds-flip-timeline" aria-label={t('deepsky.flip_timeline')}>
          {status.filter_plan.flip.stages.map((x, i) => <li key={i}>{tr(x.message_key, x.message_params, x.message)}</li>)}
        </ol>
      )}
      {status?.filter_plan?.flip?.phase === 'not_armed' && <p className="hint-text" role="status" data-testid="ds-flip-not-armed">{t('deepsky.flip_not_armed')}</p>}
      {status?.filter_plan?.dither && <p className="hint-text" role="status" data-testid="ds-dither-state">{tr(status.filter_plan.dither.message_key, status.filter_plan.dither.message_params, status.filter_plan.dither.message)}</p>}
      {c.phone && <>
        {asking === 'abort' && status ? <StopAsk status={status} onKeep={() => setAsking(null)} onConfirm={stop} /> : asking === 'pause' ? (
          <div className="tform-needs" role="alertdialog" aria-label={t('deepsky.pause_ask')}>
            <p>{t('deepsky.pause_ask')}</p>
            <div className="btnrow">
              <button type="button" autoFocus onClick={() => setAsking(null)}>{t('statusstrip.keep_recording')}</button>
              <button type="button" className="danger" onClick={pause}>{t('deepsky.pause_run')}</button>
            </div>
          </div>
        ) : (
          <div className="rescue-grid">
            {/* never asks, never greyed */}
            <button type="button" className={motionNow(status) ? 'rescue stop' : 'rescue'} data-testid="ds-stop-motion" onClick={() => { void act.run(() => api('POST', '/mount/stop')) }}>{t('deepsky.stop_motion')}</button>
            <button type="button" className={fp && !paused ? 'rescue why-in' : 'rescue'} data-testid="ds-pause" disabled={!pausable} title={fp && !paused ? t('deepsky.pause_plan_why') : undefined} onClick={() => (spoils ? setAsking('pause') : pause())}>{t(paused ? 'deepsky.resume_run' : 'deepsky.pause_run')}{fp && !paused && <small data-testid="ds-pause-why">{t('deepsky.pause_plan_short')}</small>}</button>
            {/* Park, Skip and Refocus are not drawn until their engine exists (owner's decision of 2026-12-21) */}
            {all && <button type="button" className={running || paused ? 'rescue stop' : 'rescue why-in'} data-testid="ds-abort" disabled={!running && !paused} onClick={() => (status && stopAsks(status) && !paused ? setAsking('abort') : stop())}>{t('deepsky.abort')}{!running && !paused && <small>{t('deepsky.abort_idle')}</small>}</button>}
          </div>
        )}
      </>}
      <ErrorLine error={act.err} />
    </div>
  )
}
