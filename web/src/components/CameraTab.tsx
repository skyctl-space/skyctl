import { useEffect, useId, useRef, useState } from 'react'
import { Term } from './Term'
import { ProfilePicker } from './Profile'
import { clipping, profileOf } from '../profile'
import { api, CameraInfo, Control, Status } from '../api'
import { ChoiceControl } from './ChoiceControl'
import { Disclosure, ErrorLine, Section, Switch, useAction, useAgainWhileEmpty } from './ui'
import { useSetting } from '../settings'
import { calibrationLine } from './CalibrationModal'
import { darkView } from '../calline'
import { Histogram } from './Histogram'
import { DeviceCard } from './DeviceCard'
import { RoiControl } from './RoiControl'
import { LongExposure } from './LongExposure'
import { RegionApi } from './RegionPanel'
import { ColourControl } from './ColourControl'
import { CoolerPanel } from './CoolerPanel'
import { startWarmup, warmupDefault } from './Warmup'
import { formatTime } from '../timeofday'
import { FilterWheelPanel } from './FilterWheelPanel'
import { RotatorPanel } from './RotatorPanel'
import { FlatCoverPanel } from './FlatCoverPanel'
import { CameraCatalog, useDatasheet } from '../datasheet'
import { regionLabel } from '../region'
import { reconnectingText } from '../startupText'
import { t, rich, controlLabel } from '../i18n'

const fmt = (c: Control, v: number) => {
  if (c.unit !== 'µs') return `${Math.round(v)}${c.unit ? ` ${c.unit}` : ''}`
  return v >= 1e6 ? `${(v / 1e6).toFixed(2)} s` : v >= 1000 ? t('cameratab.value_ms', { value: (v / 1000).toFixed(2) }) : `${Math.round(v)} µs`
}

/** Exposure slider windows: a full-width drag covers only two decades, so fine control is possible. */
const EXP_RANGES = [
  { get label() { return t('cameratab.10_s_1_ms') }, min: 10, max: 1_000 },
  { get label() { return t('cameratab.0_1_10_ms') }, min: 100, max: 10_000 },
  { get label() { return t('cameratab.1_100_ms') }, min: 1_000, max: 100_000 },
  { get label() { return t('cameratab.10_ms_1_s') }, min: 10_000, max: 1_000_000 },
  { label: '0.1 – 10 s', min: 100_000, max: 10_000_000 },
  { label: '1 – 100 s', min: 1_000_000, max: 100_000_000 },
  { get label() { return t('cameratab.full_range') }, min: 0, max: Infinity },
]

/** The window in which the current value sits closest to the middle of the slider. */
function bestRange(v: number): number {
  let best = 0, bestD = Infinity
  EXP_RANGES.slice(0, -1).forEach((r, i) => {
    if (v < r.min || v > r.max) return
    const d = Math.abs(Math.log(v / r.min) / Math.log(r.max / r.min) - 0.5)
    if (d < bestD) { best = i; bestD = d }
  })
  return bestD === Infinity ? EXP_RANGES.length - 1 : best
}

/** The marks under the gain slider. HCG and unity gain at the same gain (the ASI533) are one mark: two labels at one place print over each other. */
function gainMarks(cat: CameraCatalog): { v: number; label: string; title: string }[] {
  const hcg = cat.hcg_gain != null ? { v: cat.hcg_gain, label: t('cameratab.hcg'), title: cat.hcg_note ?? t('cameratab.high_conversion_gain_starts_here') } : null
  const unity = cat.unity_gain != null ? { v: cat.unity_gain, label: t('cameratab.unity'), title: t('cameratab.unity_gain') } : null
  if (hcg && unity && hcg.v === unity.v) return [{ v: hcg.v, label: t('cameratab.hcg_unity'), title: t('cameratab.title_unity_gain_is_at', { title: hcg.title }) }]
  return [hcg, unity].filter((m): m is { v: number; label: string; title: string } => !!m)
}

/** The glossary word behind a control's name: a small i beside the label opens its meaning. */
const TERMS: Record<string, string> = { exposure_us: 'exposure', gain: 'gain', offset: 'offset', high_bit_depth: 'bit-depth' }

/** What a dark or flat run holds while it takes frames: the master would mix two settings. The server refuses them too (409). */
const HELD = ['exposure_us', 'gain', 'offset', 'high_bit_depth']

export function Slider({ c, marks, run: calRun }: { c: Control; marks?: { v: number; label: string; title?: string }[]; run?: 'dark' | 'flat' | 'flat_dark' | null }) {
  const id = useId()
  const held = !!calRun && HELD.includes(c.id)
  const whyId = `${id}-held`
  const why = held ? <div id={whyId} className="gate-why hint-text" role="note">{t('calline.greyed_during_run', { kind: t(calRun === 'flat' ? 'term.flat' : calRun === 'flat_dark' ? 'term.flat_dark' : 'term.dark') })}</div> : null
  const isExp = c.id === 'exposure_us'
  const [range, setRange] = useState(() => (isExp ? bestRange(c.value) : 0))
  const win = isExp ? EXP_RANGES[range] : { min: 0, max: Infinity }
  const lo = Math.max(c.min, win.min), hi = Math.min(c.max, win.max)
  const toPos = (v: number) => (c.log ? Math.log(Math.min(hi, Math.max(v, lo))) : v)
  const fromPos = (p: number) => (c.log ? Math.exp(p) : p)
  const [value, setValue] = useState(c.value)
  const dragging = useRef(false)
  const timer = useRef<number>()
  const { err, run } = useAction()
  const [text, setText] = useState<string | null>(null)
  useEffect(() => { if (!dragging.current) setValue(c.value) }, [c.value])
  useEffect(() => {
    if (isExp && !dragging.current && (c.value < EXP_RANGES[range].min || c.value > EXP_RANGES[range].max) && range !== EXP_RANGES.length - 1) setRange(bestRange(c.value))
  }, [c.value]) // eslint-disable-line react-hooks/exhaustive-deps
  const send = (v: number) => { const x = Math.min(c.max, Math.max(c.min, v)); setValue(x); run(() => api('PUT', '/camera/control', { id: c.id, value: x })) }

  const change = (p: number) => {
    let v = fromPos(p)
    v = c.step >= 1 ? Math.round(v / c.step) * c.step : v
    setValue(v)
    dragging.current = true
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      run(() => api('PUT', '/camera/control', { id: c.id, value: v })).finally(() => { dragging.current = false })
    }, 120)
  }

  if (c.min === 0 && c.max === 1 && c.step === 1) {
    return (
      <>
        <Switch label={controlLabel(c.id, c.label)} checked={value >= 0.5} disabled={held} describedBy={whyId} onChange={(on) => run(() => api('PUT', '/camera/control', { id: c.id, value: on ? 1 : 0 }))} />
        {why}
        <ErrorLine error={err} />
      </>
    )
  }

  const entry = (
    <div className="numwrap">
      <input
        id={`${id}-n`}
        className="num"
        disabled={held}
        aria-describedby={held ? whyId : undefined}
        inputMode="decimal"
        aria-label={`${controlLabel(c.id, c.label)}${c.unit ? t('cameratab.in_unit', { unit: c.unit }) : ''}, type a value`}
        value={text ?? String(Math.round(value))}
        onFocus={(e) => { setText(String(Math.round(value))); e.currentTarget.select() }}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => { const v = parseFloat(text ?? ''); if (!Number.isNaN(v)) send(v); setText(null) }}
        onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur() }}
      />
      {c.unit && <span className="unit" aria-hidden="true">{c.unit}</span>}
    </div>
  )

  return (
    <div className="ctl" data-tour={c.id === 'exposure_us' ? 'exposure' : c.id === 'gain' ? 'gain' : undefined}>
      <div className="ctl-head">
        <span className="ctl-name"><label htmlFor={id}>{controlLabel(c.id, c.label)}</label>{TERMS[c.id] && <Term id={TERMS[c.id]}><></></Term>}</span>
        <output htmlFor={id} className="ctl-val">{fmt(c, value)}</output>
      </div>
      <input id={id} type="range" disabled={held} aria-describedby={held ? whyId : undefined} min={c.log ? Math.log(lo) : c.min} max={c.log ? Math.log(hi) : c.max} step={c.log ? 0.002 : c.step} value={toPos(value)} onChange={(e) => change(parseFloat(e.target.value))} />
      {marks && marks.length > 0 && (
        <div className="marks" aria-hidden="true">
          {marks.map((m) => {
            const f = (toPos(m.v) - (c.log ? Math.log(lo) : c.min)) / ((c.log ? Math.log(hi) : c.max) - (c.log ? Math.log(lo) : c.min))
            return f >= 0 && f <= 1 ? <span key={m.label} title={m.title} style={{ left: t('cameratab.calc_16px_100_32px_f', { f }) }}><i />{m.label}</span> : null
          })}
        </div>
      )}
      {isExp ? (
        <>
          <div className="fine fine5">
            <button type="button" disabled={held} onClick={() => send(value / 2)} aria-label={t('cameratab.halve_exposure')}>½×</button>
            <button type="button" disabled={held} onClick={() => send(value * 0.95)} aria-label={t('cameratab.decrease_exposure_by_5_percent')}>−5%</button>
            {entry}
            <button type="button" disabled={held} onClick={() => send(value * 1.05)} aria-label={t('cameratab.increase_exposure_by_5_percent')}>+5%</button>
            <button type="button" disabled={held} onClick={() => send(value * 2)} aria-label={t('cameratab.double_exposure')}>2×</button>
          </div>
          <details className="range-more">
            <summary>{t('cameratab.slider_range_label', { label: EXP_RANGES[range]?.label })}</summary>
          <div className="range-pick">
            <label htmlFor={`${id}-r`}>{t('cameratab.slider_range')}</label>
            <select id={`${id}-r`} value={range} onChange={(e) => setRange(parseInt(e.target.value))} title={t('cameratab.a_narrower_range_gives_finer')}>
              {EXP_RANGES.map((r, i) => <option key={r.label} value={i}>{r.label}</option>)}
            </select>
          </div>
          </details>
        </>
      ) : (
        <div className="fine fine5">
          <button type="button" disabled={held} onClick={() => send(value - 10)}>−10</button>
          <button type="button" disabled={held} onClick={() => send(value - 1)}>−1</button>
          {entry}
          <button type="button" disabled={held} onClick={() => send(value + 1)}>+1</button>
          <button type="button" disabled={held} onClick={() => send(value + 10)}>+10</button>
        </div>
      )}
      {why}
      <ErrorLine error={err} />
    </div>
  )
}

const PRIMARY = ['exposure_us', 'gain']

/** Step 1: open the camera, then get a good exposure (histogram, no clipping). */
export function CameraTab({ status, region, openOptics, openCalibration }: { status: Status | null; region: RegionApi; /** opens Flats and darks */ openCalibration: () => void; /** opens the Optical setups dialog */ openOptics: () => void }) {
  const [list, setList] = useState<CameraInfo[]>([])
  const [sel, setSel] = useSetting('camera.selected', '')
  const { err, busy, run } = useAction()
  const cam = status?.camera
  const sheet = useDatasheet('camera', status, cam ? `${cam.driver}|${cam.id}` : null)
  const cat: CameraCatalog | null | undefined = sheet.catalog
  const [askClose, setAskClose] = useState(false)
  // what closing the camera would cut short: said before it happens
  const [running, setRunning] = useState<string[]>([])
  const whatRuns = (s: Status | null) => [
    ...(s && s.capture.state !== 'idle' ? [t('cameratab.the_recording_what_is_already')] : []),
    ...(s?.guiding.state === 'calibrating' ? [t('cameratab.the_calibration')] : []),
    ...(s?.guiding.state === 'guiding' ? [t('cameratab.guiding_the_mount_keeps_tracking')] : []),
  ]
  // asked of the server, not of the last picture of its state: the answer must be the truth at the moment of the tap
  // the engine only closes an idle camera: end what runs, wait until it has, then close
  const closeNow = async () => {
    await api('POST', '/guiding/stop').catch(() => {})
    await api('POST', '/capture/stop').catch(() => {})
    for (let i = 0; i < 40; i++) { const s = await api<Status>('GET', '/status'); if (s.capture.state === 'idle') break; await new Promise((r) => setTimeout(r, 250)) }
    await api('POST', '/camera/close')
  }
  // ADR 0099: a camera with its cooler on is not let go without a word: warm it up first, or leave it as it is
  const [coolerAsk, setCoolerAsk] = useState<{ temp: number | null; power: number | null; qhy: boolean; warmable: boolean } | null>(null)
  const askBox = useRef<HTMLDivElement>(null)
  useEffect(() => { if (askClose) askBox.current?.scrollIntoView({ block: 'center' }) }, [askClose])
  const askClosing = () => run(async () => {
    const s = await api<Status>('GET', '/status')
    const list = whatRuns(s)
    const c = s.camera?.cooler
    const cold = c?.available && c.on ? { temp: c.temp_c, power: c.power_pct, qhy: s.camera?.driver === 'qhy', warmable: list.length === 0 && !c.warmup } : null
    setCoolerAsk(cold)
    if (list.length || cold) { setRunning(list); setAskClose(true) } else await api('POST', '/camera/close')
  })

  const refresh = () => run(async () => {
    const l = await api<CameraInfo[]>('GET', '/cameras')
    setList(l)
    if (l.length && !l.some((c) => `${c.driver}|${c.id}` === sel)) setSel(`${l[0].driver}|${l[0].id}`)
  })
  useEffect(() => { refresh() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  // a camera plugged in after the page was opened shows up by itself (the first real night: "no cameras found" until a reload)
  useAgainWhileEmpty(!cam && list.length === 0, () => { void api<CameraInfo[]>('GET', '/cameras').then((l) => { setList(l); if (l.length && !l.some((c) => `${c.driver}|${c.id}` === sel)) setSel(`${l[0].driver}|${l[0].id}`) }).catch(() => {}) })

  // the filter wheel, the rotator and the flat cover connect on their own: they are shown with or without a camera
  const devices = (
    <>
      <Disclosure tour="filter-wheel" title={t('cameratab.filter_wheel')} summary={status?.filter_wheel ? (status.filter_wheel.moving ? t('cameratab.turning') : status.filter_wheel.filter ?? '') : 'none'}>
        <FilterWheelPanel status={status} />
      </Disclosure>
      <Disclosure tour="rotator" title={t('cameratab.rotator')} summary={status?.rotator ? (status.rotator.moving ? t('cameratab.turning') : `${status.rotator.sky_pa_deg.toFixed(0)}°`) : 'none'}>
        <RotatorPanel status={status} />
      </Disclosure>
      <Disclosure tour="flat-cover" title={t('cameratab.flat_cover')} summary={status?.flat_cover ? (status.flat_cover.cap === 'moving' || status.flat_cover.target_open != null ? t('cameratab.moving') : `${status.flat_cover.cap}${status.flat_cover.light_on ? t('cameratab.light_on') : ''}`) : 'none'}>
        <FlatCoverPanel status={status} />
      </Disclosure>
    </>
  )

  if (!cam) {
    return (
      <>
      <h2 className="sr-only">{t('cameratab.what_are_you_imaging')}</h2>
      <ProfilePicker status={status} />
      {status?.camera_closed_cooler_on && (
        <div className="warm-left-cold" role="note" data-testid="left-cold">
          <b>{t('cameratab.no_camera_connected')}</b>
          <p>{t('cameratab.left_cold', { time: formatTime(new Date(status.camera_closed_cooler_on.at_unix_ms)), temp: status.camera_closed_cooler_on.temp_c != null ? status.camera_closed_cooler_on.temp_c.toFixed(1) : '?' })}</p>
        </div>
      )}
      <Section title={t('cameratab.open_the_camera')} error={err}>
        <div className="field">
          <label htmlFor="cam-pick">{t('cameratab.camera')}</label>
          <select id="cam-pick" value={sel} onChange={(e) => setSel(e.target.value)}>
            {list.length === 0 && <option value="">{t('cameratab.no_cameras_found')}</option>}
            {list.map((c) => <option key={c.driver + c.id} value={`${c.driver}|${c.id}`}>{c.name} [{c.driver}]</option>)}
          </select>
        </div>
        <div className="btnrow">
          <button type="button" onClick={refresh}>{t('cameratab.rescan')}</button>
          <button type="button" className="primary grow" disabled={!sel || busy} onClick={() => { const [driver, id] = sel.split('|'); run(() => api('POST', '/camera/open', { driver, id })) }}>{t('cameratab.open_camera')}</button>
        </div>
        {status && reconnectingText(status) && <p className="hint-text">{reconnectingText(status)}</p>}
      </Section>
      {devices}
      </>
    )
  }

  const primary = PRIMARY.map((id) => cam.controls.find((c) => c.id === id)).filter((c): c is Control => !!c)
  const rest = cam.controls.filter((c) => !PRIMARY.includes(c.id))
  return (
    <>
      <h2 className="sr-only">{t('cameratab.what_are_you_imaging')}</h2>
      <Section error={err}>
        {status?.optics?.setup?.active && <button type="button" className="setup-line quiet" aria-label={t('cameratab.optical_setup_in_use_active', { active: status.optics.setup.active })} onClick={openOptics}>{t('cameratab.in_use_active', { active: status.optics.setup.active })}{status.optics.setup.modified ? t('cameratab.modified') : ''}{status.optics.scale_arcsec_per_px ? t('cameratab.scale_arcsec_per_px_px', { scale_arcsec_per_px: status.optics.scale_arcsec_per_px.toFixed(2) }) : ''}</button>}
        {cam.histogram.length > 0 && <div data-tour="histogram"><Histogram bins={cam.histogram} saturated={cam.saturated} rgb={cam.histogram_rgb} saturatedRgb={cam.saturated_rgb} planetClip={profileOf(status) === 'planet' ? clipping(cam, 'planet') : null} /></div>}
        <p className="cam-readout" role="status" data-testid="cam-readout">
          <span>{t('cameratab.readout_fps', { fps: Math.round(cam.fps) })}</span>
          {cam.temperature_c != null && <span>{t('cameratab.readout_sensor', { temp: cam.temperature_c.toFixed(1) })}</span>}
          <span className={darkView(status).temp && !status?.flats?.differs.length ? 'ok' : undefined} data-testid="cal-line">{calibrationLine(status)}</span>
        </p>
        {primary.map((c) => {
          const marks = c.id === 'gain' && cat ? gainMarks(cat) : undefined
          return <Slider key={c.id} c={c} marks={marks} run={status?.capture.calibration?.kind} />
        })}
        <LongExposure status={status} />
      </Section>
      <div className="cal-row" data-tour="flats-darks">
        <div className="cal-line">{rich('cameratab.flats_and_darks')}</div>
        <button type="button" onClick={openCalibration}>{t('cameratab.manage')}</button>
      </div>
      <div className="setup-group">
      <h3 className="grp">{t('cameratab.setup')}</h3>
      <ProfilePicker status={status} helper />
      <Disclosure tour="frame-size" title={t('cameratab.frame_size')} summary={((status?.camera?.binning_modes?.length ?? 0) > 1 ? `binning ${status?.camera?.binning && status.camera.binning > 1 ? `${status.camera.binning}×${status.camera.binning}` : 'off'} · ` : '') + (status?.roi ? regionLabel({ x: status.roi.x, y: status.roi.y, w: status.roi.width, h: status.roi.height }, { w: status.roi.sensor_width, h: status.roi.sensor_height }, status.roi.limits, status.camera?.binning ?? 1) : '')}>
        <ChoiceControl status={status} />
        <RoiControl status={status} region={region} />
      </Disclosure>
      {rest.length > 0 && (
        <Disclosure tour="extra-controls" title={t('cameratab.extra_controls')} summary={rest.map((c) => controlLabel(c.id, c.label).split(' (')[0]).join(', ')}>
          {rest.map((c) => <Slider key={c.id} c={c} run={status?.capture.calibration?.kind} />)}
        </Disclosure>
      )}
      {cam.cooler?.available && <CoolerPanel cooler={cam.cooler} recording={!!status && status.capture.state !== 'idle'} />}
      {status?.camera?.bayer && (
        <Disclosure title={t('cameratab.colour')} summary={t('cameratab.white_balance_mode', { mode: status.colour?.mode ?? "" })}>
          <ColourControl status={status} />
        </Disclosure>
      )}
      {devices}
      <DeviceCard kind="camera" data={sheet} />
      </div>
      {askClose && (
        <div className="confirm" role="alertdialog" ref={askBox} aria-label={t('cameratab.disconnect_the_camera')}>
          {running.length > 0 && <p>{t('cameratab.disconnecting_the_camera_ends')}{' '}{running.join(' and ')}.</p>}
          {coolerAsk && (
            <>
              <p data-testid="cooler-ask">{coolerAsk.power != null ? t('cameratab.cooler_on_ask', { temp: coolerAsk.temp != null ? coolerAsk.temp.toFixed(1) : '?', power: Math.round(coolerAsk.power) }) : t('cameratab.cooler_on_ask_nopower', { temp: coolerAsk.temp != null ? coolerAsk.temp.toFixed(1) : '?' })}</p>
              {coolerAsk.qhy && <p>{t('cameratab.cooler_on_qhy')}</p>}
            </>
          )}
          <div className="btnrow col">
            {coolerAsk?.warmable && <button type="button" className="primary grow" data-testid="warm-then-disconnect" onClick={() => { setAskClose(false); run(async () => { if (cam.cooler) await startWarmup(warmupDefault(cam.cooler), 'disconnect') }) }}>{t('cameratab.warm_up_then_disconnect')}</button>}
            <button type="button" className="danger grow" onClick={() => { setAskClose(false); run(closeNow) }}>{coolerAsk ? t('cameratab.disconnect_now') : t('cameratab.disconnect_the_camera')}</button>
            <button type="button" className="grow" onClick={() => setAskClose(false)}>{t('cameratab.keep_the_camera_connected')}</button>
          </div>
        </div>
      )}
      <div className="btnrow end">
        <button type="button" className="quiet" onClick={askClosing}>{t('cameratab.disconnect_camera')}</button>
      </div>
    </>
  )
}
