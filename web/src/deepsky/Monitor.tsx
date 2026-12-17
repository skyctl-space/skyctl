import { useEffect, useState } from 'react'
import { api, CameraInfo, reportError, Status } from '../api'
import { ErrorLine, Field, Section, ToneIcon, useAction, endsText, Tone } from '../components/ui'
import { ModeSwitch, useExposureProgress } from '../components/LongExposure'
import { useExposureMode } from '../exposureMode'
import { FilterPick } from '../components/FilterPick'
import { StopAsk, stopAsks, useAskTimeout } from '../components/StatusStrip'
import { openSky } from '../sky/route'
import { openSolar } from './flag'
import { t } from '../i18n'

/** Exposure times offered at one tap, in seconds. Any other value the camera takes can be typed. */
const PRESETS = [10, 30, 60, 120, 180, 300]
const NAME_KEY = 'rf.deepskyName'
const FRAMES_KEY = 'rf.deepskyFrames'

/** The name of the object last looked at in the sky (its card remembers it), as a first name for the files. */
function lastObject(): string {
  try { const v = JSON.parse(localStorage.getItem('rf-sky-recents') ?? '[]'); return typeof v?.[0]?.name === 'string' ? v[0].name : '' } catch { return '' }
}

const span = (seconds: number) => (seconds < 90 ? t('deepsky.span_s', { seconds: Math.round(seconds) }) : t('deepsky.span_min', { minutes: Math.round(seconds / 60) }))

/** Why nothing can be exposed or started now; null when it can. */
function blocked(status: Status | null): string | null {
  if (!status?.camera) return t('deepsky.why_no_camera')
  if (status.capture.state !== 'idle') return t('deepsky.why_recording')
  if (status.guiding.state === 'calibrating') return t('deepsky.why_calibrating')
  return null
}

export function Monitor({ status, openCalibration, openOptics, stopMount }: { status: Status | null; openCalibration: () => void; openOptics: () => void; stopMount: () => void }) {
  const cam = status?.camera
  const m = status?.mount
  const c = status?.capture
  const [mode] = useExposureMode()
  const exp = cam?.controls.find((x) => x.id === 'exposure_us')
  const gain = cam?.controls.find((x) => x.id === 'gain')
  const progress = useExposureProgress(status)
  const [name, setName] = useState<string | null>(() => localStorage.getItem(NAME_KEY))
  const [recent, setRecent] = useState(lastObject)
  const [frames, setFrames] = useState(() => Number(localStorage.getItem(FRAMES_KEY)) || 30)
  const [filter, setFilter] = useState('')
  const [asking, setAsking] = useState(false)
  const [saved, setSaved] = useState<string | null>(null)
  const { err, busy, run } = useAction()
  useAskTimeout(asking, () => setAsking(false))
  const idle = !c || c.state === 'idle'
  useEffect(() => { if (idle) setAsking(false) }, [idle])
  // the sky sheet writes the recent objects in this page: read them again when it closes (the hash changes)
  useEffect(() => { const f = () => setRecent(lastObject()); window.addEventListener('popstate', f); window.addEventListener('hashchange', f); return () => { window.removeEventListener('popstate', f); window.removeEventListener('hashchange', f) } }, [])
  const shownName = name ?? recent
  const seconds = exp ? exp.value / 1e6 : 0
  // long exposures need the camera in Still (it rests until asked); the switch is the solar screen's own, so the two screens agree
  const still = mode === 'long' && !!cam?.manual_exposure
  const busyWhy = blocked(status)
  const why = busyWhy ?? (still ? null : t('deepsky.why_not_still'))
  const parked = m?.park === 'parked' || m?.park === 'parking'

  const setControl = (id: string, value: number) => run(() => api('PUT', '/camera/control', { id, value }))
  const setSeconds = (s: number) => { if (exp && s > 0) void setControl('exposure_us', Math.min(exp.max, Math.max(exp.min, s * 1e6))) }
  const expose = () => { setSaved(null); void run(() => api('POST', '/camera/expose')) }
  const save = () => run(async () => { const r = await api<{ file?: string; name?: string }>('POST', '/capture/last-exposure', { format: 'fits' }); setSaved(r.file ?? r.name ?? '') })
  const start = () => run(() => api('POST', '/capture/sequence', { name: shownName.trim() || undefined, frames, format: 'ser', filter: filter || undefined }))
  const stop = () => { setAsking(false); api('POST', '/capture/stop').catch((e) => reportError(e, t('app.stop'))) }

  let tone: Tone = 'ok'
  let sentence: string
  if (!cam) { tone = 'warn'; sentence = t('deepsky.run_no_camera') }
  else if (c && c.state !== 'idle') {
    tone = 'rec'
    const done = c.total ? t('deepsky.run_frames', { done: c.done, total: c.total }) : t('deepsky.run_count', { done: c.done })
    sentence = c.paused ? t('deepsky.run_paused', { frames: done }) : c.eta_s != null ? t('deepsky.run_recording_ends', { frames: done, ends: endsText(c.eta_s) }) : t('deepsky.run_recording', { frames: done })
  } else if (progress) { tone = 'rec'; sentence = progress.into >= progress.total ? t('longexposure.waiting_for_the_picture') : t('longexposure.exposing_into_of_total', { into: progress.into.toFixed(0), total: span(progress.total) }) }
  else sentence = t('deepsky.run_ready')

  return (
    <div className="ds-monitor">
      <div className="ds-run" data-testid="ds-run">
        <span className="ds-run-text" role="status"><ToneIcon tone={tone} /> {sentence}</span>
        {m && <button type="button" className="danger stop ds-stop" data-testid="ds-stop-mount" onClick={stopMount}>{t('deepsky.stop_mount')}</button>}
      </div>
      <div className="ds-picture" data-testid="ds-picture">
        {cam ? <Stream /> : <CameraMissing />}
        {cam && still && idle && !cam.picture_ready && !progress && <span className="ds-chip">{t('deepsky.no_picture_yet')}</span>}
      </div>
      <div className="ds-side">
        <div className="ds-scroll">
          <Section title={t('deepsky.target')}>
            {m?.pointing && <p className="ds-facts">{t('deepsky.pointing', { ra: m.pointing.ra_hours.toFixed(3), dec: m.pointing.dec_deg.toFixed(2) })}</p>}
            <div className="btnrow">
              <button type="button" className="grow" data-testid="ds-find" onClick={() => openSky()}>{t('deepsky.find_target')}</button>
            </div>
            {!m && <p className="hint-text" role="note">{t('deepsky.no_mount')}</p>}
            {parked && <p className="hint-text" role="note">{t('deepsky.parked')}</p>}
            {m && !parked && !m.tracking && (
              <div className="needs" role="note">
                <p>{t('deepsky.tracking_off')}</p>
                <div className="btnrow"><button type="button" disabled={busy} onClick={() => void run(() => api('POST', '/mount/tracking', { rate: 'sidereal', enabled: true }))}>{t('deepsky.tracking_on')}</button></div>
              </div>
            )}
            <Field label={t('deepsky.name')} hint={t('deepsky.name_hint')}>
              {(id) => <input id={id} type="text" maxLength={60} value={shownName} disabled={!idle} onChange={(e) => { setName(e.target.value); localStorage.setItem(NAME_KEY, e.target.value) }} />}
            </Field>
            {name !== null && recent && name !== recent && <div className="btnrow"><button type="button" className="small" disabled={!idle} onClick={() => { setName(null); localStorage.removeItem(NAME_KEY) }}>{t('deepsky.use_name', { name: recent })}</button></div>}
            {status && status.profile !== 'other' && (
              <div className="needs" role="note" data-testid="ds-profile">
                <p>{t('deepsky.profile_note')}</p>
                <div className="btnrow"><button type="button" disabled={busy || !idle} onClick={() => void run(() => api('PUT', '/profile', { id: 'other' }))}>{t('deepsky.profile_other')}</button></div>
              </div>
            )}
          </Section>

          <Section title={t('deepsky.exposure')}>
            {!cam && <p className="hint-text" role="note">{t('deepsky.why_no_camera')}</p>}
            {cam && exp && (
              <>
                <ModeSwitch status={status} />
                {!still && idle && <p className="hint-text" role="note">{t('deepsky.why_not_still')}</p>}
                <div className="ds-presets" role="group" aria-label={t('longexposure.long_exposure_time')}>
                  {PRESETS.map((p) => <button key={p} type="button" aria-pressed={Math.abs(seconds - p) < 0.05} className={Math.abs(seconds - p) < 0.05 ? 'on' : ''} disabled={!idle || !still || p * 1e6 > exp.max} onClick={() => setSeconds(p)}>{span(p)}</button>)}
                </div>
                {PRESETS.some((x) => x * 1e6 > exp.max) && <p className="hint-text" role="note">{t('deepsky.longest', { longest: span(exp.max / 1e6) })}</p>}
                <div className="ds-two">
                  <NumberField label={t('deepsky.seconds')} value={Math.round(seconds * 1000) / 1000} min={exp.min / 1e6} max={exp.max / 1e6} disabled={!idle || !still} onSet={setSeconds} />
                  {gain && <NumberField label={t('deepsky.gain')} value={gain.value} min={gain.min} max={gain.max} disabled={!idle} onSet={(v) => void setControl('gain', v)} />}
                </div>
                <div className="btnrow">
                  <button type="button" className="grow" data-testid="ds-expose" disabled={!!why || busy || !!progress} onClick={expose}>{t('deepsky.test_exposure')}</button>
                  <button type="button" className="grow" data-testid="ds-save" disabled={!!why || busy || !cam.picture_ready} onClick={() => void save()}>{t('deepsky.save_fits')}</button>
                </div>
                {!cam.picture_ready && <p className="hint-text" role="note">{t('deepsky.save_why')}</p>}
                {saved !== null && <p className="hint-text" role="status">{t('deepsky.saved', { file: saved })}</p>}
              </>
            )}
          </Section>

          <Section title={t('deepsky.sequence')}>
            <div className="ds-two">
              <NumberField label={t('deepsky.frames')} value={frames} min={1} max={9999} disabled={!idle} onSet={(v) => { const n = Math.round(v); setFrames(n); localStorage.setItem(FRAMES_KEY, String(n)) }} />
              <FilterPick status={status} label={t('deepsky.filter')} value={filter} onChange={setFilter} />
            </div>
            {cam && <p className="ds-facts" data-testid="ds-total">{t('deepsky.total', { frames, each: span(seconds), total: span(frames * seconds) })}</p>}
            <p className="hint-text">{t('deepsky.files_note')}</p>
            <div className="btnrow"><button type="button" className="grow" disabled aria-describedby="ds-fits-why">{t('deepsky.fits_each')}</button></div>
            <p className="hint-text" id="ds-fits-why" role="note">{t('deepsky.fits_each_why')}</p>
            <div className="btnrow"><button type="button" className="grow" disabled aria-describedby="ds-dither-why">{t('deepsky.dither')}</button></div>
            <p className="hint-text" id="ds-dither-why" role="note">{t('deepsky.dither_why')}</p>
            <p className="hint-text">{t('deepsky.unguided_note')}</p>
            <div className="btnrow">
              <button type="button" className="grow" onClick={openCalibration} disabled={!cam}>{t('deepsky.darks_flats')}</button>
              <button type="button" className="grow" onClick={openOptics}>{t('deepsky.optics')}</button>
            </div>
          </Section>
        </div>

        <div className="ds-actions">
          <ErrorLine error={err} />
          {c && !idle && asking ? (
            <StopAsk status={status!} onKeep={() => setAsking(false)} onConfirm={stop} />
          ) : c && !idle ? (
            <div className="btnrow">
              {c.state === 'sequence' && !c.stopping && <button type="button" className="grow" onClick={() => void run(() => api('POST', c.paused ? '/capture/resume' : '/capture/pause'))}>{c.paused ? t('deepsky.resume') : t('deepsky.pause')}</button>}
              <button type="button" className="danger stop grow" data-testid="ds-stop" onClick={() => (stopAsks(status!) && !c.paused ? setAsking(true) : stop())}>{t('deepsky.stop_capture')}</button>
            </div>
          ) : (
            <>
              <button type="button" className="primary wide" data-testid="ds-start" aria-describedby={why ? 'ds-start-why' : undefined} disabled={!!why || busy || !!progress} onClick={() => void start()}>{t('deepsky.start', { count: frames })}</button>
              {why && <p className="hint-text" id="ds-start-why" role="note">{why}</p>}
            </>
          )}
        </div>
      </div>
    </div>
  )
}

/** A number that is typed and then applied (Enter, or leaving the field): a half-typed value is never sent to the camera. */
function NumberField({ label, value, min, max, disabled, onSet }: { label: string; value: number; min: number; max: number; disabled?: boolean; onSet: (v: number) => void }) {
  const [text, setText] = useState<string | null>(null)
  const apply = () => {
    if (text === null) return
    const v = Number(text.replace(',', '.'))
    setText(null)
    if (text.trim() !== '' && Number.isFinite(v)) onSet(Math.min(max, Math.max(min, v)))
  }
  return (
    <Field label={label}>
      {(id) => <input id={id} type="text" inputMode="decimal" value={text ?? String(value)} disabled={disabled} onChange={(e) => setText(e.target.value)} onBlur={apply} onKeyDown={(e) => { if (e.key === 'Enter') apply() }} />}
    </Field>
  )
}

/** The camera's picture, asked again when the stream breaks (a camera opened after the page, a restarted box). */
function Stream() {
  const [again, setAgain] = useState(0)
  return <img src={`/stream.mjpg?fps=5${again ? `&r=${again}` : ''}`} alt={t('liveview.live_view')} draggable={false} onError={() => { window.setTimeout(() => setAgain((n) => n + 1), 2000) }} />
}

/** No camera yet: the ones found, one tap each. */
function CameraMissing() {
  const [list, setList] = useState<CameraInfo[] | null>(null)
  const { err, busy, run } = useAction()
  const find = () => run(async () => setList(await api<CameraInfo[]>('GET', '/cameras')))
  useEffect(() => { void find() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="ds-empty" data-testid="ds-nocamera">
      <p>{list && !list.length ? t('deepsky.no_cameras') : t('deepsky.open_a_camera')}</p>
      {list?.map((c) => <button key={`${c.driver}|${c.id}`} type="button" disabled={busy} onClick={() => void run(() => api('POST', '/camera/open', { driver: c.driver, id: c.id }))}>{c.name}</button>)}
      <div className="btnrow">
        <button type="button" disabled={busy} onClick={() => void find()}>{t('deepsky.look_again')}</button>
        <button type="button" onClick={openSolar}>{t('deepsky.solar_screen')}</button>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}
