import { useEffect, useState } from 'react'
import { api } from '../../api'
import { StopAsk, stopAsks, useAskTimeout } from '../../components/StatusStrip'
import { useExposureProgress } from '../../components/LongExposure'
import { endsText, ErrorLine, useAction } from '../../components/ui'
import { t, tr } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { PlanStart } from '../plan/PlanStart'
import { recoveryFor, recoveryHeadline, recoveryOf } from '../plan/recovery'
import { RunRecovery } from './RunRecovery'
import { activeRun, endedRun, runHeadline, stopPlanRun, useRunSync, waitingLine } from '../plan/run'
import { useStart } from './model'
import { exposureOf, span } from './store'
import { motionNow } from '../motion'

/** The one line that says what runs (the panel's headline and the foot bar's). */
function runSentence(status: PanelCtx['status'], progress: ReturnType<typeof useExposureProgress>): string {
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

/** The foot bar of Map only (shell.md): the headline and the two rescue buttons that never wait, Stop motion (never asks) and Pause run (asks when it would cut an exposure off). */
export function RunFoot({ c }: { c: PanelCtx }) {
  const status = c.status
  const cap = status?.capture
  const act = useAction()
  const progress = useExposureProgress(status)
  const [asking, setAsking] = useState(false)
  useAskTimeout(asking ? 'pause' : null, () => setAsking(false))
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const paused = !!cap?.paused
  const exp = exposureOf(status)
  const pausable = !fp && (paused || (!!cap && cap.state === 'sequence' && !cap.stopping))
  const pause = () => { setAsking(false); void act.run(() => api('POST', paused ? '/capture/resume' : '/capture/pause')) }
  const spoils = !paused && !!exp && exp.value >= 10e6
  return (
    <>
      <p className="ds-run-text ws-foot-text" role="status" data-testid="ds-foot-text">{runSentence(status, progress)}</p>
      {asking ? (
        <div className="btnrow" role="alertdialog" aria-label={t('deepsky.pause_ask')}>
          <button type="button" autoFocus onClick={() => setAsking(false)}>{t('statusstrip.keep_recording')}</button>
          <button type="button" className="danger" onClick={pause}>{t('deepsky.pause_run')}</button>
        </div>
      ) : (
        <>
          <button type="button" className={motionNow(status) ? 'rescue stop' : 'rescue'} data-testid="ds-foot-stop-motion" onClick={() => { void act.run(() => api('POST', '/mount/stop')) }}>{t('deepsky.stop_motion')}</button>
          <button type="button" className="rescue" data-testid="ds-foot-pause" disabled={!pausable} onClick={() => (spoils ? setAsking(true) : pause())}>{t(paused ? 'deepsky.resume_run' : 'deepsky.pause_run')}</button>
        </>
      )}
      <ErrorLine error={act.err} />
    </>
  )
}

/** What runs now and the rescue actions. Start, Pause and Abort act on the run of the Target form; Park, Skip and Refocus wait for their engine. */
export function RunState({ c }: { c: PanelCtx }) {
  const status = c.status
  const cap = status?.capture
  const act = useAction()
  const { why, start, err: startErr, busy: starting, frames } = useStart(status)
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
  // the phone's Glance card carries Stop motion and Pause run; the others are on its Run screen (contract C.3)
  const all = !c.phone || c.screen === 'run'
  const stop = () => { setAsking(null); void act.run(() => (fp || planRun ? stopPlanRun() : api('POST', '/capture/stop'))) }
  const pause = () => { setAsking(null); void act.run(() => api('POST', paused ? '/capture/resume' : '/capture/pause')) }
  // pausing cuts the exposure that is running off: it asks when that is worth asking about (contract A.4)
  const spoils = !paused && !!exp && exp.value >= 10e6
  // a button that is not built is greyed with its reason inside it (ADR 0021), not in a line below the row
  const soon = (key: string, minor = false) => <button key={key} type="button" className={minor ? 'rescue minor why-in' : 'rescue why-in'} disabled title={t('deepsky.coming_soon')}>{t(key)}<small>{t('deepsky.coming_soon')}</small></button>

  const sentence = runSentence(status, progress)
  const pausable = !fp && (paused || (!!cap && cap.state === 'sequence' && !cap.stopping))

  return (
    <div className="runstate" data-testid="ds-run">
      {recovery ? <RunRecovery r={recovery} serverMs={status?.server_time_unix_ms} phone={!!c.phone} /> : <p className="ds-run-text" role="status">{sentence}</p>}
      {planRun && (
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
      <PlanStart c={c} />
      {!c.phone && !running && !paused && (
        <>
          <p className="hint-text">{t('plan.run.by_hand')}</p>
          <p className="hint-text">{exp ? t('deepsky.total', { frames, each: span(exp.value / 1e6), total: span((frames * exp.value) / 1e6) }) : null}</p>
          <button type="button" className="primary rescue minor" data-testid="ds-start" disabled={!!why || starting} aria-describedby={why ? 'ds-start-why' : undefined} onClick={() => void start()}>{t('deepsky.start', { count: frames })}</button>
          {why && <p className="hint-text" id="ds-start-why" data-why="">{why}</p>}
        </>
      )}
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
          <button type="button" className="rescue" data-testid="ds-pause" disabled={!pausable} onClick={() => (spoils ? setAsking('pause') : pause())}>{t(paused ? 'deepsky.resume_run' : 'deepsky.pause_run')}</button>
          {/* the hardware buttons keep their rows, apart from Skip and Refocus */}
          {all && [
            soon('deepsky.park'),
            <button key="abort" type="button" className={running || paused ? 'rescue stop' : 'rescue why-in'} data-testid="ds-abort" disabled={!running && !paused} onClick={() => (status && stopAsks(status) && !paused ? setAsking('abort') : stop())}>{t('deepsky.abort')}{!running && !paused && <small>{t('deepsky.abort_idle')}</small>}</button>,
            soon('deepsky.skip', true), soon('deepsky.refocus', true),
          ]}
        </div>
      )}
      <ErrorLine error={act.err || startErr} />
    </div>
  )
}
