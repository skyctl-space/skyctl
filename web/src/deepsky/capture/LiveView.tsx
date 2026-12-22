import { useEffect, useRef, useState } from 'react'
import { api } from '../../api'
import { Histogram } from '../../components/Histogram'
import { ExposureBar, useExposureProgress } from '../../components/LongExposure'
import { Term } from '../../components/Term'
import { PolarLine } from '../../components/PolarRun'
import { StillButton } from '../../components/StillButton'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { Crosshair, CrosshairChip } from '../../components/PolarCrosshair'
import { useStretchMode, type StretchMode } from '../../stretch'
import type { PanelCtx } from '../../shell/types'
import { usePlans } from '../plan/api'
import { ExposureSelect } from './Exposure'
import { NumberField } from './NumberField'
import { AutofocusControl, FocusOverlay, StarZoom, useFocusAssist, ZoomLevels, type Zoom } from './FocusAssist'
import { exposureOf, span } from './store'
import { useStackView, type StackView } from './liveStackView'
import { restartedLine } from './LiveStack'
import { activeRun } from '../plan/run'
import { useRunFrames } from '../history'
import { formatTime } from '../../timeofday'

const STRETCH: StretchMode[] = ['off', 'auto', 'faint']

/** The live stack replaces the stream while there is one with a frame in it and the person has not asked for the last frame. */
function showingStack(status: PanelCtx['status'], view: StackView) {
  const s = status?.live_stack
  return view === 'stack' && !!s && s.frames_added > 0 ? s : null
}

function Picture({ status }: { status: PanelCtx['status'] }) {
  const [view] = useStackView()
  const s = showingStack(status, view)
  if (s) return <img className="ds-picture" data-testid="ds-stack-picture" src={`/api/live-stack/picture?v=${s.picture_seq}`} alt={t('deepsky.ls.picture_alt')} draggable={false} />
  return <img className="ds-picture" src="/stream.mjpg?fps=4" alt={t('deepsky.p_live_view')} draggable={false} />
}

/** What the stack is, as chips on the picture: frames and light, the stars it is lined up on, how many were left out. */
function StackChips({ status }: { status: PanelCtx['status'] }) {
  const [view] = useStackView()
  // the chips also stay for a stack that started again and has no frame yet (the stream is shown, the chip says why it is empty)
  const s = showingStack(status, view) ?? (view === 'stack' && status?.live_stack?.restarted && status.live_stack.state === 'running' ? status.live_stack : null)
  if (!s) return null
  return (
    <div className="lv-chips" data-testid="ds-stack-chips">
      {s.target && <span className="lv-chip" data-chip="target">{s.target}</span>}
      <span className="lv-chip" data-chip="frame">{t('deepsky.ls.chip_frame', { time: span(s.frame_s) })}</span>
      <span className="lv-chip" data-chip="stack">{t('deepsky.ls.frames', { count: s.frames_added })} · {t('deepsky.ls.light', { time: span(s.total_exposure_s) })}</span>
      <span className="lv-chip" data-chip="aligned">{t('deepsky.ls.stars', { count: s.stars })}</span>
      {s.restarted && <span className="lv-chip" data-chip="restarted" title={restartedLine(s.restarted)}>{t('deepsky.ls.chip_restarted')}</span>}
      {s.frames_rejected > 0 && <span className="lv-chip" data-chip="left-out">{t('deepsky.ls.chip_left_out', { count: s.frames_rejected })}</span>}
    </div>
  )
}


/** The sequence's own clock: seconds into the exposure of the frame being taken (it starts again when a frame is finished), null when no sequence runs. */
function useFollow(status: PanelCtx['status']): { frame: number; total: number | null; into: number; each: number; paused: boolean } | null {
  const cap = status?.capture
  const exp = exposureOf(status)
  const running = !!cap && cap.state === 'sequence'
  const done = cap?.done ?? 0
  const since = useRef(Date.now())
  const at = useRef(-1)
  const [, tick] = useState(0)
  if (running && at.current !== done) { at.current = done; since.current = Date.now() }
  if (!running) at.current = -1
  const paused = !!cap?.paused
  useEffect(() => { if (!running || paused) return; const i = setInterval(() => tick((n) => n + 1), 250); return () => clearInterval(i) }, [running, paused])
  if (!running || !exp) return null
  const each = exp.value / 1e6
  return { frame: done + 1, total: cap.total, into: Math.min(each, (Date.now() - since.current) / 1000), each, paused }
}

/** The one view follows the sequence: the frame being exposed (or the last finished one, which the stream keeps showing), and the bar to the next frame. */
function FollowBar({ status }: { status: PanelCtx['status'] }) {
  const f = useFollow(status)
  if (!f) return null
  const sentence = f.paused ? t('deepsky.follow_paused', { done: f.frame - 1 })
    : f.into >= f.each ? t('deepsky.follow_waiting', { frame: f.frame })
    : f.total ? t('deepsky.follow_exposing', { frame: f.frame, total: f.total, into: Math.round(f.into), each: span(f.each) })
    : t('deepsky.follow_exposing_open', { frame: f.frame, into: Math.round(f.into), each: span(f.each) })
  return (
    <div className="exp-progress-body" role="progressbar" aria-label={t('deepsky.follow_label')} aria-valuemin={0} aria-valuemax={Math.round(f.each * 10) / 10} aria-valuenow={Math.round(f.into * 10) / 10} data-testid="ds-follow">
      <div className="exp-bar"><div style={{ width: `${(100 * f.into) / f.each}%` }} /></div>
      <span>{sentence}</span>
    </div>
  )
}

/**
 * What the picture is, as chips on it while a run goes (cohesion mockup 01-monitor): the target, the last finished frame (number, filter, exposure), the size and
 * count of its stars and the sensor's temperature. Only what the box has measured: no chip for a number it does not have.
 */
function RunChips({ c }: { c: PanelCtx }) {
  const { data } = useRunFrames(c)
  const run = activeRun(c.status)
  const running = !!run || (!!c.status && c.status.capture.state !== 'idle') || c.status?.filter_plan?.phase === 'running'
  if (!running) return null
  const frames = data?.frames ?? []
  const last = frames[frames.length - 1]
  const temp = c.status?.camera?.temperature_c
  const chips: { key: string; text: string }[] = []
  if (run?.target_name) chips.push({ key: 'target', text: t('deepsky.chip_target', { n: run.target_index, name: run.target_name }) })
  if (last) {
    const secs = last.exposure_s != null ? String(Math.round(last.exposure_s * 100) / 100) : null
    if (secs) chips.push({ key: 'frame', text: last.filter ? t('deepsky.chip_frame', { n: frames.length, filter: last.filter, seconds: secs }) : t('deepsky.chip_frame_no_filter', { n: frames.length, seconds: secs }) })
    if (last.hfr_px != null) chips.push({ key: 'hfr', text: t('deepsky.chip_hfr', { hfr: last.hfr_px.toFixed(1) }) })
    if (last.stars > 0) chips.push({ key: 'stars', text: t('deepsky.chip_stars', { count: last.stars }) })
  }
  if (temp != null) chips.push({ key: 'temp', text: t('deepsky.chip_temp', { temp: temp.toFixed(1) }) })
  const fp = c.status?.filter_plan?.phase === 'running' ? c.status.filter_plan : null
  if (run && fp) chips.push({ key: 'progress', text: t('deepsky.run_frames', { done: fp.frames_done, total: fp.frames_total }) })
  if (run && fp?.ends_at_unix != null) chips.push({ key: 'ends', text: t('deepsky.chip_ends', { time: formatTime(new Date(fp.ends_at_unix * 1000)) }) })
  if (chips.length === 0) return null
  return <div className="lv-chips" data-testid="ds-run-chips">{chips.map((x) => <span key={x.key} className="lv-chip" data-chip={x.key}>{x.text}</span>)}</div>
}

/** The screen's stretch (display only; the files stay raw) and the histogram of the raw frame, behind one round button on the picture. */
function ViewTools({ histogram, setHistogram }: { histogram: boolean; setHistogram: (v: boolean) => void }) {
  const [stretch, setStretch] = useStretchMode()
  const [open, setOpen] = useState(false)
  return (
    <div className="lv-view">
      {open && (
        <div className="lv-card lv-view-pop" role="group" aria-label={t('deepsky.view_tools')} data-testid="ds-view-tools">
          <div className="seg" role="radiogroup" aria-label={t('deepsky.stretch')}>
            {STRETCH.map((m) => <button key={m} type="button" role="radio" aria-checked={stretch === m} className={stretch === m ? 'on' : ''} onClick={() => setStretch(m)}>{t(`deepsky.stretch_${m}`)}</button>)}
          </div>
          <button type="button" aria-pressed={histogram} onClick={() => setHistogram(!histogram)}>{t('deepsky.histogram')}</button>
        </div>
      )}
      <button type="button" className="lv-round" aria-expanded={open} aria-label={t('deepsky.view_tools')} title={t('deepsky.view_tools')} data-testid="ds-view-button" onClick={() => setOpen(!open)}>&#9681;</button>
    </div>
  )
}

/**
 * The one test bar, on the picture while nothing runs: the exposure, *Take one* (a test frame, not saved) and *Take N frames* (saved, a run of its own). The
 * camera needs Still for both; while it is not, the bar says so and has the one tap that switches it (there is no Video or Still switch on this screen).
 */
function TestBar({ status }: { status: PanelCtx['status'] }) {
  const cam = status?.camera
  const progress = useExposureProgress(status)
  const { err, busy, run } = useAction()
  const still = !!cam?.manual_exposure
  // the hand run: N frames saved with the camera as it is (a run of its own, with a run id; the night is the Sequence's)
  const [frames, setFrames] = useState(10)
  const format = usePlans().doc?.form.defaults?.format ?? 'fits'
  const why = !cam ? t('deepsky.why_no_camera')
    : status?.capture.paused ? t('deepsky.why_paused')
    : status?.guiding.state === 'calibrating' ? t('deepsky.why_calibrating')
    : !still ? t('deepsky.why_not_still') : null
  return (
    <div className="lv-card lv-testbar" role="group" aria-label={t('deepsky.test_bar')} data-testid="ds-testbar">
      {still && <ExposureSelect status={status} run={(f) => void run(f)} />}
      <button type="button" data-testid="ds-expose" disabled={!!why || busy || !!progress} aria-describedby={why ? 'ds-test-why' : undefined} onClick={() => void run(() => api('POST', '/camera/expose'))}>{t('deepsky.test_exposure')}</button>
      <NumberField label={t('deepsky.save_frames_n')} value={frames} min={1} max={100000} onSet={(v) => setFrames(Math.round(v))} />
      <button type="button" data-testid="ds-save-frames" disabled={!!why || busy} aria-describedby={why ? 'ds-test-why' : undefined} onClick={() => void run(() => api('POST', '/capture/sequence', { frames, format }))}>{t('deepsky.save_frames', { count: frames })}</button>
      {why ? <p className="hint-text" id="ds-test-why" data-why="">{why}</p> : <span className="hint-text">{t('deepsky.test_note')}</span>}
      {!still && <StillButton status={status} />}
      <ErrorLine error={err} />
    </div>
  )
}

/**
 * Monitor C (decided 2026-12-19): one picture that follows the run, a switch for the Focus assist view, the run's numbers as chips, and one test bar on the
 * picture while nothing runs. Nothing under the picture, and no Video or Still.
 */
function Tools({ c }: { c: PanelCtx }) {
  const status = c.status
  const cam = status?.camera
  const [histogram, setHistogram] = useState(false)
  const [assistOn, setAssistOn] = useState(false)
  const [zoom, setZoom] = useState<Zoom>(4)
  const assist = useFocusAssist(status, assistOn)
  const progress = useExposureProgress(status)
  const idle = !status || (status.capture.state === 'idle' && status.filter_plan?.phase !== 'running' && !activeRun(status))
  const focusing = assistOn && !assist.off
  return (
    <div className="lv-stage">
      <Picture status={status} />
      <Crosshair status={status} />
      {/* one column over the picture, so that what lies on it never covers each other (top: what the view is and what the camera does; bottom: what one can do) */}
      <div className="lv-over">
        <div className="lv-top">
          <div className="lv-mode">
            <div className="lv-card seg" role="radiogroup" aria-label={t('deepsky.view_mode')}>
              <button type="button" role="radio" aria-checked={!focusing} className={focusing ? '' : 'on'} data-testid="ds-view-follow" onClick={() => setAssistOn(false)}>{t('deepsky.view_follow')}</button>
              <button type="button" role="radio" aria-checked={focusing} className={focusing ? 'on' : ''} data-testid="ds-fa-toggle" disabled={!!assist.off} aria-describedby={assist.off ? 'ds-fa-why' : undefined} onClick={() => setAssistOn(true)}>{t('deepsky.fa_toggle')}</button>
              <Term id="focus-assist"><></></Term>
            </div>
            {assist.off && <p className="lv-chip hint-text" id="ds-fa-why" data-why="">{assist.off}</p>}
            {focusing && <FocusOverlay assist={assist} />}
            {focusing && <StarZoom zoom={zoom} />}
            {focusing && <div className="lv-card"><ZoomLevels zoom={zoom} setZoom={setZoom} /></div>}
            {(focusing || status?.star_focus?.phase === 'running') && <AutofocusControl status={status} />}
          </div>
          <div className="lv-info">
            {cam?.manual_exposure && idle && !cam.picture_ready && !progress && <span className="lv-chip">{t('deepsky.no_picture_yet')}</span>}
            <StackChips status={status} />
            <RunChips c={c} />
            <CrosshairChip status={status} />
            {status?.polar && <div className="lv-chip"><PolarLine status={status} /></div>}
          </div>
        </div>
        <div className="lv-bottom">
          {cam && histogram && cam.histogram.length > 0 && <div className="lv-hist" data-testid="ds-histogram"><Histogram bins={cam.histogram} saturated={cam.saturated} rgb={cam.histogram_rgb} saturatedRgb={cam.saturated_rgb} /></div>}
          <div className="lv-foot">
            <div className="lv-main">
              {progress && <ExposureBar p={progress} />}
              {!progress && <FollowBar status={status} />}
              {idle && <TestBar status={status} />}
            </div>
            <ViewTools histogram={histogram} setHistogram={setHistogram} />
          </div>
        </div>
      </div>
    </div>
  )
}

/** A phone shows the picture only (and how far the exposure is): it acts on nothing. */
export const LiveViewBody = ({ c }: { c: PanelCtx }) => (c.phone ? <Picture status={c.status} /> : <Tools c={c} />)
