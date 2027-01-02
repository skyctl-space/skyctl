// The Guide camera in the Inspector, picture first (visual/11-equipment-sct-oag): the guide picture, what it guides through, the scale, the graph of the last
// 10 minutes with the RMS big, the settings behind Advanced. The same routes and gates as the Guiding card.
import { useState } from 'react'
import { api, type Status } from '../../api'
import { Disclosure, ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { Icon } from '../../shell/icons'
import type { PanelCtx } from '../../shell/types'
import { whyNot } from '../guiding'
import { GuidePlot, useGuideSamples } from '../monitor/GuideGraph'
import { openAssistant } from '../guiding/assistantStore'
import { CalAdviceBox, calAdvice } from '../guiding/CalAdvice'
import { formatTime } from '../../timeofday'
import { GuideConnect, GuidePicture, GuideSettings } from './GuideCamera'
import { GuideAdvancedCorrections, GuideCorrections, useGuideCorrections } from './GuideCorrections'

const RUNNING = ['calibrating', 'selecting', 'guiding', 'lost', 'waiting_camera']

const when = (at: number | null) => (at ? formatTime(new Date(at * 1000)) : '')
/** How far the two axes are from square, degrees (0 for a perfect pair; the camera may be mirrored, so the sense is not asked). */
const offSquare = (raDeg: number, decDeg: number) => Math.round(Math.abs(Math.abs(((decDeg - raDeg + 540) % 360) - 180) - 90))

/** The calibration in use: when and for which side, the rates and steps, the angle; and PHD2's advice about it (M2), with the way to act on it. */
function CalibrationBlock({ status }: { status: Status }) {
  const c = status.guide!.calibration!
  const a = calAdvice(status)
  const calWhy = whyNot(status, status.guide, false)
  return (
    <>
      <dl className="ds-facts eq-kv" data-testid="eq-guide-cal">
        <dt>{t('deepsky.guiding.calibration')}</dt>
        <dd>{c.side ? t('deepsky.guiding.cal_side', { side: t(`deepsky.guiding.side_${c.side}`), when: when(c.at_unix) }) : t('deepsky.guiding.cal_done', { when: when(c.at_unix) })}</dd>
        <dt>{t('deepsky.insp.cal_ra')}</dt>
        <dd>{c.ra_steps != null ? t('deepsky.insp.cal_rate_steps', { rate: c.ra_rate_px_s.toFixed(1), steps: c.ra_steps }) : t('deepsky.insp.cal_rate', { rate: c.ra_rate_px_s.toFixed(1) })}</dd>
        <dt>{t('deepsky.insp.cal_dec')}</dt>
        <dd>{c.dec_steps != null ? t('deepsky.insp.cal_rate_steps', { rate: c.dec_rate_px_s.toFixed(1), steps: c.dec_steps }) : t('deepsky.insp.cal_rate', { rate: c.dec_rate_px_s.toFixed(1) })}</dd>
        <dt>{t('deepsky.insp.cal_angle')}</dt>
        <dd>{t('deepsky.insp.cal_angle_line', { ra: Math.round(c.ra_angle_deg), off: offSquare(c.ra_angle_deg, c.dec_angle_deg) })}</dd>
      </dl>
      {a && <CalAdviceBox status={status} a={a} calWhy={calWhy} />}
    </>
  )
}

function Connected({ status }: { status: Status }) {
  const cam = status.guide_camera!
  const g = status.guide
  const act = useAction()
  const corr = useGuideCorrections(status)
  const samples = useGuideSamples(true)
  const scale = cam.scale_arcsec_px
  // optics that are not entered yet are the next thing to do, so the fold is open then; once the person is in it, it stays as they left it
  const [chosen, setChosen] = useState<boolean | null>(null)
  const advanced = chosen ?? scale == null
  const running = RUNNING.includes(g?.state ?? 'idle')
  const startWhy = running ? null : whyNot(status, g, true)
  const oag = !!cam.focal_from_setup
  const through = oag ? t('deepsky.insp.through_oag') : t('deepsky.insp.through_scope')
  const arc = (px: number | null | undefined) => (px != null && scale != null ? (px * scale).toFixed(2) : '–')
  const snr = [...samples].reverse().find((x) => x.snr != null)?.snr
  const marks = g?.marks ?? []
  const summary = [cam.gain != null ? t('deepsky.rig.gain', { n: Math.round(cam.gain) }) : null, t('deepsky.insp.binning', { n: cam.binning }), snr != null ? t('deepsky.insp.snr', { n: Math.round(snr) }) : null].filter(Boolean).join(', ')
  return (
    <>
      <div className="eq-who"><Icon name="monitor" size={18} /><div><b>{cam.name}</b><span>{cam.pixel_um != null ? t('deepsky.insp.through_pixel', { through, pixel: cam.pixel_um }) : through}</span></div></div>
      <div className="ds-guide-frame eq-guide-frame">
        <GuidePicture g={cam} />
        {cam.width != null && cam.height != null && marks.length > 0 && (
          <svg className="ds-guide-marks" data-testid="ds-guide-marks" viewBox={`0 0 ${cam.width} ${cam.height}`} preserveAspectRatio="none" aria-hidden="true">
            {marks.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={Math.max(6, cam.width! / 60)} />)}
          </svg>
        )}
      </div>
      <dl className="ds-facts eq-kv">
        <dt>{t('deepsky.insp.focal')}</dt>
        <dd data-testid="eq-guide-focal">{cam.focal_mm != null ? t('deepsky.insp.mm', { focal: Math.round(cam.focal_mm) }) : t('deepsky.devices.unknown')}</dd>
        <dt>{t('deepsky.devices.scale')}</dt>
        <dd data-testid="ds-guide-scale">{scale != null ? t('deepsky.insp.scale_exposure', { scale: scale.toFixed(2), exposure: cam.exposure_s }) : t('deepsky.devices.guide_scale_unset')}</dd>
        {oag && status.filter_wheel && <><dt>{t('deepsky.insp.prism')}</dt><dd>{t('deepsky.insp.prism_line')}</dd></>}
      </dl>
      <figure className="eq-graph">
        <GuidePlot samples={samples} />
        <figcaption>{t('deepsky.insp.graph_range')}</figcaption>
      </figure>
      <p className="mon-big" data-testid="eq-guide-rms">{g?.rms_arcsec != null
        ? <><b>{t('deepsky.mon.arcsec', { value: g.rms_arcsec.toFixed(2) })}</b><span>{t('deepsky.insp.rms_line', { ra: arc(g.rms_ra_px), dec: arc(g.rms_dec_px) })}</span></>
        : <span>{g?.rms_px != null ? t('deepsky.guiding.rms_px', { total: g.rms_px.toFixed(2) }) : t('deepsky.guiding.rms_none')}</span>}</p>
      {oag && <p className="hint-text" data-testid="ds-guide-oag">{cam.focal_mm != null ? t('deepsky.devices.guide_oag_focal', { focal: Math.round(cam.focal_mm) }) : t('deepsky.devices.guide_oag_no_focal')}</p>}
      {g?.calibration && <CalibrationBlock status={status} />}
      <GuideCorrections status={status} c={corr} />
      <Disclosure title={t('deepsky.equipment.advanced')} summary={summary} open={advanced} onToggle={(o) => { if (o !== advanced) setChosen(o) }}>
        <div onFocusCapture={() => setChosen(true)}><GuideSettings g={cam} mainFocal={status.optics?.effective_focal_mm ?? null} /><GuideAdvancedCorrections c={corr} status={status} /></div>
      </Disclosure>
      <div className="eq-actions">
        <button type="button" data-testid="eq-assistant" onClick={openAssistant}>{t('deepsky.ga.button')}</button>
        {running
          ? <button type="button" className="rescue stop" data-testid="eq-guide-stop" disabled={act.busy} onClick={() => void act.run(() => api('POST', '/guide/stop'))}>{t('deepsky.guiding.stop')}</button>
          : <button type="button" data-testid="eq-guide-start" disabled={!!startWhy || act.busy} aria-describedby={startWhy ? 'eq-guide-why' : undefined} onClick={() => void act.run(() => api('POST', '/guide/start', {}))}>{t('deepsky.guiding.start')}</button>}
        <button type="button" className="quiet" onClick={() => { void act.run(() => api('POST', '/guide-camera/disconnect')) }}>{t('deepsky.devices.disconnect')}</button>
      </div>
      {startWhy && <p className="gate-why hint-text" id="eq-guide-why" data-why="">{startWhy}</p>}
      <ErrorLine error={act.err} />
    </>
  )
}

export function GuideInspector({ c }: { c: PanelCtx }) {
  const status = c.status!
  const cam = status.guide_camera
  return (
    <section className="ds-device eq-guide" aria-label={t('deepsky.devices.guide_camera')} data-device="guide_camera">
      {cam ? <Connected key={cam.id} status={status} /> : <><p className="ds-device-state">{t('deepsky.devices.not_connected')}</p><GuideConnect /></>}
    </section>
  )
}
