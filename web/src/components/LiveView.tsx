import { eclipseShape } from '../eclipseShape'
import React, { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { useStretch } from '../stretch'
import { api, Status, reportError } from '../api'
import { Display, cssFilter } from '../display'
import { HudLayer, WidgetsPanel, useHudLayout } from './Hud'
import { noun, profileOf, why } from '../profile'
import { useCard, openCard } from '../pictureCard'
import { DisplayCard } from './DisplayCard'
import { PictureCard } from './PictureCard'
import { RegionSelect } from './RegionSelect'
import { RegionApi, regionWhy } from './RegionPanel'
import { regionLabel } from '../region'
import { SolveOverlay } from './SolveOverlay'
import { CollimOverlay } from './CollimOverlay'
import { NamesSvg, NamesChips, NamesCard, useNames } from './NamesOverlay'
import { GotoCard } from './GotoCard'
import { SlewPad } from './SlewPad'
import { FocusCard } from './FocusCard'
import { RotatorCard } from './RotatorCard'
import { PowerOutputsCard } from './PowerOutputsCard'
import { getFramingMarker, subscribeFramingMarker } from '../flipTimeline'
import { FilterWheelCard } from './FilterWheelCard'
import { PlanetHelperCard } from './PlanetHelperCard'
import { FlatCoverCard } from './FlatCoverCard'
import { Rail } from './Rail'
import { Vitals } from './Vitals'
import { FlipPill } from './FlipTimeline'
import type { StorageInfo } from '../api'
import type { TabId } from './StatusStrip'
import { Stage } from './Stage'
import { StatsPill } from './StatsPill'
import { t as tx, rich } from '../i18n'

/** Live image (MJPEG) with display filters, zoom/pan and a measurement overlay in frame-pixel coordinates. */
function WidgetsCard({ hud }: { hud: ReturnType<typeof useHudLayout> }) {
  const [open, , closeIt] = useCard('widgets')
  if (!open) return null
  return <PictureCard id="widgets" title={tx('liveview.widgets')} label={tx('liveview.overlay_widgets')} testId="widgets-card" home="right" onClose={closeIt}><WidgetsPanel api={hud} onClose={closeIt} /></PictureCard>
}

export function LiveView({ storage, goto, status, display, setDisplay, resetDisplay, anchorPick, onPicked, region, openMore }: { storage?: StorageInfo | null; goto?: (t: TabId) => void; openMore?: (focus: string) => void; status: Status | null; display: Display; setDisplay: (p: Partial<Display>) => void; resetDisplay: () => void; anchorPick: boolean; onPicked: () => void; region: RegionApi }) {
  const [stretch, setStretch] = useStretch()
  const box = useRef<HTMLDivElement>(null)
  const inner = useRef<HTMLDivElement>(null)
  const drag = useRef<{ x: number; y: number; px: number; py: number; moved: boolean } | null>(null)
  const [, force] = useState(0)
  // Safari drops the MJPEG connection while the page is in the background (the picture turns into a "?" icon): open it again when the page
  // comes back, when the network does, and after an error (with a growing pause, so a server that is down is not hammered)
  const [streamTry, setStreamTry] = useState(0)
  // this page's name for its view, so the server can say what rate it is getting (the stats on the picture)
  const [viewId] = useState(() => Math.random().toString(36).slice(2, 12))
  const errors = useRef(0)
  useEffect(() => {
    const reopen = () => { if (document.visibilityState !== 'hidden') setStreamTry((n) => n + 1) }
    document.addEventListener('visibilitychange', reopen)
    window.addEventListener('pageshow', reopen)
    window.addEventListener('online', reopen)
    return () => { document.removeEventListener('visibilitychange', reopen); window.removeEventListener('pageshow', reopen); window.removeEventListener('online', reopen) }
  }, [])
  useEffect(() => () => window.clearTimeout(retryTimer.current), [])
  const retryTimer = useRef(0)
  const cam = status?.camera
  const t = status?.tracking
  const g = status?.guiding
  const sun = status?.sun
  const occ = status?.occluder ?? null
  const shape = sun && occ ? eclipseShape({ x: sun.pos.x, y: sun.pos.y, r: sun.radius }, occ) : ({ kind: 'none' } as const)
  const d = display
  const hud = useHudLayout()
  const names = useNames(status, d.names && d.overlays)
  const selecting = region.active
  // Issue #81: after a flip that turned the mount over, turn the picture (and its frame-coordinate overlays) back,
  // when the option is on. Display only; while choosing a region the picture stays as the sensor sees it, so the
  // selection is in sensor coordinates.
  const marker = useSyncExternalStore(subscribeFramingMarker, getFramingMarker)
  const flipRot =!!status?.flip_rotation?.active && !!status?.flip_rotation?.rotate_live && !selecting
  // choosing a region needs the picture as it is: no zoom or pan to move the sensor under the selection
  useEffect(() => { if (selecting) setDisplay({ zoom: 1, panX: 0, panY: 0 }) }, [selecting]) // eslint-disable-line react-hooks/exhaustive-deps

  const clampPan = (zoom: number, px: number, py: number) => {
    const r = box.current!.getBoundingClientRect()
    const mx = (r.width * (zoom - 1)) / 2, my = (r.height * (zoom - 1)) / 2
    return { panX: Math.max(-mx, Math.min(mx, px)), panY: Math.max(-my, Math.min(my, py)) }
  }
  const onWheel = (e: React.WheelEvent) => {
    if (selecting) return
    const zoom = Math.max(1, Math.min(8, d.zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15)))
    setDisplay({ zoom, ...clampPan(zoom, d.panX, d.panY) })
  }
  const onDown = (e: React.PointerEvent) => { if (selecting) return; drag.current = { x: e.clientX, y: e.clientY, px: d.panX, py: d.panY, moved: false } }
  const onMove = (e: React.PointerEvent) => {
    const s = drag.current
    if (!s || d.zoom <= 1 || selecting) return
    const dx = e.clientX - s.x, dy = e.clientY - s.y
    if (Math.abs(dx) + Math.abs(dy) > 3) s.moved = true
    setDisplay(clampPan(d.zoom, s.px + dx, s.py + dy))
  }
  const onUp = async (e: React.PointerEvent) => {
    const s = drag.current
    drag.current = null
    if (!s || s.moved || !anchorPick || !cam) return
    const r = inner.current!.getBoundingClientRect() // already includes zoom/pan
    let x = ((e.clientX - r.left) / r.width) * cam.width
    let y = ((e.clientY - r.top) / r.height) * cam.height
    if (flipRot) { x = cam.width - x; y = cam.height - y } // the picture is turned: the tap is in sensor coordinates
    onPicked()
    try { await api('POST', '/tracking/start', { mode: 'anchor', x, y }) } catch (err) { reportError(err, tx('liveview.tracking_the_feature')) }
  }

  const rail = (
    <Rail status={status} zoom={d.zoom}
      zoomIn={() => { const zoom = Math.min(8, d.zoom * 1.5); setDisplay({ zoom, ...(box.current ? clampPan(zoom, d.panX, d.panY) : {}) }) }}
      zoomOut={() => { const zoom = Math.max(1, d.zoom / 1.5); setDisplay({ zoom, ...(box.current ? clampPan(zoom, d.panX, d.panY) : {}) }) }}
      stretch={stretch} toggleStretch={() => setStretch(!stretch)}
      prominence={{ on: !!status?.coronagraph?.enabled, why: (!status?.sun && !status?.coronagraph?.enabled) ? (why(profileOf(status), 'corona') ?? tx('liveview.it_needs_the_sun_in')) : why(profileOf(status), 'corona'), toggle: () => api('PUT', '/coronagraph', { enabled: !status?.coronagraph?.enabled, scale: status?.coronagraph?.scale ?? 1.03 }).catch((e) => reportError(e, tx('liveview.prominence_view'))) }}
      overlays={d.overlays} toggleOverlays={() => setDisplay({ overlays: !d.overlays })}
      region={{ why: regionWhy(status), start: region.start }} />
  )
  const widgetsCard = <><WidgetsCard hud={hud} /><DisplayCard status={status} display={display} setDisplay={setDisplay} reset={resetDisplay} /><NamesCard status={status} names={names} /></>
  const cards = <><Stage opacity={hud.opacity}>{!!cam && !selecting && <HudLayer status={status} api={hud} previewFps={d.fps} />}<SolveOverlay status={status} /><GotoCard status={status} openMore={openMore} /><SlewPad status={status} /><FocusCard status={status} /><RotatorCard status={status} /><FilterWheelCard status={status} /><PlanetHelperCard status={status} /><FlatCoverCard status={status} /><PowerOutputsCard status={status} />{widgetsCard}</Stage></>
  if (!cam) return <div className="live-row">{rail}<div className="live-main"><div className="placeholder"><div>{rich('liveview.no_camera_open')}<br />{tx('liveview.open_a_camera_to_see', { status: noun(profileOf(status)) })}</div></div>{cards}</div></div>
  const W = cam.width, H = cam.height
  const stroke = Math.max(1.5, W / 500) / d.zoom
  const cx = W / 2, cy = H / 2


  const matrix = (r: number, gc: number, b: number) => `${r} 0 0 0 0  ${gc} 0 0 0 0  ${b} 0 0 0 0  0 0 0 1 0`
  const hint = d.zoom > 1 ? `${d.zoom.toFixed(1)}×` : ''

  return (
    <>
    <div className="live-row">
    {!selecting && rail}
    <div className="live-main">
    <div className="live-wrap" style={{ '--ar': W / H } as React.CSSProperties}>
    <div ref={box} className={`live ${anchorPick ? 'pick' : ''}`}
      onWheel={onWheel} onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onDoubleClick={() => { if (!selecting) setDisplay({ zoom: 1, panX: 0, panY: 0 }) }}>
      <svg width="0" height="0" style={{ position: 'absolute' }}>
        <filter id="rf-gamma" colorInterpolationFilters="sRGB">
          <feComponentTransfer>
            <feFuncR type="gamma" exponent={1 / d.gamma} /><feFuncG type="gamma" exponent={1 / d.gamma} /><feFuncB type="gamma" exponent={1 / d.gamma} />
          </feComponentTransfer>
        </filter>
        <filter id="rf-tint-none"><feColorMatrix type="matrix" values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 1 0" /></filter>
        <filter id="rf-tint-orange" colorInterpolationFilters="sRGB"><feColorMatrix type="matrix" values={matrix(1, 0.5, 0.08)} /></filter>
        <filter id="rf-tint-red" colorInterpolationFilters="sRGB"><feColorMatrix type="matrix" values={matrix(1, 0.12, 0.05)} /></filter>
      </svg>
      <div ref={inner} className="zoomed" style={{ transform: tx('liveview.translate_panx_px_pany_px', { panX: d.panX, panY: d.panY, zoom: d.zoom }) }}>
        <img src={`/stream.mjpg?fps=${d.fps}&view=${viewId}${streamTry ? `&r=${streamTry}` : ''}`} alt={tx('liveview.live_view')} draggable={false} style={{ filter: cssFilter(d), transform: flipRot ? 'rotate(180deg)' : undefined }}
          onLoad={() => { errors.current = 0; force((n) => n + 1) }}
          onError={() => { window.clearTimeout(retryTimer.current); errors.current += 1; retryTimer.current = window.setTimeout(() => setStreamTry((n) => n + 1), Math.min(10000, 800 * 2 ** Math.min(errors.current, 4))) }} />
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio={tx('liveview.xmidymid_meet')} style={d.overlays ? undefined : { display: 'none' }}>
          <g fill="none" strokeWidth={stroke} transform={flipRot ? tx('liveview.rotate_180_cx_cy', { cx, cy }) : undefined}>
            {d.grid && <path stroke="#ff3b30" opacity={0.4} d={`M${W / 3} 0V${H}M${(2 * W) / 3} 0V${H}M0 ${H / 3}H${W}M0 ${(2 * H) / 3}H${W}`} />}
            {d.rings > 0 && (
              <g stroke="#ff3b30" opacity={0.9}>
                {Array.from({ length: d.rings }, (_, i) => <circle key={i} cx={cx} cy={cy} r={((i + 1) / d.rings) * (d.ringSize / 100) * H} />)}
              </g>
            )}
            {d.crosshair && <path stroke="#ff3b30" opacity={0.7} d={`M0 ${cy}H${W}M${cx} 0V${H}`} />}
            {(d.sunOutline || d.sunCentre) && sun && (
              <g stroke="#22d3ee" strokeWidth={stroke * 1.6}>
                {d.sunOutline && (shape.kind === 'none' || shape.kind === 'annular'
                  ? <circle cx={sun.pos.x} cy={sun.pos.y} r={sun.radius} strokeDasharray={sun.partial ? `${stroke * 4} ${stroke * 4}` : undefined} />
                  // an eclipse: the whole disc dashed (where the Sun is, hidden part included), the lit part solid (its edge is the Sun's arc and the Moon's)
                  : <circle cx={sun.pos.x} cy={sun.pos.y} r={sun.radius} strokeDasharray={`${stroke * 2} ${stroke * 5}`} opacity={0.7} data-eclipse={shape.kind} />)}
                {d.sunOutline && shape.kind === 'cut' && <path d={shape.lit} data-lit="" />}
                {d.sunOutline && occ && shape.kind !== 'none' && <circle cx={occ.x} cy={occ.y} r={occ.r} stroke="#fb923c" strokeDasharray={occ.predicted ? `${stroke * 3} ${stroke * 3}` : undefined} data-moon={occ.predicted ? 'predicted' : 'measured'} />}
                {d.sunCentre && <circle cx={sun.pos.x} cy={sun.pos.y} r={stroke * 3} fill="#22d3ee" />}
                {d.sunCentre && Math.hypot(sun.pos.x - cx, sun.pos.y - cy) > H * 0.02 && (
                  <>
                    <defs><marker id="arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="#fb923c" /></marker></defs>
                    <line x1={sun.pos.x} y1={sun.pos.y} x2={cx} y2={cy} stroke="#fb923c" strokeWidth={stroke * 2} markerEnd="url(#arrow)" />
                  </>
                )}
              </g>
            )}
            {marker && (
              <g aria-hidden="true" data-testid="flip-framing" style={{ stroke: 'var(--warn)' }} strokeWidth={stroke * 2}>
                <circle cx={marker.x} cy={marker.y} r={H * 0.03} />
                <path d={`M${marker.x - H * 0.015} ${marker.y}h${H * 0.03}M${marker.x} ${marker.y - H * 0.015}v${H * 0.03}`} />
              </g>
            )}
            {g?.target && (
              <g stroke="#4ade80" strokeWidth={stroke * 1.6}>
                <circle cx={g.target[0]} cy={g.target[1]} r={W / 60} />
                <path d={`M${g.target[0] - W / 40} ${g.target[1]}h${W / 20}M${g.target[0]} ${g.target[1] - W / 40}v${W / 20}`} />
              </g>
            )}
            {t && (
              <g stroke={t.lost ? '#f87171' : '#fbbf24'} strokeWidth={stroke * 1.6}>
                {/* the tracked circle is the Sun outline (one model), so only the centre mark is drawn here */}
                {t.mode === 'anchor' && <rect x={t.x - 32} y={t.y - 32} width={64} height={64} />}
                <path d={`M${t.x - W / 50} ${t.y}h${W / 25}M${t.x} ${t.y - W / 50}v${W / 25}`} />
              </g>
            )}
          </g>
        </svg>
        <CollimOverlay status={status} W={W} H={H} />
        {d.overlays && <NamesSvg status={status} ans={names.ans} W={W} H={H} zoom={d.zoom} density={d.namesDensity} />}
      </div>
      {selecting && region.ready && region.sel && region.limits && region.sensor && (
        <RegionSelect rect={region.sel.rect} limits={region.limits} sensor={region.view ?? region.sensor} ratio={region.sel.ratio} onChange={region.update} onConfirm={region.apply} onCancel={region.cancel} />
      )}
      <div className="hud" data-testid="size-label">{status?.roi ? regionLabel({ x: status.roi.x, y: status.roi.y, w: status.roi.width, h: status.roi.height }, { w: status.roi.sensor_width, h: status.roi.sensor_height }, status.roi.limits, cam.binning ?? 1) : `${W}×${H}`}{hint && ` · ${hint}`}</div>
      {cam.manual_exposure && cam.picture_ready === false && (
        <div className="still-hint" role="status" data-testid="still-hint">
          <b>{cam.exposing ? tx('liveview.exposing') : tx('liveview.still_mode_nothing_exposed_yet')}</b>
          <span>{cam.exposing ? tx('liveview.the_picture_appears_here_when') : tx('liveview.the_camera_rests_until_you')}</span>
        </div>
      )}
      {!selecting && d.overlays && <NamesChips ans={names.ans} pick={names.pick} setPick={names.setPick} openNorth={() => openCard('names')} noDisc={!status?.sun} />}
      {!selecting && status && goto && <FlipPill status={status} goto={goto} />}
      {anchorPick && <div className="hint" role="status">{tx('liveview.tap_a_feature_sunspot_filament')}</div>}
    </div>
    </div>
    {!selecting && status && <StatsPill status={status} view={viewId} />}
    {!selecting && cards}
    </div>
    </div>
    {!selecting && status && goto && <Vitals status={status} storage={storage} goto={goto} />}
    </>
  )
}
