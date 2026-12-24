import { useEffect, useRef, useState } from 'react'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { t } from '../../i18n'
import { getSelection, setSelection, useSelection } from '../../shell/selection'
import { SkyMap, type MapApi } from '../../sky/SkyMap'
import { NOTHING, fieldRect } from '../../sky/mapLogic'
import { useCard } from '../../sky/skyCard'
import { showPlans, usePlans } from '../plan/api'
import { MosaicLayer } from './MosaicLayer'
import { turnOf, useLayoutOf } from './mosaicData'
import { useTheme } from '../useTheme'
import { chooseCell, normAngle, plannedOf, round1, setDraft, useCell, useDraft, type Framed } from './draft'
import '../target.css'
import { FramingBody } from './Card'
import './frame.css'

/**
 * The picture of Frame (`ds.framing`, the planning screens approved 2026-12-23): the sky around ONE target, north up, with your sensor drawn on it. Drag the frame to move
 * its centre, turn it by its knob; the card's fields are its twins. It is a still picture (no search, no panning) and nothing here moves the mount.
 */
/** Stable callbacks: the map restarts when `onState` changes identity. */
const NOOP = () => {}
const LAYERS = { fov: false, fov_compass: false, constellation_lines: false, constellation_names: false, observation_list: false, mount: false }

/** The frame's object: Frame's own selection, else what Targets works on, else the night's first target. */
export function useFrameObject(): string | null {
  const [selected] = useSelection('frame')
  const p = usePlans()
  const first = p.doc?.form.targets[0]?.object.id ?? null
  useEffect(() => { if (!getSelection('frame')) { const id = getSelection('plan') ?? first; if (id) setSelection('frame', id) } }, [first, selected])
  return selected
}

function Picture({ c }: { c: PanelCtx }) {
  const id = useFrameObject()
  const card = useCard(id)
  const p = usePlans()
  const theme = useTheme()
  const draft = useDraft()
  const api = useRef<MapApi | null>(null)
  const box = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState<{ w: number; h: number }>({ w: 600, h: 400 })
  const [zoom, setZoom] = useState(1)
  useEffect(() => { showPlans() }, [])
  useEffect(() => { setZoom(1); chooseCell(null) }, [id])
  const cell = useCell()
  useEffect(() => {
    const el = box.current
    if (!el) return
    const measure = () => { const r = el.getBoundingClientRect(); if (r.width > 50) setSize({ w: r.width, h: r.height }) }
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [card?.s])
  const o = card && card.s === 'ok' ? card.a.object : null
  const x = o ? p.doc?.form.targets.find((y) => y.object.id === o.id) ?? null : null
  const framed: Framed = draft && o && draft.id === o.id ? draft : plannedOf(x)
  const field = fieldRect(c.status)
  const mz = framed.mosaic
  // a grid laid for the draft's angle, else the angle the plan kept, else the camera's as the box reads it
  const laid = useLayoutOf(o && field && mz && o.ra_hours != null && o.dec_deg != null ? { ra_hours: o.ra_hours, dec_deg: o.dec_deg, angle: framed.angle ?? x?.framing?.mosaic?.sensor_angle_deg ?? null, east: framed.east, north: framed.north, mosaic: mz } : null,
    `${field?.w}|${field?.h}|${c.status?.rotator?.sky_pa_deg}|${c.status?.solve?.rotation_deg}`)
  const covered = laid ? Math.max(laid.layout.covered.width_deg, laid.layout.covered.height_deg * (size.w / Math.max(1, size.h))) : mz && field ? Math.max(field.w * mz.columns, field.h * mz.rows) : 0
  const base = Math.min(20, Math.max(1, mz && covered ? covered * 1.6 : field ? Math.max(field.w, field.h) * 2.6 : 5))
  const fov = Math.min(40, Math.max(0.5, base * zoom))
  const k = size.w / fov // pixels a degree
  const drag = useRef<{ kind: 'move' | 'turn'; x: number; y: number; from: Framed } | null>(null)
  const locked = c.phone || !o
  if (!id) return <p className="hint-text sky-empty" data-testid="frame-empty">{t('deepsky.frame.empty')}</p>
  if (!card || card.s === 'loading') return <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
  if (!o || o.ra_hours == null || o.dec_deg == null) return <p className="hint-text sky-empty" role="status">{t('deepsky.frame.no_object')}</p>
  const cx = size.w / 2 - (framed.east / 60) * k, cy = size.h / 2 - (framed.north / 60) * k
  const set = (f: Framed) => setDraft({ id: o.id, ...f })
  const cameraAt = c.status?.solve?.phase === 'solved' ? c.status.solve.rotation_deg : null
  const number = x && p.doc ? p.doc.form.targets.indexOf(x) + 1 : 0
  const turnKey = (e: React.KeyboardEvent) => { const d = e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? 1 : e.key === 'ArrowRight' || e.key === 'ArrowDown' ? -1 : 0; if (d) { e.preventDefault(); set({ ...framed, angle: normAngle((framed.angle ?? laid?.angle ?? 0) + d) }) } }
  const toggle = (key: string) => { if (!mz) return; const out = mz.off.includes(key) ? mz.off.filter((v) => v !== key) : [...mz.off, key].sort(); set({ ...framed, mosaic: { ...mz, off: out } }) }
  const down = (kind: 'move' | 'turn') => (e: React.PointerEvent) => {
    if (locked) return
    e.preventDefault(); e.stopPropagation()
    ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
    drag.current = { kind, x: e.clientX, y: e.clientY, from: framed }
  }
  const moved = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d) return
    if (d.kind === 'move') set({ ...d.from, east: round1(d.from.east - ((e.clientX - d.x) / k) * 60), north: round1(d.from.north - ((e.clientY - d.y) / k) * 60) })
    else {
      const r = box.current!.getBoundingClientRect()
      // north is up and east is left: the position angle runs counterclockwise on the screen
      const pa = (Math.atan2(-(e.clientX - r.left - cx), -(e.clientY - r.top - cy)) * 180) / Math.PI
      set({ ...d.from, angle: normAngle(Math.round(pa)) })
    }
  }
  const up = () => { drag.current = null }
  const key = (e: React.KeyboardEvent) => {
    if (locked) return
    const step = e.shiftKey ? 5 : 1
    const d = { ArrowLeft: [step, 0], ArrowRight: [-step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] }[e.key]
    if (!d) return
    e.preventDefault()
    set({ ...framed, east: round1(framed.east + d[0]), north: round1(framed.north + d[1]) })
  }
  return (
    <div className="frm-wrap" data-testid="frame-picture">
      <div className="frm-pic" ref={box}>
        <div className="frm-sky" aria-hidden="true">
          <SkyMap status={c.status} theme={theme} selectedId={o.id} covered={NOTHING} layers={LAYERS} timeOffset={0} apiRef={api} onSuggest={NOOP} onState={NOOP} fixed={{ ra_deg: o.ra_hours * 15, dec_deg: o.dec_deg, fov_deg: fov }} />
        </div>
        <span className="frm-chip frm-top">{t('frame.around', { name: o.name, deg: fov < 10 ? fov.toFixed(1) : String(Math.round(fov)) })}</span>
        {field && mz ? (laid && <MosaicLayer laid={laid} framed={framed} centre={{ ra_hours: o.ra_hours, dec_deg: o.dec_deg }} size={size} k={k} locked={locked} number={number} chosen={cell} onChoose={chooseCell} down={down} moved={moved} up={up} onKey={key} onTurnKey={turnKey} onToggle={toggle} />) : field ? (
          <svg className="frm-svg" viewBox={`0 0 ${size.w} ${size.h}`} onPointerMove={moved} onPointerUp={up} onPointerCancel={up}>
            <g transform={`translate(${cx} ${cy}) rotate(${-(framed.angle ?? 0)})`} data-testid="frame-sensor" data-east={framed.east} data-north={framed.north} data-angle={framed.angle ?? ''}>
              <rect className="frm-sensor" x={(-field.w * k) / 2} y={(-field.h * k) / 2} width={field.w * k} height={field.h * k} tabIndex={locked ? undefined : 0} role="button" aria-label={t('frame.sensor')} data-testid="frame-drag"
                onPointerDown={down('move')} onKeyDown={key} />
              <path className="frm-cross" d="M-9 0H9M0 -9V9" />
              {!locked && <>
                <line className="frm-stem" x1="0" x2="0" y1={(-field.h * k) / 2} y2={(-field.h * k) / 2 - 24} />
                <circle className="frm-knob" cx="0" cy={(-field.h * k) / 2 - 34} r="11" tabIndex={0} role="slider" aria-label={t('plan.card.angle')} aria-valuenow={framed.angle ?? 0} aria-valuemin={0} aria-valuemax={359} data-testid="frame-knob"
                  onPointerDown={down('turn')} onKeyDown={(e) => { const d = e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? 1 : e.key === 'ArrowRight' || e.key === 'ArrowDown' ? -1 : 0; if (d) { e.preventDefault(); set({ ...framed, angle: normAngle((framed.angle ?? 0) + d) }) } }} />
              </>}
            </g>
          </svg>
        ) : <p className="frm-chip frm-mid" data-testid="frame-no-optics">{t('deepsky.frame.no_optics')}</p>}
        <div className="frm-zoom">
          <button type="button" aria-label={t('sky.map.zoom_in')} data-testid="frame-zoom-in" onClick={() => setZoom((z) => z / 1.4)}>+</button>
          <button type="button" aria-label={t('sky.map.zoom_out')} data-testid="frame-zoom-out" onClick={() => setZoom((z) => z * 1.4)}>{'\u2212'}</button>
        </div>
        {field && !locked && <span className="frm-chip frm-bottom">{t(mz ? 'mosaic.hint' : 'frame.hint')}</span>}
        {mz && laid && !c.status?.rotator && cameraAt != null && turnOf(cameraAt, framed.angle ?? laid.angle) > 1 && <span className="frm-chip frm-warn" data-testid="frame-camera-angle">{t('mosaic.camera_at', { camera: String(Math.round(cameraAt)), mosaic: String(Math.round(framed.angle ?? laid.angle)) })}</span>}
        <span className="frm-compass" aria-hidden="true"><i>{t('sky.map.n')}</i><b>{t('sky.map.e')}</b></span>
      </div>
    </div>
  )
}

/** The card's title: which target, its number; the field's size stands in the header's tools. */
function Heading() {
  const id = useFrameObject()
  const card = useCard(id)
  const p = usePlans()
  const draft = useDraft()
  if (!card || card.s !== 'ok') return <>{t('deepsky.p_framing')}</>
  const n = p.doc ? p.doc.form.targets.findIndex((y) => y.object.id === card.a.object.id) + 1 : 0
  const mz = n > 0 ? (draft && draft.id === card.a.object.id ? draft.mosaic : plannedOf(p.doc!.form.targets[n - 1]).mosaic) : draft && draft.id === card.a.object.id ? draft.mosaic : null
  if (mz && n > 0) return <>{t('mosaic.title', { n: String(n), name: card.a.object.name, columns: String(mz.columns), rows: String(mz.rows) })}</>
  return <>{n > 0 ? t('frame.title_n', { n: String(n), name: card.a.object.name }) : t('frame.title', { name: card.a.object.name })}</>
}
function Tools({ c }: { c: PanelCtx }) {
  const field = fieldRect(c.status)
  const id = useFrameObject()
  const card = useCard(id)
  const p = usePlans()
  const draft = useDraft()
  const object = card && card.s === 'ok' ? card.a.object.id : null
  const mz = object && draft && draft.id === object ? draft.mosaic : plannedOf(p.doc?.form.targets.find((y) => y.object.id === object) ?? null).mosaic
  return field ? <span className="frm-optics" data-testid="frame-optics">{t(mz ? 'mosaic.each_field' : 'targets.your_field', { w: field.w.toFixed(1), h: field.h.toFixed(1) })}</span> : null
}

export const framePicture: Partial<PanelSpec> = {
  heading: () => <Heading />,
  header: (c) => <Tools c={c} />,
  data: { status: ['camera.*', 'optics.*', 'rotator', 'solve', 'mount.*', 'site', 'plan_run'] },
  actions: [],
  // an iPad held upright has no column: the framing's fields sit under the picture
  render: (c) => (c.size === 'tablet' && c.orientation === 'portrait' ? <div className="frm-portrait"><Picture c={c} /><div className="frm-under"><FramingBody c={c} /></div></div> : <Picture c={c} />),
}
