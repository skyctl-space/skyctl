import { KeyboardEvent, PointerEvent, ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { place } from '../hudPlace'
import { ToneIcon } from './ui'
import { api as callApi, Status, reportError } from '../api'
import { FocusBody } from './FocusAssist'
import { clipText, HistPlot } from './Histogram'
import { clipping, profileOf } from '../profile'
import { useSetting } from '../settings'
import { useHold } from '../hold'
import { azDeg, dms, hms, meridianText, spanText } from './MountPosition'
import { t as tx, rich } from '../i18n'
import { FlipOverlay } from './FlipTimeline'

/**
 * Overlay widgets on top of the live view: recording, RAM buffer, guiding (with an error sparkline), histogram, and a
 * fps/exposure/gain strip. Each can be switched on or off, dragged anywhere inside the picture, and minimised to one line
 * (tap it). Layout is saved with useSetting, separately for phone-sized and wide screens.
 *
 * Position is stored as two fractions (fx, fy) of the free space, so a widget always stays inside the view whatever its
 * size or the screen shape: left = fx * (W - w), top = fy * (H - h). Widgets only react to their own pointer events and
 * stop them there, so dragging one never pans the image and a drag on the picture never moves one.
 */
export type HudId = 'guide' | 'hist' | 'mask' | 'focus' | 'flipbar' | 'mount'
/** The ids a saved layout may name; any other (Recording, Status, Still exposure, Buffer: removed in ADR 0078) is dropped. */
const KNOWN: HudId[] = ['guide', 'hist', 'mask', 'focus', 'flipbar', 'mount']
interface W { on: boolean; fx: number; fy: number; min: boolean }
type Layout = Record<HudId, W>

export const HUD_ITEMS: { id: HudId; label: string; short: string; when: string }[] = [
  { id: 'guide', get label() { return tx('hud.guiding_error') }, get short() { return tx('hud.guiding') }, get when() { return tx('hud.shows_while_tracking') } },
  { id: 'hist', get label() { return tx('hud.histogram') }, get short() { return tx('hud.histogram') }, when: '' },
  { id: 'mask', get label() { return tx('hud.prominence_mask_size') }, get short() { return tx('hud.mask_size_2') }, get when() { return tx('hud.shows_with_the_prominence_view') } },
  { id: 'focus', get label() { return tx('hud.focus_score') }, get short() { return tx('hud.focus_score') }, get when() { return tx('hud.shows_with_focus_assist') } },
  { id: 'mount', get label() { return tx('hud.mount_position_and_meridian') }, get short() { return tx('hud.mount_position') }, get when() { return tx('hud.shows_while_a_mount_reports') } },
]

/** Corners and edges, so nothing sits over the middle of the picture by default. Phones start with none. */
const defaults = (on: boolean): Layout => ({
  guide: { on, fx: 0, fy: 0, min: false },
  hist: { on: false, fx: 0, fy: 0.3, min: false },
  // each in its own place: the mask slider over the (masked) disc, the focus score under the top-left widget
  // wide: over the disc, which the mask blacks out anyway. Phones: right-hand column, the focus score in the left-hand one,
  // so the two can never overlap whatever height the picture has
  mask: { on: true, fx: on ? 0.5 : 1, fy: on ? 0.5 : 0.51, min: false },
  focus: { on: true, fx: 0, fy: on ? 0.22 : 0.3, min: !on }, // phones: a one-line score, tap for the graph
  // the one Meridian flip overlay (the dots, then the steps in a card): low in the middle on wide screens, under the fps chip on phones (the picture is the only
  // place it can be; it stays inside the picture, so it never covers the Sun's controls or the Start strip)
  flipbar: { on: true, fx: 0.5, fy: on ? 0.85 : 0.2, min: true }, // wide: clear of the vitals strip along the bottom edge
  // wide screens: top right (the guiding graph is top left, the status strip top middle). Phones: bottom left, as the one-line meridian countdown (tap for the rest): the top row is the status strip's, and the recording and buffer widgets that would use the bottom are off on phones
  mount: { on: true, fx: on ? 1 : 0, fy: on ? 0 : 1, min: !on },
})

const small = () => typeof matchMedia === 'function' && matchMedia(tx('hud.max_width_699px_max_height')).matches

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
  const get = (id: HudId): W => ({ ...def[id], ...layout[id], ...(id === 'flipbar' ? { on: true } : {}) }) // the flip pill is not a widget: no saved layout switches it off
  const clean = (l: Layout): Layout => Object.fromEntries(Object.entries(l).filter(([k]) => (KNOWN as string[]).includes(k))) as Layout
  const patch = (id: HudId, p: Partial<W>) => setLayout(clean({ ...layout, [id]: { ...get(id), ...p } }))
  return { get, toggle: (id) => patch(id, { on: !get(id).on }), move: (id, fx, fy) => patch(id, { fx, fy }), setMin: (id, min) => patch(id, { min }), reset: () => { setLayout(defaults(!phone)); setOpacity(0.8) }, opacity, setOpacity }
}

const clamp = (v: number) => Math.max(0, Math.min(1, v))

/** The widget moved last keeps the place it was given; the others make way. */
let lastMoved: HudId | null = null

/** Keeps the widgets clear of each other, of the chips and of the picture's own labels (hudPlace.ts). */
function useClearPlaces() {
  const layer = useRef<HTMLDivElement>(null)
  const run = useRef(() => {})
  run.current = () => {
    const el = layer.current
    if (!el) return
    const L = el.getBoundingClientRect()
    const all = [...el.querySelectorAll<HTMLElement>(':scope > .hud-w')].filter((x) => !x.dataset.drag)
    all.sort((a, b) => Number(b.dataset.hud === lastMoved) - Number(a.dataset.hud === lastMoved))
    const boxes = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)].map((x) => x.getBoundingClientRect()).filter((r) => r.width > 0 && r.height > 0)
      .map((r) => ({ x: r.left - L.left, y: r.top - L.top, w: r.width, h: r.height }))
    const fixed = boxes('.chips-wrap .chip-item, .live-tools, .vitals, .hud-layer > .hud-w[data-drag]')
    const wanted = all.map((x) => {
      const w = x.offsetWidth, h = x.offsetHeight
      return { x: parseFloat(x.style.getPropertyValue('--fx')) * Math.max(0, L.width - w), y: parseFloat(x.style.getPropertyValue('--fy')) * Math.max(0, L.height - h), w, h }
    })
    place(L.width, L.height, wanted, fixed, boxes('.live .hud')).forEach((p, i) => {
      all[i].style.setProperty('--dx', `${Math.round(p.x - wanted[i].x)}px`)
      all[i].style.setProperty('--dy', `${Math.round(p.y - wanted[i].y)}px`)
    })
  }
  useLayoutEffect(() => { run.current() })
  // what changes without this layer drawing again: its size, a widget's size, a chip that comes or goes
  useEffect(() => {
    let frame = 0
    const later = () => { cancelAnimationFrame(frame); frame = requestAnimationFrame(() => run.current()) }
    const size = new ResizeObserver(later)
    const watch = () => { const el = layer.current; size.disconnect(); if (el) { size.observe(el); for (const c of el.children) size.observe(c) } later() }
    const tree = new MutationObserver(watch)
    tree.observe(document.querySelector('.app') ?? document.body, { childList: true, subtree: true })
    watch()
    return () => { cancelAnimationFrame(frame); size.disconnect(); tree.disconnect() }
  }, [])
  return layer
}

export function Widget({ id, label, w, api, mini, children, onTap, testId, ariaLabel, expanded, className, attrs }: { id: HudId; label: string; w: W; api: HudApi; mini: ReactNode; children?: ReactNode; /** a tap does this instead of minimising (the flip overlay opens its card) */ onTap?: () => void; testId?: string; ariaLabel?: string; expanded?: boolean; className?: string; attrs?: Record<string, string | number> }) {
  const ref = useRef<HTMLDivElement>(null)
  const drag = useRef<{ sx: number; sy: number; left: number; top: number; rx: number; ry: number; moved: boolean; fx: number; fy: number } | null>(null)
  const setVars = (fx: number, fy: number) => { ref.current?.style.setProperty('--fx', String(fx)); ref.current?.style.setProperty('--fy', String(fy)) }
  const down = (e: PointerEvent) => {
    e.stopPropagation()
    if ((e.target as Element).closest?.('[data-nodrag]')) return // a button inside the widget (the flip's close) is not the widget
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
    if (!d.moved) { // from here on the finger decides the place: the offset that kept it clear is dropped
      d.moved = true
      ref.current!.dataset.drag = '1'
      ref.current!.style.setProperty('--dx', '0px'); ref.current!.style.setProperty('--dy', '0px')
    }
    d.fx = d.rx > 0 ? clamp((d.left + dx) / d.rx) : 0
    d.fy = d.ry > 0 ? clamp((d.top + dy) / d.ry) : 0
    setVars(d.fx, d.fy)
  }
  const up = (e: PointerEvent) => {
    const d = drag.current
    drag.current = null
    if (!d) return
    e.stopPropagation()
    delete ref.current!.dataset.drag
    if (d.moved) lastMoved = id
    if (d.moved) api.move(id, d.fx, d.fy)
    else if (onTap) onTap()
    else api.setMin(id, !w.min)
  }
  const cancel = () => { drag.current = null; delete ref.current!.dataset.drag; setVars(w.fx, w.fy) }
  const key = (e: KeyboardEvent) => {
    if (e.target !== e.currentTarget) return // a key on a button inside it is that button's
    const step = 0.05
    const d: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }
    if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (onTap) onTap(); else api.setMin(id, !w.min) }
    else if (d[e.key]) { e.preventDefault(); lastMoved = id; api.move(id, clamp(w.fx + d[e.key][0]), clamp(w.fy + d[e.key][1])) }
  }
  return (
    <div
      ref={ref}
      data-hud={id}
      className={`hud-w ${w.min ? 'min' : ''}${className ? ` ${className}` : ''}`}
      data-testid={testId}
      {...attrs}
      style={{ '--fx': w.fx, '--fy': w.fy } as React.CSSProperties}
      role="button"
      tabIndex={0}
      aria-expanded={expanded ?? !w.min}
      aria-label={ariaLabel ?? `${label} overlay. Tap to ${w.min ? 'expand' : 'minimise'}, drag or use arrow keys to move.`}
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
  if (v.length < 2) return <div className="spark-empty">{tx('hud.collecting')}</div>
  const max = Math.max(1, ...v)
  const pts = v.map((y, i) => `${((i / 85) * 100).toFixed(1)},${(26 - (y / max) * 24).toFixed(1)}`).join(' ')
  return (
    <svg className="spark" viewBox="0 0 100 28" preserveAspectRatio="none" role="img" aria-label={tx('hud.guiding_error_over_the_last', { max: max.toFixed(1) })}>
      <polyline points={pts} fill="none" stroke="#62e38f" strokeWidth="1.6" vectorEffect="non-scaling-stroke" />
    </svg>
  )
}

export function HudLayer({ status, api }: { status: Status | null; api: HudApi; previewFps?: number }) {
  const errHist = useErrorHistory(status)
  const hold = useHold(status)
  const layer = useClearPlaces()
  const cam = status?.camera
  const c = status?.capture
  if (!status || !cam || !c) return null
  const g = status.guiding
  const t = status.tracking
  const tracking = !!t || g.state !== 'off'
  const out: ReactNode[] = []
  const w = (id: HudId) => api.get(id)

  if (w('guide').on && tracking) {
    const lost = !!t?.lost
    const holdWord = hold.ok ? tx('hud.holding') : hold.state === 'off_target' ? tx('hud.off_target') : hold.state === 'dead_reckoning' ? tx('hud.dead_reckoning') : hold.state === 'paused' ? tx('hud.paused') : tx('hud.lost_2')
    const holdTone = hold.ok ? 'ok' : hold.bad ? 'bad' : 'warn'
    const label = lost && g.state !== 'guiding' ? tx('hud.lost_2') : g.state === 'guiding' ? holdWord : g.state === 'calibrating' ? tx('hud.calibrating') : t ? tx('hud.tracking_mode', { mode: t.mode }) : tx('hud.idle_2')
    const errPx = g.error_px?.toFixed(1) ?? '–'
    out.push(
      <Widget key="guide" id="guide" label={tx('hud.guiding')} w={w('guide')} api={api}
        mini={<span className={lost ? 'bad-text' : ''}>{g.state === 'guiding' ? <><ToneIcon tone={holdTone} size={12} /> {holdWord} <b className="cv">{errPx}</b> px</> : lost ? tx('hud.lost') : label}</span>}>
        {g.state === 'guiding'
          ? <div className={hold.bad ? 'hud-lost' : ''}><ToneIcon tone={holdTone} size={14} /> <b>{holdWord}</b> <b className="cv">{errPx}</b> <span className="cl">{tx('hud.px_error_averaged')}</span></div>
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
      <Widget key="hist" id="hist" label={tx('hud.histogram')} w={w('hist')} api={api}
        mini={<span className={clipped ? 'bad-text' : ''}>{clipped ? <>{tx('hud.clip')}{' '}<b className="cv">{clipWord}</b></> : tx('hud.no_clipping')}</span>}>
 <span className="cl">{tx('hud.histogram')}</span>
        <HistPlot className="hud-hist" bins={cam.histogram} rgb={cam.histogram_rgb} saturatedRgb={cam.saturated_rgb} clipped={clipped} planet={status?.profile === 'planet'} hidden />
        <div className={clipped ? 'bad-text' : 'ok'}>{clipped ? tx('hud.clipping_clipword', { clipWord }) : tx('hud.no_clipping')}</div>
      </Widget>,
    )
  }
  const hidden = typeof document !== 'undefined' && !!document.querySelector('.app[data-full]') // Hide controls: no status bar, so show it
  const pt = status.mount?.pointing
  if ((w('mount').on || hidden) && pt) {
    const mer = meridianText(status)
    const m = pt.minutes_to_meridian
    out.push(
      <Widget key="mount" id="mount" label={tx('hud.mount_position')} w={w('mount')} api={api}
        mini={m != null ? <span className={mer?.tone === 'warn' ? 'bad-text' : ''}>{tx('hud.meridian')}{' '}<b className="cv">{m < 0 ? '\u2212' : ''}{Math.abs(m) >= 90 ? `${(Math.abs(m) / 60).toFixed(1)} h` : tx('hud.value_min', { value: Math.round(Math.abs(m)) })}</b></span> : <span>{tx('hud.ra')}{' '}<b className="cv">{hms(pt.ra_hours)}</b></span>}>
        <dl className="hud-grid">
          <dt>{tx('hud.ra')}</dt><dd><b>{hms(pt.ra_hours)}</b></dd>
          <dt>{tx('hud.dec')}</dt><dd><b>{dms(pt.dec_deg)}</b></dd>
          {pt.altitude_deg != null && pt.azimuth_deg != null && <><dt>{tx('hud.alt_az')}</dt><dd><b>{pt.altitude_deg.toFixed(0)}°</b> / <b>{azDeg(pt.azimuth_deg)}°</b></dd></>}
          {m != null && <><dt>{tx('hud.meridian')}</dt><dd className={mer?.tone === 'warn' ? 'bad-text' : ''}>{m >= 0 ? tx('hud.in') : tx('hud.passed')}<b>{spanText(m)}</b></dd></>}
        </dl>
      </Widget>,
    )
  }
  if (w('flipbar').on) out.push(<FlipOverlay key="flipbar" status={status} w={w('flipbar')} api={api} />)
  const corona = status.coronagraph
  if (w('mask').on && corona?.enabled) {
    const pct = Math.round(corona.scale * 100)
    out.push(
      <Widget key="mask" id="mask" label={tx('hud.prominence_mask_size')} w={w('mask')} api={api}
        mini={<span>{tx('hud.mask')}{' '}<b className="cv">{pct}%</b></span>}>
        <div>{rich('hud.mask_size')}{' '}<b className="cv">{pct}%</b> <span className="cl">{tx('hud.of_the_disc')}</span></div>
        <input type="range" className="mask-range" aria-label={tx('hud.prominence_mask_size')} min={0.9} max={1.2} step={0.005} value={corona.scale}
          onPointerDown={(e) => e.stopPropagation()} onPointerUp={(e) => e.stopPropagation()} onPointerMove={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}
          onChange={(e) => callApi('PUT', '/coronagraph', { enabled: true, scale: parseFloat(e.target.value) }).catch((e) => reportError(e, tx('hud.changing_the_mask_size')))} />
      </Widget>,
    )
  }
  if (w('focus').on && status.focus?.enabled) {
    out.push(
      <Widget key="focus" id="focus" label={tx('hud.focus_score')} w={w('focus')} api={api}
        mini={<span>{tx('hud.focus')}{' '}<b className="cv">{status.focus.lucky != null ? status.focus.lucky.toFixed(2) : '…'}</b></span>}>
        <FocusBody status={status} />
      </Widget>,
    )
  }
  return <div ref={layer} className="hud-layer" style={{ '--hud-a': api.opacity } as React.CSSProperties}>{out}</div>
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
      <p className="hint-text">{tx('hud.drag_to_move_tap_to')}</p>
      <div className="btnrow tight">
        <button type="button" className="grow" onClick={api.reset}>{tx('hud.reset_layout')}</button>
        <button type="button" className="grow" onClick={onClose}>{tx('hud.done')}</button>
      </div>
    </div>
  )
}

/** One transparency for every widget and card on the stage. */
export function TransparencySlider({ api }: { api: HudApi }) {
  return (
    <div className="ctl"><div className="ctl-head"><label htmlFor="hud-op">{tx('hud.overlay_opacity')}</label><output htmlFor="hud-op" className="ctl-val">{Math.round(api.opacity * 100)}%</output></div>
      <input id="hud-op" type="range" min={0.25} max={1} step={0.05} value={api.opacity} onChange={(e) => api.setOpacity(parseFloat(e.target.value))} aria-describedby="hud-op-note" />
      <p className="hint-text" id="hud-op-note">{tx('hud.applies_to_the_widgets_and')}</p></div>
  )
}
