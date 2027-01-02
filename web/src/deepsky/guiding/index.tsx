import { Badge } from '../../components/Badge'
import { useEffect, useId, useState } from 'react'
import { api, GuideCameraStatus, Status, StarGuideStatus } from '../../api'
import { InlineConfirm } from '../../components/InlineConfirm'
import { ErrorLine, NumInput, ToneIcon, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { formatTime } from '../../timeofday'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { profileOf } from '../../profile'
import { GuidePicture } from '../devices/GuideCamera'
import { openAssistant } from './assistantStore'
import { openGuideLog } from '../logs/guide/store'
import { CalAdviceLine, calAdvice } from './CalAdvice'
import { Bullseye, GuidePlot, useGuideSamples } from '../monitor/GuideGraph'

type G = StarGuideStatus
const RUNNING: G['state'][] = ['selecting', 'guiding', 'lost', 'waiting_camera']
const tone = (s: G['state']) => (s === 'guiding' ? 'ok' : s === 'lost' || s === 'waiting_camera' ? 'warn' : s === 'idle' ? 'off' : 'needs')

/** Why Calibrate or Start cannot be used now, from what the status already says; the box stays the authority and answers a refusal in its own words. */
export function whyNot(status: Status, g: G | null | undefined, forStart: boolean): string | null {
  const cam = status.guide_camera
  if (!cam) return t('deepsky.guiding.no_camera')
  if (g && (g.state === 'calibrating' || RUNNING.includes(g.state))) return g.state === 'calibrating' ? t('deepsky.guiding.why_calibrating') : t('deepsky.guiding.why_running')
  if (!status.mount) return t('deepsky.guiding.why_no_mount')
  if (status.mount.no_guide_pulses) return t('tracktab.why_no_guide_pulses')
  if (status.mount.alt_az) return t('deepsky.guiding.why_alt_az')
  if (status.mount.park === 'parked' || status.mount.park === 'parking') return t('deepsky.guiding.why_parked')
  if (!status.mount.tracking) return t('deepsky.guiding.why_not_tracking')
  if (status.guiding.state !== 'off') return t('deepsky.guiding.why_solar')
  if (cam.scale_arcsec_px == null) return t('deepsky.guiding.why_optics')
  if (forStart && !g?.calibrated) return t('deepsky.guiding.why_calibrate_first')
  return null
}

const next = [0.5, 1, 2, 4] // the guide camera's exposure presets

/** The way out of a reason, under it: the missing guide optics as fields, tracking as one tap (asked first, as on the Mount panel), a longer exposure after a run that found no star. */
function Fix({ status, why, noStar }: { status: Status; why: 'optics' | 'tracking' | null; noStar: number | null }) {
  const act = useAction()
  const [ask, setAsk] = useState(false)
  const [focal, setFocal] = useState('')
  const [pixel, setPixel] = useState('')
  const cam = status.guide_camera!
  const mainFocal = status.optics?.effective_focal_mm ?? null
  const put = (body: Record<string, number>) => void act.run(() => api('PUT', '/guide-camera/settings', body))
  const longer = next.find((x) => x > cam.exposure_s)
  return (
    <>
      {why === 'optics' && <Optics cam={cam} mainFocal={mainFocal} busy={act.busy} focal={focal} pixel={pixel} setFocal={setFocal} setPixel={setPixel} put={put} />}
      {why === 'tracking' && (ask
        ? <InlineConfirm label={t('confirm.tracking_label')} action={t('confirm.tracking_do')} text={t('confirm.tracking_on')} onCancel={() => setAsk(false)} onConfirm={() => { setAsk(false); void act.run(() => api('POST', '/mount/tracking', { enabled: true })) }} />
        : <button type="button" data-testid="ds-guide-fix-track" disabled={act.busy || !!status.goto || !!status.mount?.slewing} onClick={() => setAsk(true)}>{profileOf(status) === 'deep_sky' && status.mount?.rate === 'sidereal' ? t('deepsky.guiding.fix_track_star') : t('deepsky.guiding.fix_track')}</button>)}
      {noStar != null && (
        <div data-testid="ds-guide-nostar">
          <p className="gate-why hint-text" role="note">{t('deepsky.guiding.why_no_star', { s: cam.exposure_s })}</p>
          {longer != null && <button type="button" data-testid="ds-guide-fix-exposure" disabled={act.busy} onClick={() => void act.run(async () => { await api('PUT', '/guide-camera/settings', { exposure_s: longer }); await api('POST', '/notices/ack', { id: noStar }) })}>{t('deepsky.guiding.fix_exposure', { s: longer })}</button>}
        </div>
      )}
      <ErrorLine error={act.err} />
    </>
  )
}

/** The guide optics that are missing, only those, sent to the box as the Guide camera Inspector sends them. An off-axis guider takes the setup's focal length, so there is nothing to type: a link. */
function Optics({ cam, mainFocal, busy, focal, pixel, setFocal, setPixel, put }: { cam: GuideCameraStatus; mainFocal: number | null; busy: boolean; focal: string; pixel: string; setFocal: (v: string) => void; setPixel: (v: string) => void; put: (b: Record<string, number>) => void }) {
  const needFocal = cam.focal_mm == null && !cam.focal_from_setup
  const needPixel = cam.pixel_um == null
  const body: Record<string, number> = {}
  if (needFocal && Number(focal) > 0) body.focal_mm = Number(focal)
  if (needPixel && Number(pixel) > 0) body.pixel_um = Number(pixel)
  const complete = (!needFocal || body.focal_mm != null) && (!needPixel || body.pixel_um != null)
  return (
    <div className="ds-guide-fix" data-testid="ds-guide-fix-optics">
      {cam.focal_from_setup && cam.focal_mm == null && <><p className="hint-text">{t('deepsky.devices.guide_oag_no_focal')}</p><a href="#/equipment">{t('deepsky.guiding.fix_setup')}</a></>}
      {needFocal && (
        <label>{t('deepsky.devices.guide_focal')}
          <NumInput  inputMode="decimal" min={10} max={5000} step={1} value={focal} onValue={setFocal} data-testid="ds-guide-fix-focal" />
        </label>
      )}
      {needPixel && (
        <label>{t('deepsky.devices.guide_pixel')}
          <NumInput  inputMode="decimal" min={0.5} max={30} step={0.01} value={pixel} onValue={setPixel} data-testid="ds-guide-fix-pixel" />
        </label>
      )}
      {needFocal && mainFocal != null && !needPixel && <button type="button" data-testid="ds-guide-fix-same" disabled={busy} onClick={() => put({ focal_mm: Math.round(mainFocal) })}>{t('deepsky.guiding.fix_same', { focal: Math.round(mainFocal) })}</button>}
      {(needFocal || needPixel) && <button type="button" data-testid="ds-guide-fix-apply" disabled={busy || !complete} onClick={() => put(body)}>{t('deepsky.devices.guide_apply')}</button>}
    </div>
  )
}

/** The chips of a guide camera that reads only a box: what it reads, how old the picture is, and the lost star (M4 of the PHD2 parity mockups). */
function BoxChips({ cam }: { cam: GuideCameraStatus }) {
  const s = cam.subframe
  const age = s?.full_age_s
  const mmss = (v: number) => `${Math.floor(v / 60)}:${String(Math.floor(v % 60)).padStart(2, '0')}`
  if (!s && cam.whole_frame_because !== 'lost') return null
  return (
    <div className="ds-guide-chips" data-testid="ds-guide-chips">
      {s && <span className="lv-chip" data-testid="ds-guide-box-chip">{t('deepsky.guiding.box_chip', { px: Math.max(s.width, s.height) })}</span>}
      {s && age != null && <span className="lv-chip" data-testid="ds-guide-box-age">{t('deepsky.guiding.box_age', { age: mmss(age) })}</span>}
      {!s && cam.whole_frame_because === 'lost' && <span className="lv-chip" data-testid="ds-guide-box-lost"><ToneIcon tone="warn" size={12} /> {t('deepsky.guiding.box_lost')}</span>}
    </div>
  )
}

/** The marked stars over the picture: the marks are in the guide picture's own pixels, so the overlay takes the picture's box and its size as the view box. */
function Picture({ status, g }: { status: Status; g: G | null | undefined }) {
  const cam = status.guide_camera!
  const marks = g?.marks ?? []
  return (
    <div className="ds-guide-frame" data-boxed={cam.subframe ? '' : undefined}>
      <GuidePicture g={cam} />
      {cam.subframe && (
        <svg className="ds-guide-box" data-testid="ds-guide-box" viewBox={`0 0 ${cam.subframe.full_width} ${cam.subframe.full_height}`} preserveAspectRatio="none" aria-hidden="true">
          <rect x={cam.subframe.x} y={cam.subframe.y} width={cam.subframe.width} height={cam.subframe.height} />
        </svg>
      )}
      <BoxChips cam={cam} />
      {cam.width != null && cam.height != null && marks.length > 0 && (
        <svg className="ds-guide-marks" data-testid="ds-guide-marks" viewBox={`0 0 ${cam.width} ${cam.height}`} preserveAspectRatio="none" aria-hidden="true">
          {marks.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={Math.max(6, cam.width! / 60)} />)}
        </svg>
      )}
    </div>
  )
}

/** The newest guide log of the box (`guide-<time>.log` in a day's internal logs), found in the log listing; absent until the guider wrote one. */
function useGuideLog(active: boolean, state: string | undefined): string | null {
  const [href, setHref] = useState<string | null>(null)
  useEffect(() => {
    if (!active) return
    let live = true
    api<{ path: string }[]>('GET', '/debug/logs').then((list) => {
      const m = list.map((f) => /^internal\/([^/]+)\/(guide-[^/]+\.log)$/.exec(f.path)).find((x) => x)
      if (live) setHref(m ? `/api/debug/internal/${m[1]}/${m[2]}` : null)
    }).catch(() => { /* no listing, no link */ })
    return () => { live = false }
  }, [active, state])
  return href
}

const calWhen = (at: number | null) => (at ? `${new Date(at * 1000).toLocaleDateString([], { dateStyle: 'short' })} ${formatTime(new Date(at * 1000))}` : '')
const arcsec = (px: number | null | undefined, scale: number | null | undefined) => (px != null && scale != null ? (px * scale).toFixed(2) : null)

function GuidingBody({ c }: { c: PanelCtx }) {
  const status = c.status
  const act = useAction()
  const whyId = useId()
  const [amount, setAmount] = useState('10')
  const g = status?.guide
  const cam = status?.guide_camera
  const state = g?.state ?? 'idle'
  const log = useGuideLog(!c.phone && !!g, state)
  const monitor = c.workspace === 'monitor' && !c.phone
  const samples = useGuideSamples(monitor && !!cam)
  if (!status) return null
  if (!cam) {
    return (
      <div className="ds-guiding">
        <p className="hint-text" id={whyId} data-testid="ds-guide-none">{t('deepsky.guiding.no_camera')}</p>
        {!c.phone && (
          <div className="ds-guide-buttons">
            <button type="button" data-testid="ds-guide-start" disabled aria-describedby={whyId}>{t('deepsky.guiding.start')}</button>
            <button type="button" data-testid="ds-guide-calibrate" disabled aria-describedby={whyId}>{t('deepsky.guiding.calibrate')}</button>
          </div>
        )}
      </div>
    )
  }
  const scale = cam.scale_arcsec_px
  const running = RUNNING.includes(state)
  const calibrating = state === 'calibrating'
  const calWhy = whyNot(status, g, false)
  const startWhy = whyNot(status, g, true)
  const ditherWhy = state === 'guiding' ? (g?.dither?.settling ? t('deepsky.guiding.why_settling') : null) : t('deepsky.guiding.why_dither_not_guiding')
  const amountN = Number(amount)
  const amountOk = Number.isFinite(amountN) && amountN >= 1 && amountN <= 60
  const reason = (!running && !calibrating ? startWhy : null) ?? null
  const cal = g?.calibration
  const shownWhy = running || calibrating ? null : reason ?? calWhy
  const fix = shownWhy === t('deepsky.guiding.why_optics') ? 'optics' : shownWhy === t('deepsky.guiding.why_not_tracking') ? 'tracking' : null
  const noStar = running || calibrating ? null : [...(status.notices ?? [])].reverse().find((n) => n.key === 'notice.guide.no_star' && !n.acked)?.id ?? null
  const ra = arcsec(g?.rms_ra_px, scale)
  const dec = arcsec(g?.rms_dec_px, scale)
  const ditherLines = (
    <>
      {g?.dither && g.dither.count > 0 && <p className="hint-text" data-testid="ds-guide-dither">{g.dither.settling ? t('deepsky.guiding.dither_settling', { count: g.dither.count }) : t('deepsky.guiding.dither_line', { count: g.dither.count, late: g.dither.not_settled })}</p>}
      {g?.dither && g.dither.count > 0 && g.dither.mode && <p className="hint-text" data-testid="ds-guide-dither-pattern">{t('deepsky.guiding.dither_pattern_line', { pattern: t(`seq.pattern.${g.dither.mode}`), arcsec: g.dither.arcsec ?? '–' })}</p>}
    </>
  )
  const facts = (
    <>
      <Picture status={status} g={g} />
      <dl className="ds-facts">
        <dt>{t('deepsky.guiding.following')}</dt>
        <dd data-testid="ds-guide-stars">{g && running ? t('deepsky.guiding.following_value', { tracked: g.tracked, stars: g.stars }) : cam.stars != null ? t('deepsky.guiding.stars', { count: cam.stars }) : t('deepsky.guiding.stars_none')}</dd>
        <dt>{t('deepsky.guiding.calibration')}</dt>
        <dd data-testid="ds-guide-cal">{cal ? (cal.side ? t('deepsky.guiding.cal_side', { side: t(`deepsky.guiding.side_${cal.side}`), when: calWhen(cal.at_unix) }) : t('deepsky.guiding.cal_done', { when: calWhen(cal.at_unix) })) : t('deepsky.guiding.cal_none')}</dd>
      </dl>
      <p className="hint-text">{scale != null ? t('deepsky.guiding.line', { name: cam.name, exposure: cam.exposure_s, scale: scale.toFixed(2) }) : t('deepsky.guiding.line_no_scale', { name: cam.name, exposure: cam.exposure_s })}</p>
      {cal?.restored && <p className="hint-text">{cal.turned_over ? t('deepsky.guiding.cal_turned') : t('deepsky.guiding.cal_restored')}</p>}
      {!monitor && ditherLines}
    </>
  )
  const startStop = running || calibrating
    ? <button type="button" className="rescue stop" data-testid="ds-guide-stop" disabled={act.busy} onClick={() => void act.run(() => api('POST', '/guide/stop'))}>{t('deepsky.guiding.stop')}</button>
    : <button type="button" data-testid="ds-guide-start" disabled={!!startWhy || act.busy} aria-describedby={startWhy ? whyId : undefined} onClick={() => void act.run(() => api('POST', '/guide/start', {}))}>{t('deepsky.guiding.start')}</button>
  const calibrate = <button type="button" data-testid="ds-guide-calibrate" disabled={!!calWhy || act.busy} aria-describedby={calWhy ? whyId : undefined} onClick={() => void act.run(() => api('POST', '/guide/calibrate', {}))}>{cal ? t('deepsky.guiding.calibrate_again') : t('deepsky.guiding.calibrate')}</button>
  const amountField = (
    <label>{t('deepsky.guiding.dither_amount')}
      <NumInput  inputMode="decimal" min={1} max={60} step={1} value={amount} onValue={setAmount} data-testid="ds-guide-amount" />
    </label>
  )
  const ditherNow = <button type="button" data-testid="ds-guide-dither-now" disabled={!!ditherWhy || !amountOk || act.busy} aria-describedby={ditherWhy ? `${whyId}-d` : undefined} onClick={() => void act.run(() => api('POST', '/guide/dither', { arcsec: amountN }))}>{t('deepsky.guiding.dither_now')}</button>
  const why = (reason ?? calWhy) && !running ? <p className="gate-why hint-text" id={whyId} data-why="" data-testid="ds-guide-why">{reason ?? calWhy}</p> : null
  const fixes = c.phone ? null : <Fix status={status} why={fix} noStar={noStar} />
  const ditherReason = ditherWhy ? <p className="gate-why hint-text" id={`${whyId}-d`} data-why="" data-testid="ds-guide-dither-why">{ditherWhy}</p> : null
  const rmsText = g?.rms_arcsec != null ? t('deepsky.guiding.rms_value', { total: g.rms_arcsec.toFixed(2), ra: ra ?? '–', dec: dec ?? '–' }) : g?.rms_px != null ? t('deepsky.guiding.rms_px', { total: g.rms_px.toFixed(2) }) : t('deepsky.guiding.rms_none')
  const lost = state === 'lost' ? <p className="hint-text" role="status" data-testid="ds-guide-lost">{t('deepsky.guiding.lost_line')}</p> : null
  const stateLine = (
    <p className="ds-guide-state">
      <Badge tone={tone(state) === 'ok' ? 'ok' : tone(state) === 'off' ? 'plain' : 'warn'} data-testid="ds-guide-state" data-state={state}>{t(`deepsky.guiding.state_${state}`)}</Badge>
      {calibrating && g?.calibrating && <span className="hint-text" role="status"> {t('deepsky.guiding.cal_progress', { steps: g.calibrating.steps })}</span>}
    </p>
  )
  // the Monitor's card as drawn (visual/07-monitor): the graph, the bullseye, the one big number and two buttons; the rest is behind More
  if (monitor) {
    const snr = [...samples].reverse().find((x) => x.snr != null)?.snr
    return (
      <div className="ds-guiding mon-guide" data-testid="ds-guiding">
        {calibrating && g?.calibrating && <p className="hint-text" role="status">{t('deepsky.guiding.cal_progress', { steps: g.calibrating.steps })}</p>}
        <GuidePlot samples={samples} />
        <div className="mon-meter">
          <Bullseye samples={samples} />
          <div>
            <p className="mon-big" data-testid="ds-guide-rms">{g?.rms_arcsec != null ? <><b>{t('deepsky.mon.arcsec', { value: g.rms_arcsec.toFixed(2) })}</b><span>{t('deepsky.guiding.rms')}</span></> : <span>{rmsText}</span>}</p>
            {g?.rms_arcsec != null && <p className="hint-text">{t('deepsky.mon.guide_line', { ra: ra ?? '–', dec: dec ?? '–', exposure: cam.exposure_s, snr: snr != null ? String(Math.round(snr)) : '–' })}</p>}
            <p className="mon-legend" aria-hidden="true"><span className="k-ra">{t('deepsky.mon.legend_ra')}</span><span className="k-dec">{t('deepsky.mon.legend_dec')}</span></p>
          </div>
        </div>
        {lost}
        {calAdvice(status) && <CalAdviceLine a={calAdvice(status)!} />}
        <div className="mon-two">{startStop}{running ? ditherNow : calibrate}</div>
        {why}
        {fixes}
        {running && ditherReason}
        {ditherLines}
        <details className="mon-more" data-testid="ds-guide-more"><summary>{t('deepsky.mon.more')}</summary>
          {facts}
          {running && calibrate}
          <div className="ds-guide-dither">{amountField}{!running && ditherNow}</div>
          {!running && ditherReason}
          {log && <button type="button" className="quiet ds-guide-log" data-testid="ds-guide-log" onClick={() => openGuideLog({ kind: 'live' })}>{t('deepsky.guiding.analyse')}</button>}
        </details>
        <ErrorLine error={act.err} />
      </div>
    )
  }
  return (
    <div className="ds-guiding" data-testid="ds-guiding">
      {stateLine}
      <dl className="ds-facts" data-testid="ds-guide-rms"><dt>{t('deepsky.guiding.rms')}</dt><dd>{rmsText}</dd></dl>
      {facts}
      {lost}
      {!c.phone && (
        <>
          <div className="ds-guide-buttons">{startStop}{calibrate}</div>
          {why}
          {fixes}
          <div className="ds-guide-dither">{amountField}{ditherNow}</div>
          {ditherReason}
          {log && <button type="button" className="quiet ds-guide-log" data-testid="ds-guide-log" onClick={() => openGuideLog({ kind: 'live' })}>{t('deepsky.guiding.analyse')}</button>}
          <ErrorLine error={act.err} />
        </>
      )}
    </div>
  )
}

export const guiding: Partial<PanelSpec> = {
  data: { status: ['guide_camera.*', 'guide.*', 'guiding.state', 'mount.*'] },
  // the Assistant opens as a sheet over Monitor; without a guide camera there is nothing to measure
  menu: (c) => (c.phone || !c.status?.guide_camera ? [] : [{ id: 'assistant', label: t('deepsky.ga.menu'), go: openAssistant }]),
  actions: [
    { id: 'start', route: 'POST /api/guide/start', tag: 'moves', confirm: 'none' },
    { id: 'stop', route: 'POST /api/guide/stop', tag: 'session', confirm: 'none' },
    { id: 'calibrate', route: 'POST /api/guide/calibrate', tag: 'moves', confirm: 'none' },
    { id: 'dither', route: 'POST /api/guide/dither', tag: 'moves', confirm: 'none' },
    { id: 'assistant_start', route: 'POST /api/guide/assistant', tag: 'moves', confirm: 'none' },
    { id: 'assistant_stop', route: 'POST /api/guide/assistant/stop', tag: 'session', confirm: 'none' },
  ],
  // the header's badge, as drawn: the guider's state in one word
  summary: (c) => {
    if (!c.status?.guide_camera) return { text: { key: 'deepsky.guiding.state_idle' }, tone: 'off' }
    const s = c.status.guide?.state ?? 'idle'
    if (c.status.guide?.assistant) return { text: { key: 'deepsky.ga.summary' }, tone: 'info' }
    return { text: { key: `deepsky.guiding.state_${s}` }, tone: s === 'guiding' ? 'ok' : s === 'lost' || s === 'waiting_camera' ? 'warn' : s === 'idle' ? 'off' : 'info' }
  },
  render: (c) => <GuidingBody c={c} />,
}
