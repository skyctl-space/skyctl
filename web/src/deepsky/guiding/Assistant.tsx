// The Guiding Assistant (docs/project/deep-sky/guiding-assistant, page 05): a task sheet of four steps beside the guide camera's live picture, over Monitor.
// Measure and Apply move nothing; the backlash test moves in Dec, said before it does. Opening it during a run pauses the run after the frame being
// taken; the person resumes. Close ends a run in progress; the box ends it by itself after its time in any case.
import { useEffect, useState } from 'react'
import { api, type AssistDoc, type AssistResult, type DecModeWord, type GuideSettingsDoc, type Status } from '../../api'
import { ErrorLine, Switch, ToneIcon, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { GuidePicture } from '../devices/GuideCamera'
import { activeRun } from '../plan/run'
import { closeAssistant, takePause } from './assistantStore'
import { BacklashPlot, Dots, DriftPlot, PolePicture } from './assistantPlots'
import './assistant.css'

type Step = 0 | 1 | 2 | 3
const LENGTHS = [2, 3, 5, 10]
const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
const num = (v: number, places = 2) => v.toFixed(places)

/** The run's state as the Assistant needs it: the frame being taken is over once a plan run holds, and no capture runs. */
function framesGoing(status: Status): boolean {
  const run = activeRun(status)
  return (!!run && run.state !== 'paused') || status.capture.state !== 'idle'
}

/** Why Start measuring cannot be used now; the box is the authority and answers a refusal in its own words. */
function whyNot(status: Status): string | null {
  const g = status.guide
  if (!status.guide_camera) return t('deepsky.guiding.no_camera')
  if (!g || (g.state !== 'guiding' && g.state !== 'lost')) return t('deepsky.ga.why_not_guiding')
  if (g.state === 'lost') return t('deepsky.ga.why_star_lost')
  if (activeRun(status) && activeRun(status)!.state !== 'paused') return t('deepsky.ga.why_frame')
  if (status.capture.state !== 'idle') return t('deepsky.ga.why_capture')
  return null
}

function useAssistant(): [AssistDoc | null, () => void] {
  const [doc, setDoc] = useState<AssistDoc | null>(null)
  const [again, setAgain] = useState(0)
  useEffect(() => {
    let live = true
    let timer: ReturnType<typeof setTimeout>
    const tick = async () => {
      try {
        const r = await api<AssistDoc>('GET', '/guide/assistant')
        if (live) setDoc(r)
      } catch { /* the next tick */ }
      if (live) timer = setTimeout(tick, 1000)
    }
    void tick()
    return () => { live = false; clearTimeout(timer) }
  }, [again])
  return [doc, () => setAgain((n) => n + 1)]
}

function Check({ ok, title, line }: { ok: boolean; title: string; line: string }) {
  return (
    <div className="ga-check" data-ok={ok ? '' : undefined}>
      <ToneIcon tone={ok ? 'ok' : 'warn'} size={14} />
      <b>{title}</b>
      <small>{line}</small>
    </div>
  )
}

function Before({ status, minutes, setMinutes, backlash, setBacklash }: { status: Status; minutes: number; setMinutes: (m: number) => void; backlash: boolean; setBacklash: (v: boolean) => void }) {
  const g = status.guide
  const cam = status.guide_camera
  const guiding = g?.state === 'guiding'
  const dec = status.mount?.pointing?.dec_deg
  const far = dec != null && Math.abs(dec) > 20
  const run = activeRun(status)
  return (
    <>
      <Check ok={guiding} title={t(guiding ? 'deepsky.ga.check_guiding' : 'deepsky.ga.check_guiding_not')}
        line={cam ? t('deepsky.ga.check_guiding_line', { name: cam.name, exposure: cam.exposure_s }) : t('deepsky.guiding.no_camera')} />
      {far && <Check ok={false} title={t('deepsky.ga.check_equator')} line={t('deepsky.ga.check_equator_line', { dec: `${dec > 0 ? '+' : ''}${Math.round(dec)}` })} />}
      <Check ok={!framesGoing(status)} title={t(framesGoing(status) ? 'deepsky.ga.check_frame_wait' : 'deepsky.ga.check_frame')}
        line={t(run ? (run.state === 'paused' ? 'deepsky.ga.check_frame_paused' : 'deepsky.ga.check_frame_pausing') : 'deepsky.ga.check_frame_none')} />
      <Check ok={false} title={t('deepsky.ga.check_mount')} line={t('deepsky.ga.check_mount_line')} />
      <div className="ga-field" role="group" aria-label={t('deepsky.ga.how_long')}>
        <span>{t('deepsky.ga.how_long')}</span>
        <div className="seg">{LENGTHS.map((m) => <button key={m} type="button" className={minutes === m ? 'on' : ''} aria-pressed={minutes === m} data-testid={`ga-len-${m}`} onClick={() => setMinutes(m)}>{t('deepsky.ga.minutes', { n: m })}</button>)}</div>
      </div>
      <p className="hint-text">{t('deepsky.ga.long_note')}</p>
      <Switch checked={backlash} onChange={setBacklash} label={t('deepsky.ga.then_backlash')} />
      <p className="ga-moves"><ToneIcon tone="warn" size={12} /> {t('deepsky.ga.moves_measure')}</p>
      {backlash && <p className="ga-moves"><ToneIcon tone="warn" size={12} /> {t('deepsky.ga.moves_backlash')}</p>}
    </>
  )
}

function Measure({ doc }: { doc: AssistDoc }) {
  const live = doc.live!
  const n = live.numbers
  return (
    <>
      <p className="ga-big" data-testid="ga-elapsed"><b>{mmss(live.elapsed_s)}</b><span>{t('deepsky.ga.of_total', { total: mmss(live.seconds) })}</span></p>
      <DriftPlot samples={live.samples} seconds={live.seconds} drift={n?.dec_drift_arcsec_min ?? null} />
      <p className="ga-legend" aria-hidden="true"><span className="k-ra">{t('deepsky.mon.legend_ra')}</span><span className="k-dec">{t('deepsky.mon.legend_dec')}</span><span>{t('deepsky.ga.legend_trend')}</span></p>
      <div className="ga-meter">
        <div className="ga-bull"><Dots dots={live.samples.map((s) => [s[1], s[2]])} size={150} /></div>
        <dl className="ds-facts">
          <dt>{t('deepsky.ga.seeing')}</dt><dd data-testid="ga-seeing">{n ? t('deepsky.ga.seeing_axes', { ra: num(n.hf_ra_arcsec), dec: num(n.hf_dec_arcsec) }) : '–'}</dd>
          <dt>{t('deepsky.ga.dec_drift')}</dt><dd>{n ? t('deepsky.ga.per_minute', { v: num(Math.abs(n.dec_drift_arcsec_min), 1) }) : '–'}</dd>
          <dt>{t('deepsky.ga.ra_peak')}</dt><dd>{n ? t('deepsky.ga.arcsec', { v: num(n.ra_peak_arcsec, 1) }) : '–'}</dd>
          <dt>{t('deepsky.ga.polar')}</dt><dd>{n?.polar_arcmin != null ? t('deepsky.ga.polar_so_far', { v: num(n.polar_arcmin, 0) }) : '–'}</dd>
        </dl>
      </div>
      <p className="hint-text">{t('deepsky.ga.dots_note')}</p>
    </>
  )
}

function Backlash({ doc }: { doc: AssistDoc }) {
  const live = doc.live!
  const leg = live.leg ?? 'start'
  return (
    <>
      <p className="ga-big" data-testid="ga-leg">
        <b>{leg === 'north' || leg === 'south' ? t(`deepsky.ga.now_${leg}`, { step: live.step ?? 0, steps: live.steps ?? 0 }) : t(`deepsky.ga.now_${leg}`)}</b>
        {leg !== 'return' && <span>{t('deepsky.ga.then_back')}</span>}
      </p>
      <BacklashPlot trace={live.trace ?? []} />
      <p className="ga-legend" aria-hidden="true"><span className="k-dec">{t('deepsky.ga.legend_star')}</span><span>{t('deepsky.ga.legend_ideal')}</span></p>
      <p className="hint-text">{t('deepsky.ga.backlash_note')}</p>
      <p className="ga-moves"><ToneIcon tone="warn" size={12} /> {t('deepsky.ga.moving_now')}</p>
    </>
  )
}

const modeLabel = (m: DecModeWord) => t(`deepsky.corr.mode_${m}`)
const compensation = (ms: number) => (ms > 0 ? t('deepsky.corr.ms', { ms: Math.round(ms) }) : t('deepsky.corr.off'))

const NOT_AUTO = { ra: false, dec: false }

interface Row { id: string; label: string; now: string; next: string; differs: boolean; note?: string; patch: Record<string, unknown> }

function rowsOf(r: AssistResult, s: GuideSettingsDoc): Row[] {
  const rec = r.recommended
  const px = (v: number) => t('deepsky.ga.px', { v: num(v) })
  const oneWay = rec.dec_mode === 'north_only' || rec.dec_mode === 'south_only'
  const own = (a: boolean, v: number) => (a ? t('deepsky.ga.px_auto', { v: num(v) }) : px(v))
  const axis = (id: 'ra' | 'dec', label: string): Row => {
    const auto = (rec.min_move_auto ?? NOT_AUTO)[id]
    return {
      id, label, now: own(s.min_move_auto[id], s.min_move_px[id]), next: own(auto, rec.min_move_px[id]),
      // a recommendation that is the smart default is already in force on an axis that is on Auto, whatever the number's last digits
      differs: auto ? !s.min_move_auto[id] : s.min_move_auto[id] || Math.abs(s.min_move_px[id] - rec.min_move_px[id]) > 0.004,
      patch: auto ? { min_move_auto: { [id]: true } } : { min_move_px: { [id]: rec.min_move_px[id] } },
    }
  }
  return [
    axis('ra', t('deepsky.corr.min_move_ra')),
    axis('dec', t('deepsky.corr.min_move_dec')),
    { id: 'mode', label: t('deepsky.corr.dec_guiding'), now: modeLabel(s.dec_mode), next: modeLabel(rec.dec_mode), differs: s.dec_mode !== rec.dec_mode, patch: { dec_mode: rec.dec_mode } },
    { id: 'lash', label: t('deepsky.corr.backlash'), now: compensation(s.backlash_ms), next: compensation(rec.backlash_ms), differs: Math.abs(s.backlash_ms - rec.backlash_ms) >= 1, note: oneWay ? t('deepsky.ga.not_needed_one_way') : undefined, patch: { backlash_ms: rec.backlash_ms } },
  ]
}

const patchAll = (r: AssistResult) => {
  const rec = r.recommended
  const recAuto = rec.min_move_auto ?? NOT_AUTO
  const own = (id: 'ra' | 'dec') => (recAuto[id] ? {} : { [id]: rec.min_move_px[id] })
  return { min_move_px: { ...own('ra'), ...own('dec') }, min_move_auto: { ra: recAuto.ra, dec: recAuto.dec }, dec_mode: rec.dec_mode, backlash_ms: rec.backlash_ms }
}

function Card({ picture, title, value, children }: { picture: React.ReactNode; title: string; value: string; children: React.ReactNode }) {
  return (
    <div className="ga-res">
      <div className="ga-pv">{picture}</div>
      <div><h4>{title} <b>{value}</b></h4><p>{children}</p></div>
    </div>
  )
}

function Results({ r, settings, apply, busy }: { r: AssistResult; settings: GuideSettingsDoc | null; apply: (patch: Record<string, unknown>) => void; busy: boolean }) {
  const b = r.backlash
  const rec = r.recommended
  const oneWay = rec.dec_mode === 'north_only' || rec.dec_mode === 'south_only'
  const lashText = !b ? t(`deepsky.ga.lash_${r.backlash_note ?? 'not_asked'}`)
    : oneWay ? t(rec.dec_mode === 'north_only' ? 'deepsky.ga.lash_north' : 'deepsky.ga.lash_south')
    : rec.backlash_ms > 0 ? t('deepsky.ga.lash_compensate') : t('deepsky.ga.lash_small')
  return (
    <>
      <Card picture={<Dots dots={r.dots} size={74} ring={rec.min_move_px.ra * r.scale_arcsec_px} />} title={t('deepsky.ga.seeing_short')} value={t('deepsky.ga.arcsec', { v: num(r.seeing_arcsec) })}>
        {t('deepsky.ga.seeing_text', { px: num(rec.min_move_px.ra) })}
      </Card>
      <Card picture={<PolePicture arcmin={r.polar_arcmin} />} title={t('deepsky.ga.drift_short')} value={t('deepsky.ga.per_minute_dec', { v: num(Math.abs(r.dec_drift_arcsec_min), 1) })}>
        {r.polar_arcmin != null ? t('deepsky.ga.drift_text', { polar: num(r.polar_arcmin, 0), peak: num(r.ra_peak_arcsec, 1) }) : t('deepsky.ga.drift_text_no_polar', { peak: num(r.ra_peak_arcsec, 1) })}
      </Card>
      <Card picture={<BacklashPlot trace={r.trace} small />} title={t('deepsky.ga.backlash_short')}
        value={b ? (b.at_least ? t('deepsky.ga.at_least', { s: num(b.ms / 1000, 1) }) : t('deepsky.ga.seconds', { s: num(b.ms / 1000, 1) })) : '–'}>
        {lashText}
      </Card>
      {settings && (
        <table className="ga-table" data-testid="ga-table">
          <thead><tr><th /><th>{t('deepsky.ga.now')}</th><th>{t('deepsky.ga.recommended')}</th><th /></tr></thead>
          <tbody>{rowsOf(r, settings).map((row) => (
            <tr key={row.id} data-row={row.id}>
              <td>{row.label}</td><td>{row.now}</td><td className={row.differs ? 'to' : ''}>{row.next}</td>
              <td>{row.differs ? <button type="button" disabled={busy} aria-label={t('deepsky.ga.apply_row', { what: row.label })} data-testid={`ga-apply-${row.id}`} onClick={() => apply(row.patch)}>{t('deepsky.ga.apply')}</button> : <span className="hint-text">{row.note ?? t('deepsky.ga.as_set')}</span>}</td>
            </tr>
          ))}</tbody>
        </table>
      )}
      <p className="hint-text">{t('deepsky.ga.saved_note')}</p>
    </>
  )
}

export function GuidingAssistant({ status }: { status: Status }) {
  const [doc, reload] = useAssistant()
  const [settings, setSettings] = useState<GuideSettingsDoc | null>(null)
  const [minutes, setMinutes] = useState(3)
  const [backlash, setBacklash] = useState(true)
  // a new measurement is being set up although an earlier result could be shown
  const [fresh, setFresh] = useState(true)
  const act = useAction()
  const run = activeRun(status)
  const running = !!status.guide?.assistant
  const phase = doc?.state
  const loadSettings = () => void api<GuideSettingsDoc>('GET', '/guide/settings').then(setSettings).catch(() => { /* the table stays away */ })
  useEffect(loadSettings, [phase, status.guide_camera?.id])
  // opening the sheet during a run pauses it at the end of the frame being taken (once; the person resumes). Nothing to pause for while there is no guider to measure.
  const guiding = status.guide?.state === 'guiding' || status.guide?.state === 'lost'
  useEffect(() => {
    // taken whether or not a run goes: a run that starts while the sheet is open is not paused by it
    if (!guiding || !takePause() || !run || run.state === 'paused' || run.pending === 'pause' || run.state === 'finishing') return
    void act.run(() => api('POST', '/run/active/pause'))
  }, [guiding, run?.state]) // eslint-disable-line react-hooks/exhaustive-deps
  // a run that goes: show it
  useEffect(() => { if (running) setFresh(false) }, [running])
  // closing while it runs ends it, and the guider corrects again. Looking at another workspace does not: the status bar says what goes on, the run bar has
  // Stop motion, and the box ends it after its time in any case (a closed page changes nothing)
  const close = () => { if (running) void api('POST', '/guide/assistant/stop').catch(() => { /* it ends by itself after its time */ }); closeAssistant() }

  const live = doc?.live
  const result = doc?.results[0]
  const step: Step = phase === 'measuring' && live ? 1 : phase === 'backlash' && live ? 2 : !fresh && phase === 'done' && result ? 3 : 0
  const why = step === 0 ? whyNot(status) : null
  const start = () => void act.run(async () => { await api('POST', '/guide/assistant', { seconds: minutes * 60, backlash }); setFresh(false); reload() })
  const stop = () => void act.run(async () => { await api('POST', '/guide/assistant/stop'); reload() })
  const apply = (patch: Record<string, unknown>) => void act.run(async () => { setSettings(await api<GuideSettingsDoc>('PUT', '/guide/settings', patch)) })
  const names = ['before', 'measure', 'backlash', 'results'] as const
  const badge = ([['', 'before'], ['info', 'measuring'], ['info', 'moving'], ['ok', 'done']] as const)[step]
  const cam = status.guide_camera
  const marks = status.guide?.marks ?? []
  const failed = !fresh && phase === 'failed'
  const differs = !!result && !!settings && rowsOf(result, settings).some((r) => r.differs)
  return (
    <div className="ga" data-testid="ga" role="dialog" aria-label={t('deepsky.ga.title')}>
      <section className="pf ga-live">
        <header className="pf-head"><h2>{t('deepsky.p_live_view')}</h2></header>
        <div className="ga-picture">
          {cam ? (
            <>
              <GuidePicture g={cam} />
              {cam.width != null && cam.height != null && marks.length > 0 && (
                <svg className="ds-guide-marks" viewBox={`0 0 ${cam.width} ${cam.height}`} preserveAspectRatio="xMidYMid meet" aria-hidden="true">{marks.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={Math.max(6, cam.width! / 60)} />)}</svg>
              )}
              <div className="ga-chips top"><span className="lv-chip">{t('deepsky.ga.chip_camera', { name: cam.name, exposure: cam.exposure_s })}</span></div>
              <div className="ga-chips bottom">
                {running ? <span className="lv-chip warn" data-testid="ga-chip">{t('deepsky.ga.chip_off')}</span>
                  : status.guide?.rms_arcsec != null && <span className="lv-chip">{t('deepsky.mon.guide', { rms: num(status.guide.rms_arcsec) })}</span>}
              </div>
            </>
          ) : <p className="hint-text">{t('deepsky.guiding.no_camera')}</p>}
        </div>
      </section>
      <section className="ga-sheet" data-testid="ga-sheet" data-step={step + 1}>
        <header>
          <h3>{t('deepsky.ga.title')}</h3>
          <span className="hint-text">{t('deepsky.ga.step_of', { n: step + 1 })}</span>
          <span className={`badge${badge[0] ? ` ${badge[0]}` : ''}`} data-testid="ga-badge">{t(`deepsky.ga.badge_${badge[1]}`)}</span>
          <button type="button" data-testid="ga-close" onClick={close}>{t('deepsky.close')}</button>
        </header>
        <ol className="ga-steps">{names.map((n, i) => <li key={n} className={i === step ? 'on' : i < step ? 'ok' : ''} aria-current={i === step ? 'step' : undefined}>{t(`deepsky.ga.step_${n}`)}</li>)}</ol>
        <div className="ga-body" data-scrolls="">
          {failed && <p className="gate-why" role="status" data-testid="ga-failed">{t(`deepsky.ga.failed_${doc?.reason ?? 'other'}`)}</p>}
          {step === 0 && <Before status={status} minutes={minutes} setMinutes={setMinutes} backlash={backlash} setBacklash={setBacklash} />}
          {step === 0 && result && fresh && <button type="button" className="quiet" data-testid="ga-last" onClick={() => setFresh(false)} disabled={phase !== 'done'} hidden={phase !== 'done'}>{t('deepsky.ga.last_result')}</button>}
          {step === 1 && <Measure doc={doc!} />}
          {step === 2 && <Backlash doc={doc!} />}
          {step === 3 && <Results r={result!} settings={settings} apply={apply} busy={act.busy} />}
          {why && <p className="gate-why hint-text" id="ga-why" data-why="" data-testid="ga-why">{why}</p>}
          <ErrorLine error={act.err} />
        </div>
        <footer>
          <button type="button" className="rescue stop" data-testid="ga-stop-motion" onClick={() => void act.run(() => api('POST', '/mount/stop'))}>{t('deepsky.stop_motion')}</button>
          <span />
          {step === 0 && <button type="button" className="primary" data-testid="ga-start" disabled={!!why || act.busy} aria-describedby={why ? 'ga-why' : undefined} onClick={start}>{t('deepsky.ga.start')}</button>}
          {step === 1 && <button type="button" data-testid="ga-stop" disabled={act.busy} onClick={stop}>{t('deepsky.ga.stop_measuring')}</button>}
          {step === 2 && <button type="button" data-testid="ga-stop" disabled={act.busy} onClick={stop}>{t('deepsky.ga.stop')}</button>}
          {step === 3 && (
            <>
              <button type="button" data-testid="ga-again" onClick={() => setFresh(true)}>{t('deepsky.ga.again')}</button>
              <button type="button" data-testid="ga-keep" onClick={closeAssistant}>{t('deepsky.ga.keep')}</button>
              <button type="button" className="primary" data-testid="ga-apply-all" disabled={!differs || act.busy} onClick={() => apply(patchAll(result!))}>{t('deepsky.ga.apply_all')}</button>
            </>
          )}
        </footer>
      </section>
    </div>
  )
}
