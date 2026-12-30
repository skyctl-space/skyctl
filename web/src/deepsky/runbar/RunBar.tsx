import { Badge, runTone } from '../../components/Badge'
import { clock } from '../../sky/skyCard'
import { useBehindNow, useHorizonEnd } from '../limits/LimitLine'
import { useEffect, useState } from 'react'
import { named, scopeName } from '../../fleet/scopeName'
import { keyProblemText, managed, useKeyProblem } from '../../fleet/managed'
import { api, type PlanRunStatus } from '../../api'
import { StopAsk, stopAsks, useAskTimeout } from '../../components/StatusStrip'
import { useExposureProgress } from '../../components/LongExposure'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { formatTime, serverTime } from '../../timeofday'
import type { PanelCtx } from '../../shell/types'
import { runSentence } from '../capture/RunState'
import { ResumeControl } from '../capture/RunRecovery'
import { barRecovery, hasDetails, RunDetails } from './RunDetails'
import { PlanPause } from './PlanPause'
import { useAssistantOpen } from '../guiding/assistantStore'
import { TargetDisc } from '../TargetDisc'
import '../target.css'
import { exposureOf } from '../capture/store'
import { motionNow } from '../motion'
import { baseId, labelOf, mosaicOf, panelsOf, runPlace, type RunPlace } from '../mosaic/model'
import { noteWheel, useCheck, usePlans, type CheckDoc } from '../plan/api'
import { PlanStart } from '../plan/PlanStart'
import { graceLine, recoveryFor, recoveryHeadline, sayWait } from '../plan/recovery'
import { runBarState, type RunBarState } from './state'
import { activeRun, endedRun, runHeadline, startWhy, stopPlanRun, useRunSync, waitingLine } from '../plan/run'

export type { RunBarState } from './state'

/** What the box says is wrong or held, in words: Unsafe and Unguided with how long, Paused with the time it holds until. Null when it has nothing to add. */
function signalLine(r: PlanRunStatus | null, state: RunBarState): string | null {
  if (!r) return null
  if (state === 'unsafe' && r.unsafe) return t(`runbar.unsafe_${r.unsafe.reason}`, { seconds: String(r.unsafe.seconds ?? 0) })
  if (state === 'unguided' && r.unguided) return t(`runbar.unguided_${r.unguided.reason}`, { seconds: String(r.unguided.seconds) })
  if (state === 'paused' && r.paused_until?.until_unix != null) return t('runbar.paused_until', { time: formatTime(new Date(r.paused_until.until_unix * 1000)) })
  if (r.state === 'holding') return runHeadline(r)
  // what the night waits for; when it goes on is the line under it
  if (r.state === 'waiting' && r.waiting_for && r.waiting_for !== 'resume') return t(`runbar.wait_${r.waiting_for}`, { target: r.target_name ?? '' })
  return null
}

/** The line under the sentence of a mosaic: when the panel in hand ends and what follows, from the box's model night. */
function panelNext(place: RunPlace, check: CheckDoc | null, nowS: number): string | null {
  const mz = mosaicOf(place.target)
  const visits = check?.targets.find((x) => x.id === place.target?.id)?.panels
  const at = visits?.findIndex((q) => q.panel === place.panel?.id && q.end && q.end.t > nowS) ?? -1
  if (!mz || !visits || at < 0 || !visits[at].end) return null
  const next = visits.slice(at + 1).find((q) => q.start)
  const after = check!.targets.find((x) => x.number > place.number && x.start)
  const panel = next ? panelsOf(mz).find((q) => q.id === next.panel) : null
  const p = { panel: place.panel!.label, time: serverTime(visits[at].end!.t_local) }
  if (panel) return after ? t('mosaic.bar_next_then', { ...p, next: labelOf(panel), target: String(after.number), at: serverTime(after.start!.t_local) }) : t('mosaic.bar_next', { ...p, next: labelOf(panel) })
  return after ? t('mosaic.bar_then', { ...p, target: String(after.number), at: serverTime(after.start!.t_local) }) : t('mosaic.bar_ends', p)
}

/**
 * The run bar (cohesion review, section 5; owner's decision of 2026-12-21): one 48 px bar at the foot of every deep-sky workspace, the one place the run is
 * started, paused, resumed and stopped. A badge (Ready, Cannot start, Waiting, Running, Paused, Needs you, Ended, Failed), one sentence, the buttons of that
 * state and Stop motion last, which never asks and is never greyed. Start, Resume and Abort ask first as before. Refocus is not drawn until its
 * engine exists; a plan run has Pause (or Pause until a time), Resume and Skip target on the bar and End the night (asked first) in More; Unsafe, Unguided and Paused until the box says them. Unsafe, Unguided and the time of a pause come from `status.plan_run` (`unsafe`, `unguided`, `paused_until`). A phone has a compact bar under every screen but Glance (K9): badge, sentence, Pause, More (Abort) and Stop motion, no Start (the phone shows status and the rescue set only); Glance's card keeps the same buttons.
 */
export function RunBar({ c }: { c: PanelCtx }) {
  const status = c.status
  const cap = status?.capture
  const act = useAction()
  const progress = useExposureProgress(status)
  const plans = usePlans()
  const check = useCheck(!!status && status.capture.state !== 'idle')
  const [asking, setAsking] = useState<'abort' | 'pause' | 'park' | 'skip' | 'skip_panel' | 'end' | null>(null)
  const [menu, setMenu] = useState(false)
  const [details, setDetails] = useState(false)
  useAskTimeout(asking, () => setAsking(null))
  useRunSync(status)
  const wheelNames = status?.filter_wheel?.filters
  const recordingNow = !!status && status.capture.state !== 'idle'
  useEffect(() => { noteWheel(wheelNames, recordingNow) }, [wheelNames?.join('|'), recordingNow]) // eslint-disable-line react-hooks/exhaustive-deps
  const fp = status?.filter_plan?.phase === 'running' ? status.filter_plan : null
  const planRun = activeRun(status ?? null)
  const rec = recoveryFor(status ?? null)
  const ended = endedRun(status ?? null)
  const paused = !!cap?.paused
  const running = (!!cap && cap.state !== 'idle') || !!fp || !!planRun
  const needs = rec?.phase === 'waiting_for_resume'
  const exp = exposureOf(status)
  const spoils = !paused && !!exp && exp.value >= 10e6
  const pausable = paused || (!!cap && cap.state === 'sequence' && !cap.stopping)
  const behind = useHorizonEnd(check, plans.doc?.form.targets.find((x) => x.id === (planRun?.target_id ? baseId(planRun.target_id) : null)) ?? null)
  const why = startWhy(status ?? null, plans.doc, plans.running, check)
  useEffect(() => { if (!running) { setAsking(null); setMenu(false) } }, [running])

  const state = runBarState(status ?? null, why)
  const idle = state === 'ready' || state === 'cannot' || state === 'ended' || state === 'failed'
  // after a restart, the countdown to the box going back by itself and its Wait are on the bar: they cannot wait behind a sheet
  const found = barRecovery(status ?? null)
  const grace = found ? graceLine(found, status?.server_time_unix_ms) : null
  const waitsUntil = planRun ? waitingLine(planRun, status?.server_time_unix_ms) : null
  const place = planRun ? runPlace(planRun, plans.doc) : null
  // a wait for the horizon names the stretch the target is behind now
  const behindNow = useBehindNow(planRun?.message_key?.endsWith('.waiting_horizon') ? place?.target ?? null : null, status?.server_time_unix_ms)
  // the run the Guiding Assistant paused says so, and that the person resumes it
  const forAssistant = useAssistantOpen() && state === 'paused' && planRun ? t('deepsky.ga.runbar', { target: place?.name ?? '' }) : null
  // a mosaic says its panel (deep-sky/mosaic/03), unless the box has something to say first
  const panelLine = place?.panel && state === 'running' && planRun?.state === 'imaging' && fp
    ? t(fp.filter ? 'mosaic.bar' : 'mosaic.bar_plain', { n: String(place.number), target: place.name, panel: place.panel.label, of: place.panel.of, filter: fp.filter ?? '', done: fp.frames_done, total: fp.frames_total }) : null
  const nextLine = place?.panel ? panelNext(place, check, (status?.server_time_unix_ms ?? Date.now()) / 1000) : null
  const sentence = grace ?? forAssistant ?? signalLine(planRun, state) ?? (behindNow ? t('limits.runbar_waiting', { target: place?.name ?? '', stretch: behindNow }) : null) ?? waitsUntil ?? panelLine
    ?? (state === 'failed' && ended ? runHeadline(ended) : null) ?? runSentence(status, progress)
  const more = !c.phone && hasDetails(status ?? null)
  useEffect(() => { if (!more) setDetails(false) }, [more])

  // the managed box no longer takes this page's key: no button here reaches it, and each says so (a Stop must never look as if it went)
  const keyWhy = keyProblemText(useKeyProblem())
  const stop = () => { setAsking(null); setMenu(false); setDetails(false); void act.run(() => (fp || planRun ? stopPlanRun() : api('POST', '/capture/stop'))) }
  const pause = () => { setAsking(null); void act.run(() => api('POST', paused ? '/capture/resume' : '/capture/pause')) }

  return (
    <div className="runbar" role="region" aria-label={t('runbar.label')} data-testid="runbar" data-state={state}>
      <Badge tone={runTone(state)} data-testid="runbar-badge">{t(c.phone && (state === 'ready' || state === 'cannot') ? 'runbar.state_idle' : `runbar.state_${state}`)}</Badge>
      {managed && <span className="runbar-scope" data-testid="runbar-scope">{scopeName() && scopeName() !== managed.name ? t('fleet.runbar_on', { scope: scopeName()!, box: managed.name }) : t('fleet.on_box', { name: managed.name })}</span>}
      {!managed && planRun && status?.remote_run && <span className="runbar-scope" data-testid="runbar-remote">{t('fleet.started_from', { page: status.remote_run.origin.replace(/^https?:\/\//, '') })}</span>}
      {keyWhy ? (
        <>
          <p className="runbar-text" id="runbar-key-why" data-why="" role="alert" data-testid="runbar-key-why">{keyWhy}</p>
          {!c.phone && <button type="button" className="primary rescue" data-testid="plan-start" disabled aria-describedby="runbar-key-why">{t('fleet.start_named', { name: scopeName() ?? managed!.name })}</button>}
          <button type="button" className="rescue" data-testid="ds-stop-motion" disabled aria-describedby="runbar-key-why">{t('deepsky.stop_motion')}</button>
        </>
      ) : asking === 'abort' && status ? <StopAsk status={status} onKeep={() => setAsking(null)} onConfirm={stop} /> : asking === 'pause' ? (
        <div className="btnrow" role="alertdialog" aria-label={t('deepsky.pause_ask')}>
          <button type="button" autoFocus onClick={() => setAsking(null)}>{t('statusstrip.keep_recording')}</button>
          <button type="button" className="danger" onClick={pause}>{t('deepsky.pause_run')}</button>
        </div>
      ) : asking === 'skip_panel' && planRun && place?.panel ? (
        <div className="btnrow" role="alertdialog" aria-label={t('mosaic.skip_panel_ask', { panel: place.panel.label })} data-testid="runbar-skip-panel-ask">
          <p className="runbar-text">{t('mosaic.skip_panel_ask', { panel: place.panel.label })}</p>
          <button type="button" autoFocus onClick={() => setAsking(null)}>{t('statusstrip.keep_recording')}</button>
          <button type="button" className="danger" data-testid="runbar-skip-panel-confirm" onClick={() => { setAsking(null); void act.run(() => api('POST', `/run/${encodeURIComponent(planRun.run_id ?? 'active')}/skip`, { confirm: true, to: 'next_panel', ...(planRun.target_id ? { target_id: planRun.target_id } : {}) })) }}>{t('mosaic.skip_panel')}</button>
        </div>
      ) : (asking === 'skip' || asking === 'end') && planRun ? (
        <div className="btnrow" role="alertdialog" aria-label={t(`runbar.${asking}_ask`, { target: place?.name ?? '' })} data-testid={`runbar-${asking}-ask`}>
          <p className="runbar-text">{t(`runbar.${asking}_ask`, { target: place?.name ?? '' })}</p>
          <button type="button" autoFocus onClick={() => setAsking(null)}>{t('statusstrip.keep_recording')}</button>
          <button type="button" className="danger" data-testid={`runbar-${asking}-confirm`} onClick={() => { const what = asking; setAsking(null); void act.run(() => api('POST', `/run/${encodeURIComponent(planRun.run_id ?? 'active')}/${what}`, what === 'skip' && planRun.target_id ? { confirm: true, target_id: planRun.target_id } : { confirm: true })) }}>{named(t(`runbar.${asking}`))}</button>
        </div>
      ) : asking === 'park' ? (
        <div className="btnrow" role="alertdialog" aria-label={t('deepsky.mount.park_ask')} data-testid="runbar-park-ask">
          <p className="runbar-text">{t('deepsky.mount.park_ask')}</p>
          <button type="button" autoFocus onClick={() => setAsking(null)}>{t('statusstrip.keep_recording')}</button>
          <button type="button" className="danger" data-testid="runbar-park-confirm" onClick={() => { setAsking(null); void act.run(() => api('POST', '/mount/park')) }}>{named(t('deepsky.mount.park'))}</button>
        </div>
      ) : (
        <>
          {idle ? (
            <>
              {(ended || c.phone) && <span className="runbar-text hint-text" data-testid="runbar-ended">{sentence}</span>}
              {/* a phone starts nothing: it shows the night and keeps the rescue set */}
              {!c.phone && <PlanStart c={c} bar />}
            </>
          ) : (
            <>
              {planRun && !c.phone && planRun.target_index > 0 && place && <TargetDisc n={place.number} />}
              <div className="runbar-what">
                <p className="runbar-text" role="status" data-testid={grace ? 'run-recovery-grace' : 'ds-foot-text'}>{grace ?? (rec ? recoveryHeadline(rec) : sentence)}</p>
                {!c.phone && !grace && !waitsUntil && nextLine && <small className="hint-text" data-testid="runbar-next">{nextLine}</small>}
                {!grace && waitsUntil && waitsUntil !== sentence && <small className="hint-text" data-testid="runbar-waits">{waitsUntil}</small>}
                {!c.phone && !grace && !waitsUntil && behind && <small className="hint-text" data-testid="runbar-behind">{t('limits.runbar_behind', { time: clock(behind.time), stretch: behind.name })}</small>}
                {!c.phone && !grace && !waitsUntil && !behind && !nextLine && fp?.ends_at_unix != null && <small className="hint-text" data-testid="runbar-ends">{t('deepsky.chip_ends', { time: formatTime(new Date(fp.ends_at_unix * 1000)) })}</small>}
              </div>
              {!c.phone && fp && fp.frames_total > 0 && <progress className="runbar-progress" max={fp.frames_total} value={fp.frames_done} aria-label={t('deepsky.run_frames', { done: fp.frames_done, total: fp.frames_total })} />}
            </>
          )}
          {more && <button type="button" className="rescue" aria-haspopup="dialog" aria-expanded={details} aria-label={t('runbar.details_label')} data-testid="runbar-details" onClick={() => { setMenu(false); setDetails(!details) }}>{t('runbar.details')}</button>}
          {grace && found && <button type="button" className="rescue" data-testid="run-recovery-wait" disabled={act.busy} onClick={() => void act.run(() => sayWait(found.run_id))}>{t('deepsky.recovery.wait')}</button>}
          {needs && rec && <ResumeControl r={rec} sheet onAsk={() => setDetails(false)} />}
          {(running || paused) && !needs && (
            <>
              {planRun
                ? <PlanPause status={status ?? null} sheet onAsk={() => setDetails(false)} />
                : <button type="button" className="rescue" data-testid="ds-pause" disabled={!pausable} onClick={() => (spoils ? setAsking('pause') : pause())}>{t(paused ? 'deepsky.resume_run' : 'deepsky.pause_run')}</button>}
              {planRun && !c.phone && (place?.panel
                ? <button type="button" className="rescue" data-testid="runbar-skip-panel" disabled={!!planRun.pending} aria-describedby={planRun.pending ? 'run-pending-why' : undefined} onClick={() => { setMenu(false); setAsking('skip_panel') }}>{t('mosaic.skip_panel')}</button>
                : <button type="button" className="rescue" data-testid="runbar-skip" disabled={!!planRun.pending} aria-describedby={planRun.pending ? 'run-pending-why' : undefined} onClick={() => { setMenu(false); setAsking('skip') }}>{t('runbar.skip')}</button>)}
              <div className="runbar-more">
                <button type="button" className="rescue" aria-haspopup="menu" aria-expanded={menu} aria-label={t('runbar.more')} data-testid="runbar-more" onClick={() => setMenu(!menu)}>{t('runbar.more_short')}</button>
                {menu && (
                  <div className="runbar-menu" role="menu" data-testid="runbar-menu">
                    {/* the phone keeps the rescue set of its design (Pause, Abort, Park, Stop motion) */}
                    {planRun && !c.phone && <>
                      {place?.panel && <button type="button" role="menuitem" data-testid="runbar-skip" disabled={!!planRun.pending} onClick={() => { setMenu(false); setAsking('skip') }}>{t('runbar.skip')}</button>}
                      <button type="button" role="menuitem" data-testid="runbar-end" disabled={planRun.pending === 'end'} onClick={() => { setMenu(false); setAsking('end') }}>{t('runbar.end')}</button>
                    </>}
                    <button type="button" role="menuitem" data-testid="runbar-park" onClick={() => { setMenu(false); setAsking('park') }}>{t('deepsky.mount.park')}</button>
                    <button type="button" role="menuitem" className="danger" data-testid="ds-abort" onClick={() => { setMenu(false); if (status && stopAsks(status) && !paused) setAsking('abort'); else stop() }}>{t('deepsky.abort')}</button>
                  </div>
                )}
              </div>
            </>
          )}
          {needs && rec && planRun && !c.phone && <button type="button" className="rescue" data-testid="runbar-end" onClick={() => setAsking('end')}>{t('runbar.end')}</button>}
          {needs && rec && (
            <button type="button" className="rescue" data-testid="ds-abort" onClick={() => stop()}>{t('deepsky.abort')}</button>
          )}
          <button type="button" className={motionNow(status) ? 'rescue stop' : 'rescue'} data-testid="ds-stop-motion" onClick={() => { void act.run(() => api('POST', '/mount/stop')) }}>{t('deepsky.stop_motion')}</button>
        </>
      )}
      {details && more && <RunDetails status={status ?? null} onClose={() => setDetails(false)} />}
      <ErrorLine error={act.err} />
    </div>
  )
}
