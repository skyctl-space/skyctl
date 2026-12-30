import { useEffect, useState } from 'react'
import { api } from '../../api'
import { StopAsk, stopAsks, useAskTimeout } from '../../components/StatusStrip'
import { useExposureProgress } from '../../components/LongExposure'
import { endsText, ErrorLine, useAction } from '../../components/ui'
import { PolarLine } from '../../components/PolarRun'
import { t } from '../../i18n'
import { keyProblemText, useKeyProblem } from '../../fleet/managed'
import type { PanelCtx } from '../../shell/types'
import { recoveryFor, recoveryHeadline, recoveryOf } from '../plan/recovery'
import { RunRecovery } from './RunRecovery'
import { activeRun, endedRun, runHeadline, stopPlanRun, useRunSync } from '../plan/run'
import { RunLines } from './RunLines'
import { PlanPause } from '../runbar/PlanPause'
import { exposureOf, span } from './store'
import { motionNow } from '../motion'
import { MiniGrid } from '../mosaic/PanelGrid'
import { mosaicOf, runPlace } from '../mosaic/model'
import { usePlans } from '../plan/api'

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
 * The phone's rescue card on Glance (K9; on a wider screen the run bar and the Monitor's numbers carry the run, so there is no card): what the box found after a
 * restart, the run's own lines, Stop motion, Pause and Abort, and Resume. Skip target and End the night are on the run bar of a wider screen; the phone's set is the design's (Stop motion, Pause, Abort).
 */
export function RunState({ c }: { c: PanelCtx }) {
  const status = c.status
  const cap = status?.capture
  const act = useAction()
  // the managed box no longer takes this page's key: no button here reaches it, and the card says so
  const keyWhy = keyProblemText(useKeyProblem())
  const [asking, setAsking] = useState<'abort' | 'pause' | 'skip_panel' | null>(null)
  const plans = usePlans()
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
  const stop = () => { setAsking(null); void act.run(() => (fp || planRun ? stopPlanRun() : api('POST', '/capture/stop'))) }
  const pause = () => { setAsking(null); void act.run(() => api('POST', paused ? '/capture/resume' : '/capture/pause')) }
  // pausing cuts the exposure that is running off: it asks when that is worth asking about (contract A.4)
  const spoils = !paused && !!exp && exp.value >= 10e6
  const pausable = paused || (!!cap && cap.state === 'sequence' && !cap.stopping)

  const place = planRun ? runPlace(planRun, plans.doc) : null
  const mz = mosaicOf(place?.target)
  const skipPanel = () => { setAsking(null); void act.run(() => api('POST', `/run/${encodeURIComponent(planRun!.run_id ?? 'active')}/skip`, { confirm: true, to: 'next_panel', ...(planRun!.target_id ? { target_id: planRun!.target_id } : {}) })) }

  return (
    <div className="runstate" data-testid="ds-run">
      {status?.polar && <PolarLine status={status} />}
      {recovery && <RunRecovery r={recovery} serverMs={status?.server_time_unix_ms} phone resume />}
      {!planRun && endedRun(status)?.state === 'failed' && <p className="hint-text" role="status" data-testid="plan-run-failed">{runHeadline(endedRun(status)!)}</p>}
      <RunLines status={status} />
      {place?.panel && (
        <p className="run-panel" data-testid="run-panel">{mz && <MiniGrid m={mz} now={place.panel.id} />} {t('mosaic.chip', { target: place.name, n: String(place.panel.n), total: String(place.panel.of) })}</p>
      )}
      {keyWhy ? (
        <>
          <p className="hint-text" id="run-key-why" data-why="" role="alert" data-testid="run-key-why">{keyWhy}</p>
          <div className="rescue-grid"><button type="button" className="rescue" data-testid="ds-stop-motion" disabled aria-describedby="run-key-why">{t('deepsky.stop_motion')}</button></div>
        </>
      ) : asking === 'skip_panel' && place?.panel ? (
          <div className="tform-needs" role="alertdialog" aria-label={t('mosaic.skip_panel_ask', { panel: place.panel.label })}>
            <p>{t('mosaic.skip_panel_ask', { panel: place.panel.label })}</p>
            <div className="btnrow">
              <button type="button" autoFocus onClick={() => setAsking(null)}>{t('statusstrip.keep_recording')}</button>
              <button type="button" className="danger" data-testid="run-skip-panel-confirm" onClick={skipPanel}>{t('mosaic.skip_panel')}</button>
            </div>
          </div>
        ) : asking === 'abort' && status ? <StopAsk status={status} onKeep={() => setAsking(null)} onConfirm={stop} /> : asking === 'pause' ? (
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
            {planRun
              ? <PlanPause status={status} />
              : <button type="button" className="rescue" data-testid="ds-pause" disabled={!pausable} aria-describedby={!pausable ? 'ds-rescue-why' : undefined} onClick={() => (spoils ? setAsking('pause') : pause())}>{t(paused ? 'deepsky.resume_run' : 'deepsky.pause_run')}</button>}
            {place?.panel && <button type="button" className="rescue" data-testid="run-skip-panel" disabled={!!planRun?.pending} onClick={() => setAsking('skip_panel')}>{t('mosaic.skip_panel')}</button>}
            {/* Park, Skip and Refocus are not drawn until their engine exists (owner's decision of 2026-12-21) */}
            <button type="button" className={running || paused ? 'rescue stop' : 'rescue'} data-testid="ds-abort" disabled={!running && !paused} aria-describedby={!running && !paused ? 'ds-rescue-why' : undefined} onClick={() => (status && stopAsks(status) && !paused ? setAsking('abort') : stop())}>{t('deepsky.abort')}</button>
          </div>
        )}
        {!running && !paused && <p className="hint-text gate-why" id="ds-rescue-why" role="note" data-testid="ds-rescue-why">{t('deepsky.rescue_idle')}</p>}
      <ErrorLine error={act.err} />
    </div>
  )
}
