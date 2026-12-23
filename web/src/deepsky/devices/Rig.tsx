// Equipment as a drawing of the rig (approved visual design, visual/03, 04, 11, 12): each device is a callout on the part where it sits, with one state badge,
// one line and one meter. A callout chooses the device for the Inspector; nothing here sends a command.
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import type { Status } from '../../api'
import { Drawing } from '../../drawing/Drawing'
import { layout } from '../../drawing/layout'
import { ToneIcon } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { Icon } from '../../shell/icons'
import { filterTone } from '../monitor/data'
import { useBox } from './box'
import { useRigSpec, type RigSpec } from './rigSpec'
import { deviceState } from './state'
import type { RowId } from './Equipment'
import './rig.css'

/** The part of the drawing each callout points at. */
const PART: Partial<Record<RowId, string>> = { optics: 'optics', guide_camera: 'guide', rotator: 'rotator', filter_wheel: 'wheel', mount: 'mount', box: 'box', focuser: 'focuser', camera: 'camera' }
const ICON: Partial<Record<RowId, string>> = { optics: 'frame', guide_camera: 'monitor', rotator: 'theme', filter_wheel: 'review', mount: 'scopes', box: 'equipment', focuser: 'live', camera: 'live' }
/** Where each callout stands: four above, four below. The places stay whatever the telescope, so the eye learns one map; a side focuser and an OAG swap a few to keep the leader lines short. */
const PLACES = {
  behind: ['optics', 'guide_camera', 'rotator', 'filter_wheel', 'mount', 'box', 'focuser', 'camera'],
  oag: ['optics', 'rotator', 'guide_camera', 'filter_wheel', 'mount', 'box', 'focuser', 'camera'],
  side: ['camera', 'filter_wheel', 'rotator', 'guide_camera', 'mount', 'focuser', 'optics', 'box'],
} as const satisfies Record<string, readonly RowId[]>

export const drawingName = (r: RigSpec) => r.type === 'own' ? r.own || t('drawingform.own') : { refractor: t('drawingform.refractor'), sct: t('drawingform.sct'), maksutov: t('drawingform.maksutov'), newtonian: t('drawingform.newtonian') }[r.type]

/** The devices that are there, for the header's count (the box is one of them; the optics are not a device). */
export const deviceCount = (s: Status) => 1 + [s.camera, s.guide_camera, s.mount, s.focuser, s.filter_wheel, s.rotator, s.flat_cover].filter(Boolean).length

const Ring = ({ filters, now }: { filters: string[]; now: number | null }) => (
  <svg className="rig-wheel" viewBox="-10 -10 20 20" width="18" height="18" aria-hidden="true">
    {filters.slice(0, 12).map((f, i) => { const a = (i / Math.min(12, filters.length)) * 2 * Math.PI - Math.PI / 2; return <circle key={i} data-filter={filterTone(f) ?? undefined} className={i === now ? 'on' : ''} cx={7 * Math.cos(a)} cy={7 * Math.sin(a)} r={i === now ? 2.6 : 1.7} /> })}
  </svg>
)
const Dial = ({ deg }: { deg: number }) => (
  <svg className="rig-dial" viewBox="-10 -10 20 20" width="18" height="18" aria-hidden="true"><circle r="8" /><line x1="0" y1="0" x2={7.5 * Math.sin((deg * Math.PI) / 180)} y2={-7.5 * Math.cos((deg * Math.PI) / 180)} /></svg>
)
const Bar = ({ frac, warn }: { frac: number; warn: boolean }) => <span className={`rig-space${warn ? ' warn' : ''}`} aria-hidden="true"><i style={{ width: `${Math.round(Math.max(0.04, frac) * 100)}%` }} /></span>

interface Call { id: RowId; title: string; line: string; meter: ReactNode; ghost: boolean }

function calls(st: Status, rig: RigSpec, box: ReturnType<typeof useBox>): Partial<Record<RowId, Call>> {
  const out: Partial<Record<RowId, Call>> = {}
  const add = (id: RowId, title: string, there: boolean, line: string, meter: ReactNode) => { out[id] = { id, title, line: there ? line : t('deepsky.rig.tap_to_connect'), meter: there ? meter : null, ghost: !there } }
  const o = st.optics
  const ratio = rig.focal && rig.aperture ? rig.focal / rig.aperture : null
  out.optics = {
    id: 'optics', title: t('deepsky.rig.optics'), ghost: false, line: o?.setup?.active ?? t('deepsky.devices.no_setup'),
    meter: [rig.focal != null ? t('deepsky.rig.mm', { n: Math.round(rig.focal) }) : null, ratio ? t('deepsky.rig.fratio', { n: Number(ratio.toFixed(1)) }) : null, o?.scale_arcsec_per_px != null ? t('deepsky.rig.scale', { n: o.scale_arcsec_per_px.toFixed(2) }) : null].filter(Boolean).join(' · '),
  }
  const g = st.guide_camera
  const rms = st.guide?.state === 'guiding' ? st.guide.rms_arcsec : null
  add('guide_camera', t('deepsky.rig.guider'), !!g, g ? (rig.oag ? t('deepsky.rig.off_axis', { name: g.name }) : g.name) : '', g && (rms != null
    ? t('deepsky.rig.guide_rms', { rms: rms.toFixed(2), seconds: String(g.exposure_s) })
    : [g.scale_arcsec_px != null ? t('deepsky.rig.scale', { n: g.scale_arcsec_px.toFixed(2) }) : null, t('deepsky.devices.guide_seconds', { s: g.exposure_s }), g.gain != null ? t('deepsky.rig.gain', { n: Math.round(g.gain) }) : null].filter(Boolean).join(' · ')))
  const r = st.rotator
  // a rotator that is not there has no callout (ADR 0045): it is connected from the List
  if (r) add('rotator', t('deepsky.devices.rotator'), true, r.label ?? r.name, <><Dial deg={r.sky_pa_deg} />{t('deepsky.rig.sky_angle', { deg: r.sky_pa_deg.toFixed(1) })}</>)
  const w = st.filter_wheel
  add('filter_wheel', t('deepsky.rig.filters'), !!w, w ? t('deepsky.rig.slots', { name: w.name, count: w.slots }) : '', w && <><Ring filters={w.filters} now={w.position} /><span className="rig-cut">{w.filter ? t('deepsky.rig.filter_now', { filter: w.filter, all: w.filters.join(' ') }) : w.filters.join(' ')}</span></>)
  const m = st.mount
  const flip = m?.tracking ? m.pointing?.minutes_to_meridian : null
  add('mount', t('deepsky.devices.mount'), !!m, m ? m.info.replace(/ on \/dev\/\S+/, '') : '', m && [
    m.tracking ? t('deepsky.rig.tracking_on') : t('deepsky.rig.tracking_off'),
    flip != null && flip > 0 ? t('deepsky.rig.meridian_in', { minutes: Math.round(flip) }) : m.rate === 'sidereal' ? t('deepsky.rig.rate_star') : null,
  ].filter(Boolean).join(' · '))
  out.box = { id: 'box', title: t('deepsky.rig.box'), ghost: false, line: box?.where ?? t('deepsky.devices.unknown'), meter: box && <><Bar frac={box.used} warn={box.tight} /><span className="rig-cut">{box.line}</span></> }
  const f = st.focuser
  const hfr = st.star_focus?.phase === 'done' ? st.star_focus.best_hfr_px : null
  add('focuser', t('deepsky.devices.focuser'), !!f, f ? t('deepsky.rig.at', { name: f.name, position: f.position }) : '', f && [
    f.temperature_c != null ? t('deepsky.chip_temp', { temp: f.temperature_c.toFixed(1) }) : null,
    hfr != null ? t('deepsky.rig.af_done', { hfr: hfr.toFixed(1) }) : t('deepsky.rig.af_not_run'),
  ].filter(Boolean).join(' · '))
  const cam = st.camera
  const temp = cam?.temperature_c ?? cam?.cooler?.temp_c
  add('camera', t('deepsky.devices.camera'), !!cam, cam?.name ?? '', cam && (temp == null
    ? cam.cooler?.available && !cam.cooler.on ? t('deepsky.rig.cooler_off') : ''
    : cam.cooler?.on && cam.cooler.power_pct != null
      ? t('deepsky.mon.cooler', { temp: temp.toFixed(1), power: Math.round(cam.cooler.power_pct) })
      : t('deepsky.chip_temp', { temp: temp.toFixed(1) })))
  return out
}

/** The callout's height and the gap to the drawing, in CSS pixels (rig.css holds the same). */
const CH = 68, GAP = 6, SPACE = 14

export function Rig({ c, selected, pick }: { c: PanelCtx; selected: RowId; pick: (id: RowId) => void }) {
  const st = c.status!
  const rig = useRigSpec(st)
  const box = useBox(c)
  const ref = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState({ w: 0, h: 0 })
  useLayoutEffect(() => {
    const el = ref.current
    if (el) setSize({ w: el.clientWidth, h: el.clientHeight })
  }, [])
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  const { anchors, box: view } = useMemo(() => layout(rig.spec, { mode: rig.mode, devices: rig.devices }), [rig.spec, rig.mode, rig.devices.rotator, rig.devices.filterWheel, rig.devices.focuser])
  // the same "meet" fit and padding as <Drawing>, so a leader line ends on the part it names
  const [x, y, w, h] = view
  const pad = Math.max(w, h) * 0.015
  const top = CH + SPACE, height = Math.max(0, size.h - 2 * top)
  const k = Math.min(size.w / (w + 2 * pad), height / (h + 2 * pad))
  const at = ([ax, ay]: [number, number]): [number, number] => [(size.w - w * k) / 2 + (ax - x) * k, top + (height - h * k) / 2 + (ay - y) * k]
  const all = calls(st, rig, box)
  const places: readonly RowId[] = rig.spec.side_focuser ? PLACES.side : rig.oag ? PLACES.oag : PLACES.behind
  const col = (size.w - 3 * GAP) / 4
  const cover = anchors.cover ? at(anchors.cover) : null
  const fc = st.flat_cover
  return (
    <div className="rig" ref={ref} data-testid="eq-rig" data-drawing={rig.type}>
      <div className="rig-plot" style={{ top, height }}>
        <Drawing spec={rig.spec} mode={rig.mode} devices={rig.devices} selected={PART[selected] ?? (selected === 'flat_cover' ? 'cover' : undefined)} label={t('deepsky.rig.drawing_label', { drawing: drawingName(rig) })} />
      </div>
      <svg className="rig-leads" width={size.w} height={size.h} aria-hidden="true">
        {places.map((id, i) => {
          const anchor = anchors[PART[id]!]
          if (!all[id] || !anchor || size.w === 0) return null
          const [ax, ay] = at(anchor)
          return <g key={id} className={id === selected ? 'sel' : ''}><line x1={(i % 4) * (col + GAP) + col / 2} y1={i < 4 ? CH : size.h - CH} x2={ax} y2={ay} /><circle cx={ax} cy={ay} r="3.2" /></g>
        })}
      </svg>
      {places.map((id, i) => {
        const call = all[id]
        if (!call) return null
        const state = deviceState(id, st, !!box?.tight)
        return (
          <button key={id} type="button" className={`rig-co${id === selected ? ' on' : ''}${call.ghost ? ' ghost' : ''}`} data-testid={`eq-co-${id}`} aria-pressed={id === selected} onClick={() => pick(id)}
            style={{ left: (i % 4) * (col + GAP), ...(i < 4 ? { top: 0 } : { bottom: 0 }), width: col }}>
            <span className="rig-t"><Icon name={ICON[id]!} size={14} /><b>{call.title}</b>{state && <span className={`badge ${state.tone}`}><ToneIcon tone={state.tone} size={10} /> {t(state.key)}</span>}</span>
            <span className="rig-s">{call.line}</span>
            <span className="rig-m">{call.meter}</span>
          </button>
        )
      })}
      {cover && (
        <button type="button" className="rig-cover" data-testid="eq-co-flat_cover" aria-pressed={selected === 'flat_cover'} onClick={() => pick('flat_cover')} style={{ left: cover[0], top: cover[1] }}>
          {!fc ? t('deepsky.rig.no_cover') : fc.cap === 'closed' ? t('deepsky.rig.cover_closed') : fc.cap === 'open' ? t('deepsky.rig.cover_open') : t('deepsky.rig.cover_other')}
        </button>
      )}
    </div>
  )
}
