import { KeyboardEvent, PointerEvent, ReactNode, useEffect, useRef, useState } from 'react'
import { Snow, ToneIcon, drainOf } from './ui'
import { api as callApi, Status, reportError } from '../api'
import { FocusBody } from './FocusAssist'
import { clipText, HistPlot } from './Histogram'
import { clipping, profileOf } from '../profile'
import { useSetting } from '../settings'
import { useHold } from '../hold'
import { dms, hms, meridianText, spanText } from './MountPosition'
import { ExposureBar, useExposureProgress } from './LongExposure'

/**
 * Overlay widgets on top of the live view: recording, RAM buffer, guiding (with an error sparkline), histogram, and a
 * fps/exposure/gain strip. Each can be switched on or off, dragged anywhere inside the picture, and minimised to one line
 * (tap it). Layout is saved with useSetting, separately for phone-sized and wide screens.
 *
 * Position is stored as two fractions (fx, fy) of the free space, so a widget always stays inside the view whatever its
 * size or the screen shape: left = fx * (W - w), top = fy * (H - h). Widgets only react to their own pointer events and
 * stop them there, so dragging one never pans the image and a drag on the picture never moves one.
 */
export type HudId = 'rec' | 'buffer' | 'guide' | 'hist' | 'strip' | 'mask' | 'focus' | 'flip' | 'mount' | 'exposure'
interface W { on: boolean; fx: number; fy: number; min: boolean }
type Layout = Record<HudId, W>

export const HUD_ITEMS: { id: HudId; label: string; short: string; when: string }[] = [
  { id: 'rec', label: 'Recording', short: 'Recording', when: 'shows while recording' },
  { id: 'buffer', label: 'RAM buffer and storage', short: 'Buffer', when: 'shows while recording' },
  { id: 'guide', label: 'Guiding error', short: 'Guiding', when: 'shows while tracking' },
  { id: 'hist', label: 'Histogram', short: 'Histogram', when: '' },
  { id: 'strip', label: 'Status: fps, storage, exposure, mount, flats', short: 'Status', when: '' },
  { id: 'mask', label: 'Prominence mask size', short: 'Mask size', when: 'shows with the prominence view' },
  { id: 'focus', label: 'Focus score', short: 'Focus score', when: 'shows with focus assist' },
  { id: 'flip', label: 'Meridian flip', short: 'Meridian flip', when: 'shows when a flip is near or running' },
  { id: 'mount', label: 'Mount position and meridian', short: 'Mount position', when: 'shows while a mount reports where it points' },
  { id: 'exposure', label: 'Still exposure progress', short: 'Exposure', when: 'shows in Still mode' },
]

/** Corners and edges, so nothing sits over the middle of the picture by default. Phones start with none. */
const defaults = (on: boolean): Layout => ({
  guide: { on, fx: 0, fy: 0, min: false },
  rec: { on, fx: 0, fy: 1, min: false },
  buffer: { on, fx: 1, fy: 0.9, min: false },
  hist: { on: false, fx: 0, fy: 0.3, min: false },
  strip: { on: true, fx: 0.5, fy: 0, min: !on },
  // each in its own place: the mask slider over the (masked) disc, the focus score under the top-left widget
  // wide: over the disc, which the mask blacks out anyway. Phones: right-hand column, the focus score in the left-hand one,
  // so the two can never overlap whatever height the picture has
  mask: { on: true, fx: on ? 0.5 : 1, fy: on ? 0.5 : 0.51, min: false },
  focus: { on: true, fx: 0, fy: on ? 0.22 : 0.3, min: !on }, // phones: a one-line score, tap for the graph
  // phones: the status bar says it (and the widget shows in Hide controls mode); wide screens: low in the middle
  flip: { on, fx: 0.5, fy: on ? 0.92 : 0.1, min: false },
  // wide screens: top right (the guiding graph is top left, the status strip top middle). Phones: bottom left, as the one-line meridian countdown (tap for the rest): the top row is the status strip's, and the recording and buffer widgets that would use the bottom are off on phones
  mount: { on: true, fx: on ? 1 : 0, fy: on ? 0 : 1, min: !on },
  exposure: { on: true, fx: 0.5, fy: 0.8, min: false },
})

const small = () => typeof matchMedia === 'function' && matchMedia('(max-width: 699px), (max-height: 520px)').matches

export interface HudApi {
  get: (id: HudId) => W
  toggle: (id: HudId) => void
  move: (id: HudId, fx: number, fy: number) => void
  setMin: (id: HudId, min: boolean) => void
  reset: () => void
  opacity: number
  setOpacity: (v: number) => void
}

export function useHudLayout(): HudApi {
  const phone = useRef(small()).current
  const [layout, setLayout] = useSetting<Layout>(phone ? 'hud.layout.phone' : 'hud.layout.wide', defaults(!phone))
  const [opacity, setOpacity] = useSetting<number>('hud.opacity', 0.8)
  const def = defaults(!phone)
  const get = (id: HudId): W => ({ ...def[id], ...layout[id] })
  const patch = (id: HudId, p: Partial<W>) => setLayout({ ...layout, [id]: { ...get(id), ...p } })
  return { get, toggle: (id) => patch(id, { on: !get(id).on }), move: (id, fx, fy) => patch(id, { fx, fy }), setMin: (id, min) => patch(id, { min }), reset: () => { setLayout(defaults(!phone)); setOpacity(0.8) }, opacity, setOpacity }
}

const clamp = (v: number) => Math.max(0, Math.min(1, v))

function Widget({ id, label, w, api, mini, children }: { id: HudId; label: string; w: W; api: HudApi; mini: ReactNode; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null)
  const drag = useRef<{ sx: number; sy: number; left: number; top: number; rx: number; ry: number; moved: boolean; fx: number; fy: number } | null>(null)
  const setVars = (fx: number, fy: number) => { ref.current?.style.setProperty('--fx', String(fx)); ref.current?.style.setProperty('--fy', String(fy)) }
  const down = (e: PointerEvent) => {
    e.stopPropagation()
    const el = ref.current!, layer = el.parentElement!.getBoundingClientRect(), r = el.getBoundingClientRect()
    drag.current = { sx: e.clientX, sy: e.clientY, left: r.left - layer.left, top: r.top - layer.top, rx: layer.width - r.width, ry: layer.height - r.height, moved: false, fx: w.fx, fy: w.fy }
    try { el.setPointerCapture(e.pointerId) } catch { /* synthetic pointer */ }
  }
  const move = (e: PointerEvent) => {
    const d = drag.current
    if (!d) return
    e.stopPropagation()
    const dx = e.clientX - d.sx, dy = e.clientY - d.sy
    if (!d.moved && Math.hypot(dx, dy) < 6) return
    d.moved = true
    d.fx = d.rx > 0 ? clamp((d.left + dx) / d.rx) : 0
    d.fy = d.ry > 0 ? clamp((d.top + dy) / d.ry) : 0
    setVars(d.fx, d.fy)
  }
  const up = (e: PointerEvent) => {
    const d = drag.current
    drag.current = null
    if (!d) return
    e.stopPropagation()
    if (d.moved) api.move(id, d.fx, d.fy)
    else api.setMin(id, !w.min)
  }
  const cancel = () => { drag.current = null; setVars(w.fx, w.fy) }
  const key = (e: KeyboardEvent) => {
    const step = 0.05
    const d: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); api.setMin(id, !w.min) }
    else if (d[e.key]) { e.preventDefault(); api.move(id, clamp(w.fx + d[e.key][0]), clamp(w.fy + d[e.key][1])) }
  }
  return (
    <div
      ref={ref}
      className={`hud-w ${w.min ? 'min' : ''}`}
      style={{ '--fx': w.fx, '--fy': w.fy } as React.CSSProperties}
      role="button"
      tabIndex={0}
      aria-expanded={!w.min}
      aria-label={`${label} overlay. Tap to ${w.min ? 'expand' : 'minimise'}, drag or use arrow keys to move.`}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={cancel}
      onKeyDown={key}
      onWheel={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      {w.min ? mini : children}
    </div>
  )
}

/** Rolling guiding error, one sample about every 700 ms for a minute. */
function useErrorHistory(status: Status | null): number[] {
  const [h, setH] = useState<number[]>([])
  const last = useRef(0)
  const g = status?.guiding
  useEffect(() => {
    if (g?.state !== 'guiding' || g.error_px == null) { if (h.length) setH([]); return }
    const now = performance.now()
    if (now - last.current < 700) return
    last.current = now
    setH((x) => [...x.slice(-85), g.error_px as number])
  }, [g?.state, g?.error_px]) // eslint-disable-line react-hooks/exhaustive-deps
  return h
}

function Spark({ v }: { v: number[] }) {
  if (v.length < 2) return <div className="spark-empty">collecting…</div>
  const max = Math.max(1, ...v)
  const pts = v.map((y, i) => `${((i / 85) * 100).toFixed(1)},${(26 - (y / max) * 24).toFixed(1)}`).join(' ')
  return (
    <svg className="spark" viewBox="0 0 100 28" preserveAspectRatio="none" role="img" aria-label={`Guiding error over the last minute, up to ${max.toFixed(1)} pixels`}>
      <polyline points={pts} fill="none" stroke="#62e38f" strokeWidth="1.6" vectorEffect="non-scaling-stroke" />
    </svg>
  )
}

const expo = (us: number) => (us >= 1e6 ? `${(us / 1e6).toFixed(2)} s` : us >= 1000 ? `${(us / 1000).toFixed(2)} ms` : `${Math.round(us)} µs`)

export function HudLayer({ status, api, previewFps }: { status: Status | null; api: HudApi; previewFps?: number }) {
  const errHist = useErrorHistory(status)
  const hold = useHold(status)
  const expProgress = useExposureProgress(status)
  const cam = status?.camera
  const c = status?.capture
  if (!status || !cam || !c) return null
  const g = status.guiding
  const t = status.tracking
  const recording = c.state !== 'idle'
  const tracking = !!t || g.state !== 'off'
  const out: ReactNode[] = []
  const w = (id: HudId) => api.get(id)

  if (w('rec').on && recording) {
    out.push(
      <Widget key="rec" id="rec" label="Recording" w={w('rec')} api={api}
        mini={<span><span className="rec-dot" aria-hidden="true" /> REC <b className="cv">{c.done}{c.total != null ? `/${c.total}` : ''}</b></span>}>
        <div><span className="rec-dot" aria-hidden="true" /> <b>{c.state === 'flushing' ? 'Saving' : c.state === 'flats' ? 'Flats' : 'Recording'}</b> <span className="muted">{c.state}</span></div>
        <div><b className="cv">{c.done}{c.total != null ? `/${c.total}` : ''}</b> <span className="cl">frames</span></div>
        {(c.burst != null || c.next_in_s != null) && <div className="muted">{c.burst != null && `burst ${c.burst}${c.bursts_total ? `/${c.bursts_total}` : ''}`}{c.next_in_s != null && ` · next in ${c.next_in_s.toFixed(0)} s`}</div>}
        {c.file && <div className="hud-file">{c.file}</div>}
      </Widget>,
    )
  }
  if (w('buffer').on && recording && c.state !== 'flats') {
    const pct = c.buffer_capacity ? Math.round((c.buffer_queued / c.buffer_capacity) * 100) : 0
    const drain = drainOf(status)
    out.push(
      <Widget key="buffer" id="buffer" label="RAM buffer" w={w('buffer')} api={api}
        mini={<span>Buffer <b className="cv">{pct}%</b></span>}>
        <div><b>Buffer</b> {drain?.kind === 'writing' ? <span className="warn-text">flushing</span> : drain?.kind === 'stacking' ? <span className="warn-text">stacking from memory{drain.left ? `, ${drain.left}` : ''}</span> : drain?.kind === 'finishing' ? <span className="warn-text">finishing the files</span> : null}</div>
        <progress max={c.buffer_capacity || 1} value={c.buffer_queued} className="buf" aria-label="RAM buffer in use" />
        <div className="muted">{c.buffer_queued}/{c.buffer_capacity} frames</div>
        {(c.dropped ?? 0) > 0 && <div className="bad-text"><b>{c.dropped}</b> dropped</div>}
        {(c.state !== 'flushing' || c.buffer_queued > 0) && <div><b className="cv">{c.disk_mb_s.toFixed(0)}</b> <span className="cl">MB/s to storage</span></div>}
      </Widget>,
    )
  }
  if (w('guide').on && tracking) {
    const lost = !!t?.lost
    const holdWord = hold.ok ? 'Holding' : hold.state === 'off_target' ? 'Off target' : hold.state === 'dead_reckoning' ? 'Dead reckoning' : hold.state === 'paused' ? 'Paused' : 'Lost'
    const holdTone = hold.ok ? 'ok' : hold.bad ? 'bad' : 'warn'
    const label = lost && g.state !== 'guiding' ? 'Lost' : g.state === 'guiding' ? holdWord : g.state === 'calibrating' ? 'Calibrating' : t ? `Tracking ${t.mode}` : 'Idle'
    const errPx = g.error_px?.toFixed(1) ?? '–'
    out.push(
      <Widget key="guide" id="guide" label="Guiding" w={w('guide')} api={api}
        mini={<span className={lost ? 'bad-text' : ''}>{g.state === 'guiding' ? <><ToneIcon tone={holdTone} size={12} /> {holdWord} <b className="cv">{errPx}</b> px</> : lost ? 'LOST' : label}</span>}>
        {g.state === 'guiding'
          ? <div className={hold.bad ? 'hud-lost' : ''}><ToneIcon tone={holdTone} size={14} /> <b>{holdWord}</b> <b className="cv">{errPx}</b> <span className="cl">px error (averaged)</span></div>
          : <div className={lost ? 'hud-lost' : ''}><b>{label}</b></div>}
        {g.state === 'guiding' && <Spark v={errHist} />}
      </Widget>,
    )
  }
  if (w('hist').on && cam.histogram.length > 0) {
    const pc = profileOf(status) === 'planet' ? clipping(cam, 'planet') : null
    const clipped = pc ? pc.clipped : cam.saturated > 0.001
    const clipWord = pc ? pc.value : clipText(cam.saturated_rgb) || (cam.saturated * 100).toFixed(1) + '%'
    out.push(
      <Widget key="hist" id="hist" label="Histogram" w={w('hist')} api={api}
        mini={<span className={clipped ? 'bad-text' : ''}>{clipped ? <>Clip <b className="cv">{clipWord}</b></> : 'No clipping'}</span>}>
        <HistPlot className="hud-hist" bins={cam.histogram} rgb={cam.histogram_rgb} saturatedRgb={cam.saturated_rgb} clipped={clipped} planet={status?.profile === 'planet'} hidden />
        <div className={clipped ? 'bad-text' : 'ok'}>{clipped ? `Clipping ${clipWord}` : 'No clipping'}</div>
      </Widget>,
    )
  }
  if (w('strip').on) {
    const e = cam.controls.find((x) => x.id === 'exposure_us'), gn = cam.controls.find((x) => x.id === 'gain')
    const m = status.mount
    const mountText = !m ? null : m.slewing ? 'slewing' : m.park === 'parked' ? 'parked' : m.tracking ? 'tracking' : m.at_home ? 'at home' : 'stopped'
    const flats = status.flats?.applied
    const shown = previewFps ? Math.min(previewFps, cam.fps) : cam.fps
    out.push(
      <Widget key="strip" id="strip" label="Status" w={w('strip')} api={api}
        mini={<span><b className="cv">{cam.fps.toFixed(0)}</b> fps{recording && <> · <b className="cv">{c.disk_mb_s.toFixed(0)}</b> MB/s</>}</span>}>
        <dl className="hud-grid">
          <dt>Camera</dt><dd><b className="cv">{cam.fps.toFixed(1)}</b> fps</dd>
          <dt>Screen</dt><dd><b className="cv">{shown.toFixed(0)}</b> fps</dd>
          <dt>Storage</dt><dd>{recording ? <><b className="cv">{c.disk_mb_s.toFixed(0)}</b> MB/s</> : <span className="muted">idle</span>}</dd>
          {e && <><dt>Exposure</dt><dd><b>{expo(e.value)}</b></dd></>}
          {gn && <><dt>Gain</dt><dd><b>{Math.round(gn.value)}</b></dd></>}
          {cam.temperature_c != null && <><dt>Sensor</dt><dd>{cam.cooler?.on && <Snow />}<b>{cam.temperature_c.toFixed(1)}</b> °C</dd></>}
          {mountText && <><dt>Mount</dt><dd><b>{mountText}</b></dd></>}
          <dt>Flat</dt><dd className={flats ? 'ok' : 'muted'}><button type="button" className="hud-link" aria-label="Flat: opens Flats and darks" onClick={() => window.dispatchEvent(new CustomEvent('rf:calibration', { detail: 'flat' }))}>{flats ? 'applied' : 'none'}</button></dd>
          <dt>Dark</dt><dd className={status.darks?.applied ? (status.darks.matches_camera ? 'ok' : 'warn-text') : 'muted'}><button type="button" className="hud-link" aria-label="Dark: opens Flats and darks" onClick={() => window.dispatchEvent(new CustomEvent('rf:calibration', { detail: 'dark' }))}>{status.darks?.applied ? (status.darks.matches_camera ? 'applied' : 'mismatch') : 'none'}</button></dd>
        </dl>
      </Widget>,
    )
  }
  const af = status.auto_flip
  const hidden = typeof document !== 'undefined' && !!document.querySelector('.app[data-full]') // Hide controls: no status bar, so show it
  const pt = status.mount?.pointing
  if ((w('mount').on || hidden) && pt) {
    const mer = meridianText(status)
    const m = pt.minutes_to_meridian
    out.push(
      <Widget key="mount" id="mount" label="Mount position" w={w('mount')} api={api}
        mini={m != null ? <span className={mer?.tone === 'warn' ? 'bad-text' : ''}>Meridian <b className="cv">{m < 0 ? '\u2212' : ''}{Math.abs(m) >= 90 ? `${(Math.abs(m) / 60).toFixed(1)} h` : `${Math.round(Math.abs(m))} min`}</b></span> : <span>RA <b className="cv">{hms(pt.ra_hours)}</b></span>}>
        <dl className="hud-grid">
          <dt>RA</dt><dd><b>{hms(pt.ra_hours)}</b></dd>
          <dt>Dec</dt><dd><b>{dms(pt.dec_deg)}</b></dd>
          {pt.altitude_deg != null && pt.azimuth_deg != null && <><dt>Alt / Az</dt><dd><b>{pt.altitude_deg.toFixed(0)}°</b> / <b>{pt.azimuth_deg.toFixed(0)}°</b></dd></>}
          {m != null && <><dt>Meridian</dt><dd className={mer?.tone === 'warn' ? 'bad-text' : ''}>{m >= 0 ? 'in ' : 'passed '}<b>{spanText(m)}</b></dd></>}
        </dl>
      </Widget>,
    )
  }
  if ((w('flip').on || hidden) && af && af.enabled && af.message && af.stage !== 'late' && af.stage !== 'done') { // 'late' and 'done' are said once in the status bar, where they can be dismissed
    out.push(
      <Widget key="flip" id="flip" label="Meridian flip" w={w('flip')} api={api}
        mini={<span>Flip <b className="cv">{af.stage === 'flipping' ? 'now' : af.stage}</b></span>}>
        <div><b>Meridian flip</b></div>
        <div className="flip-msg">{af.message}</div>
      </Widget>,
    )
  }
  if (w('exposure').on && expProgress) {
    out.push(
      <Widget key="exposure" id="exposure" label="Long exposure progress" w={w('exposure')} api={api}
        mini={<span>Exposing <b className="cv">{expProgress.into.toFixed(0)}</b>/{expProgress.total.toFixed(0)} s</span>}>
        <ExposureBar p={expProgress} />
      </Widget>,
    )
  }
  const corona = status.coronagraph
  if (w('mask').on && corona?.enabled) {
    const pct = Math.round(corona.scale * 100)
    out.push(
      <Widget key="mask" id="mask" label="Prominence mask size" w={w('mask')} api={api}
        mini={<span>Mask <b className="cv">{pct}%</b></span>}>
        <div><b>Mask size</b> <b className="cv">{pct}%</b> <span className="cl">of the disc</span></div>
        <input type="range" className="mask-range" aria-label="Prominence mask size" min={0.9} max={1.2} step={0.005} value={corona.scale}
          onPointerDown={(e) => e.stopPropagation()} onPointerUp={(e) => e.stopPropagation()} onPointerMove={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}
          onChange={(e) => callApi('PUT', '/coronagraph', { enabled: true, scale: parseFloat(e.target.value) }).catch((e) => reportError(e, 'Changing the mask size'))} />
      </Widget>,
    )
  }
  if (w('focus').on && status.focus?.enabled) {
    out.push(
      <Widget key="focus" id="focus" label="Focus score" w={w('focus')} api={api}
        mini={<span>Focus <b className="cv">{status.focus.lucky != null ? status.focus.lucky.toFixed(2) : '…'}</b></span>}>
        <FocusBody status={status} />
      </Widget>,
    )
  }
  return <div className="hud-layer" style={{ '--hud-a': api.opacity } as React.CSSProperties}>{out}</div>
}

/** The Widgets card's content: one switch per widget, the transparency of every overlay and card, and a reset. */
export function WidgetsPanel({ api, onClose }: { api: HudApi; onClose: () => void }) {
  return (
    <div className="hud-menu-body">
      <div className="hud-toggles">
        {HUD_ITEMS.map((i) => (
          <button key={i.id} type="button" aria-pressed={api.get(i.id).on} className={api.get(i.id).on ? 'on' : ''} title={i.when || undefined} onClick={() => api.toggle(i.id)}>
            <span className="hud-check" aria-hidden="true">{api.get(i.id).on ? <svg viewBox="0 0 12 12" width="12" height="12"><path d="M2.4 6.3l2.4 2.4 4.8-5.2" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg> : null}</span>
            {i.short}
          </button>
        ))}
      </div>
      <TransparencySlider api={api} />
      <p className="hint-text">Drag to move, tap to shrink to one line. Recording and guiding widgets appear when there is something to show.</p>
      <div className="btnrow tight">
        <button type="button" className="grow" onClick={api.reset}>Reset layout</button>
        <button type="button" className="grow" onClick={onClose}>Done</button>
      </div>
    </div>
  )
}

/** One transparency for every widget and card on the stage. */
export function TransparencySlider({ api }: { api: HudApi }) {
  return (
    <div className="ctl"><div className="ctl-head"><label htmlFor="hud-op">Overlay opacity</label><output htmlFor="hud-op" className="ctl-val">{Math.round(api.opacity * 100)}%</output></div>
      <input id="hud-op" type="range" min={0.25} max={1} step={0.05} value={api.opacity} onChange={(e) => api.setOpacity(parseFloat(e.target.value))} aria-describedby="hud-op-note" />
      <p className="hint-text" id="hud-op-note">Applies to the widgets and to every card on the picture.</p></div>
  )
}
