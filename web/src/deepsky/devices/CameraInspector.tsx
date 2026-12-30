// The camera in the Inspector, picture first (visual/03-equipment): the cooler as a ring with its switch and target, the temperature since the cooler was
// switched on (D4), and the gain and offset against the dark that is applied. The same route as the solar screen's cooler; the cooler stays the person's.
import { useEffect, useRef, useState } from 'react'
import { api, type Cooler, type Status } from '../../api'
import { startWarmup, warmupDefault, WarmupEnded, WarmupProgress, WarmupSheet } from '../../components/Warmup'
import { ErrorLine, Switch, ToneIcon, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { formatTime } from '../../timeofday'

interface History { on: boolean; on_since_unix_ms: number | null; samples: { t: number; temp_c: number | null; power_pct: number | null }[] }

function useHistory(on: boolean): History | null {
  const [data, setData] = useState<History | null>(null)
  useEffect(() => {
    let live = true
    const read = () => { api<History>('GET', '/camera/cooler/history').then((h) => { if (live) setData(h) }).catch(() => {}) }
    read()
    const h = setInterval(read, 15_000)
    return () => { live = false; clearInterval(h) }
  }, [on])
  return data
}

function Curve({ h }: { h: History }) {
  const W = 340, H = 62
  const pts = h.samples.filter((s) => s.temp_c != null)
  const since = h.on && h.on_since_unix_ms != null ? formatTime(new Date(h.on_since_unix_ms)) : null
  if (pts.length < 2) return <p className="cool-empty" data-testid="cooler-history">{since ? t('deepsky.rig.history_collecting', { time: since }) : t('deepsky.rig.history_off')}</p>
  const t0 = pts[0].t, t1 = pts[pts.length - 1].t
  const temps = pts.map((s) => s.temp_c!)
  const lo = Math.min(...temps) - 2, hi = Math.max(...temps) + 2
  const x = (v: number) => 4 + ((v - t0) / Math.max(1, t1 - t0)) * (W - 8)
  const line = (f: (s: History['samples'][number]) => number | null, y: (v: number) => number) => pts.filter((s) => f(s) != null).map((s) => `${x(s.t).toFixed(1)},${y(f(s)!).toFixed(1)}`).join(' ')
  return (
    <figure className="cool-history" data-testid="cooler-history">
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" role="img" aria-label={t('deepsky.rig.history_label', { now: temps[temps.length - 1].toFixed(1), low: Math.min(...temps).toFixed(1), high: Math.max(...temps).toFixed(1) })}>
        <polyline className="power" points={line((s) => s.power_pct, (v) => H - 4 - (v / 100) * (H - 8))} />
        <polyline className="temp" points={line((s) => s.temp_c, (v) => H - 4 - ((v - lo) / (hi - lo)) * (H - 8))} />
      </svg>
      {since && <span className="cool-since">{t('deepsky.rig.since', { time: since })}</span>}
      <figcaption><span className="k-temp">{t('deepsky.rig.sensor')}</span><span className="k-power">{t('deepsky.rig.power')}</span></figcaption>
    </figure>
  )
}

export function CoolerCard({ cooler, temp, recording = false }: { cooler: Cooler; temp: number | null; recording?: boolean }) {
  const { err, run } = useAction()
  const [sheet, setSheet] = useState(false)
  const warming = cooler.warmup ?? null
  const lo = cooler.target_min_c ?? -30, hi = cooler.target_max_c ?? 30
  const clamp = (v: number) => Math.min(hi, Math.max(lo, Math.round(v)))
  const [target, setTarget] = useState(cooler.target_c != null ? Math.round(cooler.target_c) : clamp(0))
  const [typed, setTyped] = useState<string | null>(null)
  const busy = useRef(false)
  const timer = useRef<number>()
  useEffect(() => { if (!busy.current && cooler.target_c != null) setTarget(Math.round(cooler.target_c)) }, [cooler.target_c])
  const put = (body: object) => run(() => api('PUT', '/camera/cooler', body))
  const change = (v: number) => {
    const next = clamp(v)
    setTarget(next)
    busy.current = true
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => { void put({ target_c: next }).finally(() => { busy.current = false }) }, 300)
  }
  const commit = () => { if (typed != null && typed.trim() !== '' && Number.isFinite(Number(typed))) change(Number(typed)); setTyped(null) }
  const history = useHistory(cooler.on)
  const now = cooler.temp_c ?? temp
  const power = cooler.on ? cooler.power_pct : null
  return (
    <div className="cool" data-testid="ds-cooler">
      <div className="cool-row">
        <div className="cool-ring">
          <svg viewBox="0 0 100 100" aria-hidden="true"><circle className="track" cx="50" cy="50" r="44" pathLength="100" /><circle className="arc" cx="50" cy="50" r="44" pathLength="100" strokeDasharray={`${Math.round(((power ?? 0) / 100) * 75)} 100`} /></svg>
          <div>
            <b data-testid="cooler-temp">{now != null ? t('deepsky.chip_temp', { temp: now.toFixed(1) }) : '–'}</b>
            <small>{power != null ? <span data-testid="cooler-power">{t('deepsky.rig.power_pct', { power: Math.round(power) })}</span> : t('deepsky.rig.cooler_off')}</small>
          </div>
        </div>
        <div className="cool-set">
          {/* switching ON carries the target shown: the person's own choice (a QHY camera never has one picked for it, ADR 0055) */}
          <Switch label={t('coolerpanel.cooler')} checked={cooler.on} onChange={(on) => put(on ? { on, target_c: target } : { on })} />
          <span className="cool-label" id="cool-target">{t('deepsky.rig.target')}</span>
          <div className="cool-target" role="group" aria-labelledby="cool-target">
            <button type="button" aria-label={t('deepsky.rig.colder')} disabled={target <= lo} onClick={() => change(target - 1)}>−</button>
            <input inputMode="numeric" aria-label={t('coolerpanel.target_temperature')} value={typed ?? t('deepsky.chip_temp', { temp: target })} onFocus={(e) => { setTyped(String(target)); e.target.select() }} onChange={(e) => setTyped(e.target.value)} onBlur={commit} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />
            <button type="button" aria-label={t('deepsky.rig.warmer')} disabled={target >= hi} onClick={() => change(target + 1)}>+</button>
          </div>
        </div>
      </div>
      {cooler.on && !warming && (
        <div className="warm-action">
          <button type="button" data-testid="warmup-open" disabled={recording} aria-describedby={recording ? 'warm-why' : undefined} onClick={() => setSheet(true)}>{t('coolerpanel.warm_up')}</button>
          {recording && <p className="hint-text gate-why" id="warm-why">{t('coolerpanel.warm_up_not_recording')}</p>}
        </div>
      )}
      {warming && <WarmupProgress cooler={cooler} warmup={warming} />}
      {!warming && <WarmupEnded cooler={cooler} />}
      {history && <Curve h={history} />}
      {!cooler.on && now != null && now < 15 && <p className="hint-text">{t('coolerpanel.the_sensor_is_still_cold')}</p>}
      <ErrorLine error={err} />
      {sheet && <WarmupSheet cooler={cooler} onClose={() => setSheet(false)} />}
    </div>
  )
}

/**
 * Disconnect, in the camera's Inspector (ADR 0099): a camera with its cooler on is not let go without a word. Three answers: warm it up and then disconnect (the
 * default length, no second sheet), disconnect now (the cooler is left as it is), keep it connected. The same words and routes as the solar screen's Camera tab.
 */
export function CameraDisconnect({ status }: { status: Status }) {
  const { err, run } = useAction()
  const [asking, setAsking] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => { if (asking) box.current?.scrollIntoView({ block: 'nearest' }) }, [asking])
  const cam = status.camera!
  const c = cam.cooler
  const busy = status.capture.state !== 'idle' || status.guiding.state !== 'off'
  const cold = !!c?.available && c.on
  const close = () => { setAsking(false); void run(() => api('POST', '/camera/close')) }
  return (
    <div data-testid="eq-camera-disconnect">
      {!asking && <button type="button" className="quiet" disabled={busy} aria-describedby={busy ? 'ds-why-camera' : undefined} onClick={() => (cold ? setAsking(true) : close())}>{t('deepsky.devices.disconnect')}</button>}
      {busy && <p id="ds-why-camera" className="gate-why hint-text" role="note">{t('deepsky.devices.in_use')}</p>}
      {asking && c && (
        <div className="cool-ask" ref={box} role="alertdialog" aria-label={t('cameratab.disconnect_the_camera')} data-testid="cooler-ask">
          <h4>{t('cameratab.disconnect_the_camera')}</h4>
          <p>{c.power_pct != null ? t('cameratab.cooler_on_ask', { temp: c.temp_c != null ? c.temp_c.toFixed(1) : '?', power: Math.round(c.power_pct) }) : t('cameratab.cooler_on_ask_nopower', { temp: c.temp_c != null ? c.temp_c.toFixed(1) : '?' })}</p>
          {cam.driver === 'qhy' && <p>{t('cameratab.cooler_on_qhy')}</p>}
          <div className="btnrow col">
            {!c.warmup && <button type="button" className="primary grow" data-testid="warm-then-disconnect" onClick={() => { setAsking(false); void run(() => startWarmup(warmupDefault(c), 'disconnect')) }}>{t('cameratab.warm_up_then_disconnect')}</button>}
            <button type="button" className="grow" onClick={close}>{t('cameratab.disconnect_now')}</button>
            <button type="button" className="grow" onClick={() => setAsking(false)}>{t('cameratab.keep_the_camera_connected')}</button>
          </div>
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/** Gain, offset and bit depth, and whether the applied dark was taken with what the camera is set to now. */
export function DarksMatch({ status }: { status: Status }) {
  const cam = status.camera!
  const d = status.darks
  const val = (id: string) => cam.controls.find((c) => c.id === id)?.value
  const gain = val('gain'), offset = val('offset')
  const settings = [gain != null ? t('deepsky.rig.gain_cap', { n: Math.round(gain) }) : null, offset != null ? t('deepsky.rig.offset_cap', { n: Math.round(offset) }) : null, cam.bits > 0 ? t('deepsky.rig.bits', { n: cam.bits }) : null].filter(Boolean).join(' · ')
  const state = !d?.available ? { tone: 'off' as const, key: 'deepsky.rig.no_dark', id: 'none' } : !d.applied ? { tone: 'off' as const, key: 'deepsky.rig.dark_unused', id: 'unused' } : d.matches_camera ? { tone: 'ok' as const, key: 'deepsky.rig.matches_darks', id: 'match' } : { tone: 'warn' as const, key: 'deepsky.rig.darks_differ', id: 'differ' }
  return (
    <div className="cool-darks" data-testid="eq-darks-match" data-state={state.id}>
      <div><b>{settings}</b><span className={`badge ${state.tone}`}><ToneIcon tone={state.tone} size={10} /> {t(state.key)}</span></div>
      {d?.available && d.exposure_us != null && <p className="hint-text">{[
        d.temp_c != null ? t('deepsky.rig.dark_at', { seconds: Number((d.exposure_us / 1e6).toFixed(1)), temp: Math.round(d.temp_c) }) : t('deepsky.rig.dark', { seconds: Number((d.exposure_us / 1e6).toFixed(1)) }),
        d.gain != null ? t('deepsky.rig.gain', { n: Math.round(d.gain) }) : null,
        d.applied && !d.matches_camera && d.differs.length ? t('deepsky.rig.differs', { what: d.differs.join(', ') }) : null,
      ].filter(Boolean).join(' · ')}</p>}
    </div>
  )
}
