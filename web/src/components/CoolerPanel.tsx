import { useEffect, useId, useRef, useState } from 'react'
import { api, Cooler } from '../api'
import { Disclosure, ErrorLine, Snow, Switch, useAction } from './ui'
import { t as tx } from '../i18n'
import { WarmupEnded, WarmupProgress, WarmupSheet } from './Warmup'

type Sample = { t: number; temp: number | null; power: number | null }

/** Sensor temperature (line) and cooler power (dashed grey line, 0 to 100) over the last few minutes. */
function History({ samples }: { samples: Sample[] }) {
  const W = 300, H = 70, PAD = 4
  const pts = samples.filter((s) => s.temp != null)
  if (pts.length < 2) return <div className="focus-graph small empty" role="img" aria-label={tx('coolerpanel.temperature_history_collecting')}>{tx('coolerpanel.collecting')}</div>
  const t1 = pts[pts.length - 1].t, t0 = pts[0].t
  const temps = pts.map((s) => s.temp as number)
  let lo = Math.min(...temps), hi = Math.max(...temps)
  if (hi - lo < 2) { lo -= 1; hi += 1 }
  const x = (t: number) => PAD + ((t - t0) / Math.max(1, t1 - t0)) * (W - 2 * PAD)
  const y = (v: number) => H - PAD - ((v - lo) / (hi - lo)) * (H - 2 * PAD)
  const line = pts.map((s) => `${x(s.t).toFixed(1)},${y(s.temp as number).toFixed(1)}`).join(' ')
  const pw = samples.filter((s) => s.power != null).map((s) => `${x(s.t).toFixed(1)},${(H - PAD - ((s.power as number) / 100) * (H - 2 * PAD)).toFixed(1)}`).join(' ')
  const last = pts[pts.length - 1].temp as number
  return (
    <svg className="focus-graph small" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={tx('coolerpanel.sensor_temperature_history_now_last', { last: last.toFixed(1), lo: lo.toFixed(0), hi: hi.toFixed(0) })}>
      {pw && <polyline points={pw} fill="none" stroke="var(--muted)" strokeWidth="1.5" strokeDasharray="3 3" vectorEffect="non-scaling-stroke" />}
      <polyline points={line} className="fg-line" fill="none" />
    </svg>
  )
}

/** Cooler of a cooled camera: switch, target temperature, power and sensor temperature, fan and anti-dew where the camera has them. */
export function CoolerPanel({ cooler, recording = false }: { cooler: Cooler; /** a recording, a dark or flat run or a run's frames go: Warm up waits (ADR 0099) */ recording?: boolean }) {
  const { err, run } = useAction()
  const [sheet, setSheet] = useState(false)
  const warming = cooler.warmup ?? null
  const hist = useRef<Sample[]>([])
  const [, tick] = useState(0)
  const lastPush = useRef(0)
  const lo = cooler.target_min_c ?? -30, hi = cooler.target_max_c ?? 30
  const inRange = (v: number) => Math.min(hi, Math.max(lo, v))
  // a target outside the range the camera gives (a stored value nobody chose) is shown at the nearest end of it, never off the slider
  const [target, setTarget] = useState(inRange(cooler.target_c ?? 0))
  const [typed, setTyped] = useState<string | null>(null)
  const targetId = useId()
  const dragging = useRef(false)
  const timer = useRef<number>()
  useEffect(() => { if (!dragging.current && cooler.target_c != null) setTarget(inRange(cooler.target_c)) }, [cooler.target_c, lo, hi])  // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    const now = Date.now() / 1000
    if (now - lastPush.current < 2.5) return
    lastPush.current = now
    hist.current = [...hist.current, { t: now, temp: cooler.temp_c, power: cooler.power_pct }].filter((s) => s.t > now - 600)
    tick((n) => n + 1)
  }, [cooler.temp_c, cooler.power_pct])

  const put = (body: object) => run(() => api('PUT', '/camera/cooler', body))
  const changeTarget = (v: number) => {
    setTarget(v)
    dragging.current = true
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => { put({ target_c: v }).finally(() => { dragging.current = false }) }, 300)
  }
  const cold = cooler.temp_c != null && cooler.temp_c < 15

  return (
    <Disclosure title={tx('coolerpanel.cooler')} open={cooler.on || undefined} summary={<>{cooler.on && <Snow />}{warming ? tx('coolerpanel.warming_up') : cooler.on ? tx('coolerpanel.on_target_target_c', { target: Math.round(target) }) : tx('coolerpanel.off')}{cooler.temp_c != null ? ` · ${cooler.temp_c.toFixed(1)} °C` : ''}{cooler.on && cooler.power_pct != null ? ` · ${Math.round(cooler.power_pct)} %` : ''}</>}>
      <Switch
        label={tx('coolerpanel.cooler')}
        checked={cooler.on}
        // switching ON carries the target shown on the screen: the user's own choice (a QHY camera never has one picked for it, ADR 0055)
        onChange={(on) => put(on ? { on, target_c: Math.round(target) } : { on })}
        hint={cooler.on ? tx('coolerpanel.holding_the_sensor_at_the') : tx('coolerpanel.off_switching_on_cools_the')}
      />
      {cooler.on && !warming && (
        <div className="warm-action">
          <div className="warm-action-row">
            <button type="button" data-testid="warmup-open" disabled={recording} aria-describedby={recording ? 'warm-why' : undefined} onClick={() => setSheet(true)}>{tx('coolerpanel.warm_up')}</button>
            {!recording && <span className="hint-text">{tx('coolerpanel.warm_up_hint')}</span>}
          </div>
          {recording && <p className="hint-text gate-why" id="warm-why">{tx('coolerpanel.warm_up_not_recording')}</p>}
        </div>
      )}
      {warming && <WarmupProgress cooler={cooler} warmup={warming} />}
      {!warming && <WarmupEnded cooler={cooler} />}
      <div className="ctl">
        <div className="ctl-head">
          <label htmlFor={targetId}>{tx('coolerpanel.target_temperature')}</label>
          {/* the slider's value can be typed: the server brings a number outside the range into it and says so in the status bar */}
          <input type="number" className="ctl-num" data-testid="cooler-target-typed" aria-label={tx('coolerpanel.target_temperature_typed', { lo, hi })} min={lo} max={hi} step={1}
            disabled={!!warming} aria-describedby={warming ? 'cooler-target-why' : undefined}
            value={typed ?? String(Math.round(target))}
            onFocus={(e) => e.currentTarget.select()}
            onChange={(e) => setTyped(e.target.value)}
            onBlur={() => { const v = parseFloat(typed ?? ''); setTyped(null); if (Number.isFinite(v)) { setTarget(inRange(Math.round(v))); void put({ target_c: Math.round(v) }) } }}
            onKeyDown={(e) => { if (e.key === 'Enter') (e.target as HTMLInputElement).blur() }} />
        </div>
        <input id={targetId} type="range" min={lo} max={hi} step={1} value={target} disabled={!!warming} aria-describedby={warming ? 'cooler-target-why' : undefined} onChange={(e) => changeTarget(parseFloat(e.target.value))} />
        {warming && <p className="hint-text gate-why" id="cooler-target-why" role="note">{tx('coolerpanel.target_locked_warming')}</p>}
      </div>
      <dl className="specs">
        <div><dt>{tx('coolerpanel.sensor')}</dt><dd data-testid="cooler-temp">{cooler.temp_c != null ? `${cooler.temp_c.toFixed(1)} °C` : tx('coolerpanel.not_available')}</dd></div>
        {cooler.power_pct != null && <div><dt>{tx('coolerpanel.cooler_power')}</dt><dd data-testid="cooler-power">{Math.round(cooler.power_pct)} %</dd></div>}
      </dl>
      <History samples={hist.current} />
      {cooler.fan != null && <Switch label={tx('coolerpanel.fan')} checked={cooler.fan} onChange={(fan) => put({ fan })} />}
      {cooler.heater != null && <Switch label={tx('coolerpanel.anti_dew_heater')} checked={cooler.heater} onChange={(heater) => put({ heater })} hint={tx('coolerpanel.warms_the_window_so_it')} />}
      <p className="hint-text">
        {tx('coolerpanel.switching_the_cooler_off_is')}</p>
      {cold && !cooler.on && <p className="hint-text">{tx('coolerpanel.the_sensor_is_still_cold')}</p>}
      <ErrorLine error={err} />
      {sheet && <WarmupSheet cooler={cooler} onClose={() => setSheet(false)} />}
    </Disclosure>
  )
}
