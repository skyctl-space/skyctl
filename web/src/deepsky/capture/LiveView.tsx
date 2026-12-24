import { grewOf } from '../limits/grew'
import { useEffect, useState } from 'react'
import { api } from '../../api'
import { Histogram } from '../../components/Histogram'
import { ExposureBar, useExposureProgress } from '../../components/LongExposure'
import { Term } from '../../components/Term'
import { PolarLine } from '../../components/PolarRun'
import { notReadyWhy } from '../singleExposures'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { Crosshair, CrosshairChip } from '../../components/PolarCrosshair'
import { useStretchMode, type StretchMode } from '../../stretch'
import type { PanelCtx } from '../../shell/types'
import { usePlans } from '../plan/api'
import { ExposureSelect } from './Exposure'
import { NumberField } from './NumberField'
import { FocusScore, StarZoom, useFocusAssist, ZoomLevels, type Zoom } from './FocusAssist'
import { starSizeOff } from '../../components/StarSize'
import { setPictureFocus, usePictureFocus } from '../../shell/pictureMode'
import { FilterMark, FootChips, TopChips } from '../monitor/Chips'
import { Filmstrip, Thumb } from '../monitor/Filmstrip'
import { runningNow } from '../monitor/data'
import { exposureOf, span } from './store'
import { useStackView, type StackView } from './liveStackView'
import { restartedLine } from './LiveStack'
import { useRunFrames } from '../history'

const STRETCH: StretchMode[] = ['off', 'auto', 'faint']

/** The live stack replaces the stream while there is one with a frame in it and the person has not asked for the last frame. */
function showingStack(status: PanelCtx['status'], view: StackView) {
  const s = status?.live_stack
  return view === 'stack' && !!s && s.frames_added > 0 ? s : null
}

function Picture({ status, focusing }: { status: PanelCtx['status']; /** Focus assist measures and marks the last frame: never a stack over it */ focusing?: boolean }) {
  const [view] = useStackView()
  const s = focusing ? null : showingStack(status, view)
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
 * screen keeps the camera in single exposures by itself (singleExposures.ts); the moment it is not yet, the buttons wait and say so.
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
    : !still ? notReadyWhy(status) : null
  return (
    <div className="lv-card lv-testbar" role="group" aria-label={t('deepsky.test_bar')} data-testid="ds-testbar">
      {still && <ExposureSelect status={status} run={(f) => void run(f)} />}
      <button type="button" data-testid="ds-expose" disabled={!!why || busy || !!progress} aria-describedby={why ? 'ds-test-why' : undefined} onClick={() => void run(() => api('POST', '/camera/expose'))}>{t('deepsky.test_exposure')}</button>
      <NumberField label={t('deepsky.save_frames_n')} value={frames} min={1} max={100000} onSet={(v) => setFrames(Math.round(v))} />
      <button type="button" data-testid="ds-save-frames" disabled={!!why || busy} aria-describedby={why ? 'ds-test-why' : undefined} onClick={() => void run(() => api('POST', '/capture/sequence', { frames, format }))}>{t('deepsky.save_frames', { count: frames })}</button>
      {why ? <p className="hint-text" id="ds-test-why" data-why="">{why}</p> : <span className="hint-text">{t('deepsky.test_note')}</span>}
      <ErrorLine error={err} />
    </div>
  )
}

/** The Monitor's switch of the picture's view, in the card's header (approved visual design): *Follows the run* or *Focus assist*. */
export function ViewSwitch({ c }: { c: PanelCtx }) {
  const off = starSizeOff(c.status)
  const focusing = usePictureFocus() && !off
  return (
    <>
      <div className="seg" role="radiogroup" aria-label={t('deepsky.view_mode')}>
        <button type="button" role="radio" aria-checked={!focusing} className={focusing ? '' : 'on'} data-testid="ds-view-follow" onClick={() => setPictureFocus(false)}>{t('deepsky.view_follow')}</button>
        <button type="button" role="radio" aria-checked={focusing} className={focusing ? 'on' : ''} data-testid="ds-fa-toggle" disabled={!!off} title={off ?? undefined} aria-describedby={off ? 'ds-fa-why' : undefined} onClick={() => setPictureFocus(true)}>{t('deepsky.fa_toggle')}</button>
      </div>
      <Term id="focus-assist"><></></Term>
    </>
  )
}

/**
 * The Monitor's picture (approved visual design, visual/07 and 08): the run's numbers as chips on it, the last frames under it; in Focus assist the chosen star
 * enlarged with its profile and the focus score along the foot. One test bar while nothing runs. No live video anywhere in deep sky.
 */
function Tools({ c }: { c: PanelCtx }) {
  const status = c.status
  const cam = status?.camera
  const [histogram, setHistogram] = useState(false)
  const wanted = usePictureFocus()
  const [zoom, setZoom] = useState<Zoom>(4)
  const [star, setStar] = useState<{ x: number; y: number; w: number; h: number } | null>(null)
  const [shown, setShown] = useState<number | null>(null)
  const off = starSizeOff(status)
  const focusing = wanted && !off
  const assist = useFocusAssist(status, focusing)
  const progress = useExposureProgress(status)
  const running = runningNow(status)
  const paused = !!status?.capture.paused
  const { runId, data } = useRunFrames(c)
  const last = assist.last?.measured ? assist.last : null
  useEffect(() => { setShown(null) }, [runId])
  const filter = status?.filter_wheel?.filter
  const exp = exposureOf(status)
  return (
    <>
      <div className="lv-stage">
        {shown !== null && runId ? <Thumb runId={runId} n={shown} big /> : <Picture status={status} focusing={focusing} />}
        <Crosshair status={status} />
        {focusing && star && shown === null && (
          <svg className="fa-mark" viewBox={`0 0 ${star.w} ${star.h}`} preserveAspectRatio="xMidYMid meet" aria-hidden="true">
            <rect x={star.x - star.w / 56} y={star.y - star.w / 56} width={star.w / 28} height={star.w / 28} />
          </svg>
        )}
        {/* one column over the picture, so that what lies on it never covers each other (top: what the picture is; bottom: what the night is at and what one can do) */}
        <div className="lv-over">
          <div className="lv-top">
            <div className="lv-mode">
              {off && <p className="lv-chip hint-text" id="ds-fa-why" data-why="">{off}</p>}
              {focusing && (
                <div className="lv-chips" data-testid="ds-fa-chips">
                  <span className="lv-chip" data-chip="setup">{filter && <FilterMark name={filter} />}<span>{exp ? t('deepsky.mon.exposure_bin', { seconds: String(Math.round(exp.value / 1e4) / 100), bin: cam?.binning ?? 1 }) : ''}</span></span>
                  {last && <span className="lv-chip" data-chip="stars">{t('deepsky.chip_stars', { count: last.stars })}</span>}
                  {last && <span className="lv-chip" data-chip="hfr" data-testid="ds-fa-hfr">{t('deepsky.chip_hfr', { hfr: last.hfr_px.toFixed(2) })}</span>}
                  {assist.last && !assist.last.measured && <span className="lv-chip" data-testid="ds-fa-none">{t('deepsky.fa_none')}</span>}
                </div>
              )}
              {!focusing && <TopChips c={c} />}
            </div>
            <div className="lv-info">
              {cam?.manual_exposure && !running && !cam.picture_ready && !progress && shown === null && <span className="lv-chip">{t('deepsky.no_picture_yet')}</span>}
              {shown !== null && <button type="button" className="lv-chip lv-back" data-testid="ds-film-back" onClick={() => setShown(null)}>{t('deepsky.mon.film_back', { n: shown })}</button>}
              {!focusing && <StackChips status={status} />}
              <CrosshairChip status={status} />
              {status?.polar && <div className="lv-chip"><PolarLine status={status} /></div>}
              {focusing && (
                <div className="fa-panel" data-testid="ds-fa-panel">
                  <StarZoom zoom={zoom} onStar={setStar} />
                  {last && <p>{last.fwhm_arcsec != null ? t('deepsky.mon.star_numbers', { hfr: last.hfr_px.toFixed(1), fwhm: last.fwhm_arcsec.toFixed(1) }) : t('deepsky.mon.star_numbers_px', { hfr: last.hfr_px.toFixed(1), fwhm: last.fwhm_px.toFixed(1) })}</p>}
                  <ZoomLevels zoom={zoom} setZoom={setZoom} />
                </div>
              )}
            </div>
          </div>
          <div className="lv-bottom">
            {cam && histogram && cam.histogram.length > 0 && <div className="lv-hist" data-testid="ds-histogram"><Histogram bins={cam.histogram} saturated={cam.saturated} rgb={cam.histogram_rgb} saturatedRgb={cam.saturated_rgb} /></div>}
            <div className="lv-foot">
              <div className="lv-main">
                {progress && <ExposureBar p={progress} />}
                {paused && <span className="lv-chip" data-testid="ds-paused">{t('deepsky.follow_paused', { done: status!.capture.done })}</span>}
                {focusing ? <FocusScore assist={assist} /> : <FootChips c={c} />}
                {!focusing && !running && <TestBar status={status} />}
              </div>
              <ViewTools histogram={histogram} setHistogram={setHistogram} />
            </div>
          </div>
        </div>
      </div>
      {!focusing && runId && <Filmstrip runId={runId} frames={data?.frames ?? []} shown={shown} pick={setShown} grew={grewOf(c.status)?.frames ?? 0} />}
    </>
  )
}

/** A phone shows the picture only (and how far the exposure is): it acts on nothing. */
export const LiveViewBody = ({ c }: { c: PanelCtx }) => (c.phone ? <Picture status={c.status} /> : <Tools c={c} />)
