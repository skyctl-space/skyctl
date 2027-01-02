import { countRender } from './renderCount'
import { MutableRefObject, useCallback, useEffect, useRef, useState } from 'react'
import type { Status } from '../api'
import { t } from '../i18n'
import { BodyLook, bodiesFrom, boxNow, centreAltAz, centreFor, Covered, fieldRect, LayerDef, lstDeg, julianDay, mountPoint, skyTheme, suggestion } from './mapLogic'
import { applyKnobs, hostKnobs } from './hostKnobs'
import { colourTiles, deepPack, loadSkyview, Located, tilePath } from './skyviewAssets'

/**
 * The map in the Sky sheet (milestone I6): the wrapper around the pinned `<sky-view>` component. The component draws; this file hands it what the BOX says
 * (its site and clock, the Sun, Moon and planets it computed, where the mount points) and reports a tap as a SUGGESTION: the sheet turns it into the same
 * selection a search pick makes, and Go to still goes through the card and the server. The map never moves the mount. A call into the component that throws
 * is caught here (a bad value never stops the sheet), and a map that cannot start leaves search, lists and Go to working.
 */

interface SkyViewEl extends HTMLElement {
  ready: Promise<unknown>
  theme: string
  density?: number
  dataSource: ((path: string, pack?: 'deep') => Promise<ArrayBuffer>) | null
  viewMode: 'horizon' | 'sky'
  layers: Record<string, boolean | number | null>
  layerDefs: LayerDef[]
  bodies: unknown[] | null
  readonly packInfo: PackInfo | null
  addSurvey(def: { id: number; order_min: number; order_max: number; tile_w: number }, source: (order: number, npix: number) => Promise<Blob | null>): void
  setSite(latDeg: number, lstDeg: number): void
  setEpochJd(jd: number): void
  setView(raDeg: number, decDeg: number, fovDeg: number): void
  setViewAltAz(altDeg: number, azDeg: number, fovDeg: number): void
  getView(): { ra_deg: number; dec_deg: number; fov_deg: number }
  selectHostId(id: string): boolean
  hostPosition(id: string): [number, number] | null
  precess(ra: number, dec: number, toDate?: boolean): [number, number]
  getState(): { w: number; h: number; theme: string }
  setTime(time: number): void
  clearTime(): void
  setFrame(raDeg: number, decDeg: number): void
  clearFrame(): void
  setUserObjects(list: { id: string; name: string; ra_deg: number; dec_deg: number }[]): void
  setList(list: { ids: string[]; path?: boolean; next?: number | null }): void
  setMarkers(list: { id: string; object?: string; label?: string; state?: 'planned' | 'running' | 'done' | 'skipped'; selected?: boolean }[]): void
}
interface SkyViewClass { coordsReady?: () => Promise<void>; scrubOffset?: (pos: number) => number; scrubPosition?: (s: number) => number }
export interface PackInfo { notice: string; pack_version: string; sources: { id: string; name: string; spdx: string; attribution: string; url: string; non_commercial: boolean }[] }

/** What the sheet may ask of the map. */
export interface MapApi {
  zoom(factor: number): void
  recentre(): void
  layerDefs(): LayerDef[]
  packInfo(): PackInfo | null
  /** the time slider's track: seconds from the box's clock for a position -1..1 (skyview's own maths; a straight line of three days until it is loaded) */
  scrubOffset(pos: number): number
  /** the Frame button: the camera's field on the selected object (and the view on it), or back on the mount when it already is */
  frame(): void
}

/** The plan's targets on the map: host ids in plan order, the path between them, the one that is next; `own` are the person's own objects among them (the map knows no `user:` id until it is told where it is). */
export interface MapList { ids: string[]; path: boolean; next: number | null; own: { id: string; name: string; ra_deg: number; dec_deg: number }[] }

/** A target marker of the plan (skyview `setMarkers`): `id` is the plan target's own id, `object` the host id the map looks up. */
export interface MapMarker { id: string; object: string; label: string; state: 'planned' | 'running' | 'done' | 'skipped'; selected?: boolean }

export type MapState = 'loading' | 'ready' | 'failed'
const MIN_FOV = 0.5, MAX_FOV = 180

/** Without a field (no optics, camera or frame) the component's own default box must not be drawn: the field layers go off. */
const withField = (l: Record<string, boolean | number | null>, has: boolean) => (has ? l : { ...l, fov: false, fov_compass: false })

const safe = <T,>(f: () => T): T | undefined => { try { return f() } catch (e) { console.warn('sky map:', (e as Error)?.message ?? e); return undefined } }

export function SkyMap({ status, theme, selectedId, covered, layers, timeOffset, apiRef, onSuggest, onState, onWidth, onFramed, start = 'selected', list, markers, onMarker, fieldAngle, slow = false, detail = 'auto', onDetail, fixed }: {
  /** a still picture of one place, north up (the Frame screen): the sky view at this centre and width, no horizon, no following of the selection */
  fixed?: { ra_deg: number; dec_deg: number; fov_deg: number }
  status: Status | null
  /** the app's theme (`data-theme`) */
  theme: string
  selectedId: string | null
  covered: Covered
  /** the person's layer changes (only what differs from the component's defaults), and `mag_limit` (a number, or null for automatic) in slow mode */
  layers: Record<string, boolean | number | null>
  /** seconds the map's time is from the box's clock (the time slider); 0 is live */
  timeOffset: number
  apiRef: MutableRefObject<MapApi | null>
  onSuggest: (id: string) => void
  onState: (s: MapState) => void
  onWidth?: (deg: number) => void
  /** the field was put on the selected object (true) or back on the mount (false) */
  onFramed?: (on: boolean) => void
  /** where the view starts and what a selection zooms to: the selected object as it is, or the camera's field at three times its larger side (the Frame view) */
  start?: 'selected' | 'framing'
  /** the plan's targets, numbered, with the path (view `plan`) */
  list?: MapList | null
  /** the plan's targets as target markers: numbered, by state, the selected one with brackets; a tap on one is `onMarker(id)` (the host decides what it means) */
  markers?: MapMarker[] | null
  onMarker?: (id: string) => void
  /** the sky angle of a framing being drafted: the field is drawn at it (the Frame tab) */
  fieldAngle?: number | null
  /** slow mode is on (Safari without its JIT): the draws are capped (hostKnobs) */
  slow?: boolean
  /** the component's own `detail` attribute (auto, low, off) and what it tells when it lowers or raises how finely it draws */
  detail?: 'auto' | 'low' | 'off'
  onDetail?: (lowered: boolean) => void
}) {
  const host = useRef<HTMLDivElement>(null)
  const elRef = useRef<SkyViewEl | null>(null)
  const [state, setState] = useState<MapState>('loading')
  const [attempt, setAttempt] = useState(0)
  countRender('SkyMap')
  const latest = useRef({ status, covered, selectedId, layers, timeOffset, onSuggest, onMarker, onWidth, onFramed, start, slow, fixed, detail, onDetail })
  latest.current = { status, covered, selectedId, layers, timeOffset, onSuggest, onMarker, onWidth, onFramed, start, slow, fixed, detail, onDetail }
  const deepBase = useRef<string | null>(null)
  const framed = useRef(false)
  const timed = useRef(false) // the component has a time of its own set (the slider is off the present)
  const clock = useRef<{ serverMs?: number; at: number }>({ at: 0 })
  const placed = useRef(false)
  const loc = useRef<Located | null>(null)
  const set = useCallback((s: MapState) => { setState(s); onState(s) }, [onState])

  // the box's clock: the last time it reported and when this page received it, never the phone's own clock
  useEffect(() => { clock.current = { serverMs: status?.server_time_unix_ms, at: performance.now() } }, [status?.server_time_unix_ms])

  const centreOn = useCallback((id: string | null, fovWanted?: number) => {
    const el = elRef.current
    if (!el || !id) return
    safe(() => {
      el.selectHostId(id)
      const pos = el.hostPosition(id)
      if (!pos) return
      const v = el.getView()
      const fov = Math.min(Math.max(fovWanted ?? v.fov_deg, MIN_FOV), 30)
      const width = el.getBoundingClientRect().width
      const site = latest.current.status?.site, now = boxNow(clock.current.serverMs, clock.current.at, performance.now())
      if (site && now != null) {
        const [ra, dec] = el.precess(pos[0], pos[1], true)
        const c = centreAltAz(ra, dec, site.latitude, lstDeg(now, site.longitude), latest.current.covered, width, fov)
        el.setViewAltAz(c.alt, c.az, fov)
      } else {
        const c = centreFor(pos[0], pos[1], latest.current.covered, width, fov)
        el.setView(c.ra, c.dec, fov)
      }
    })
  }, [])

  const home = useCallback(() => {
    const el = elRef.current
    const s = latest.current.status?.site
    if (!el || !s) return
    safe(() => el.setViewAltAz(45, s.latitude >= 0 ? 180 : 0, 90))
  }, [])

  /** the zoom a selection gets in this view: the Frame view shows the field at three times its larger side; the others keep the zoom */
  const selFov = useCallback(() => {
    const fr = latest.current.start === 'framing' ? fieldRect(latest.current.status) : null
    return fr ? Math.max(fr.w, fr.h) * 3 : undefined
  }, [])
  /** the first view and the re-centre: the selected object, else (the Frame view) the mount, else the horizon to the south */
  const place = useCallback(() => {
    const el = elRef.current
    const id = latest.current.selectedId
    if (id) { centreOn(id, selFov()); return }
    const mp = mountPoint(latest.current.status)
    if (el && mp && latest.current.start === 'framing') {
      const fr = fieldRect(latest.current.status)
      safe(() => { const [ra, dec] = el.precess(mp.ra, mp.dec, false); el.setView(ra, dec, Math.min(Math.max(fr ? Math.max(fr.w, fr.h) * 3 : el.getView().fov_deg, MIN_FOV), 30)) })
      return
    }
    home()
  }, [centreOn, home, selFov])

  // starts the component (once per attempt)
  useEffect(() => {
    let dead = false
    const box = host.current
    if (!box) return
    set('loading')
    const gl = document.createElement('canvas').getContext('webgl2')
    if (!gl) { set('failed'); return }
    ;(async () => {
      const at = await loadSkyview()
      if (dead) return
      loc.current = at; mountSet.current = null
      const el = document.createElement('sky-view') as SkyViewEl
      el.setAttribute('role', 'img')
      el.setAttribute('aria-label', t('sky.map.label'))
      el.setAttribute('list-label', t('sky.map.list'))
      el.setAttribute('cardinals', [t('sky.map.n'), t('sky.map.e'), t('sky.map.s'), t('sky.map.w')].join(','))
      deepBase.current = null
      el.dataSource = async (path, pack) => {
        if (/(^|\/)\.\.(\/|$)/.test(path) || path.startsWith('/')) throw new Error('bad path')
        const base = pack === 'deep' ? deepBase.current : at.pack
        if (!base) throw new Error('no deep pack')
        const r = await fetch(base + path)
        if (!r.ok) throw new Error(`pack ${r.status}`)
        return r.arrayBuffer()
      }
      el.theme = skyTheme(document.documentElement.dataset.theme)
      applyKnobs(el, hostKnobs(window.matchMedia('(max-width: 700px)').matches, latest.current.slow))
      el.setAttribute('detail', latest.current.detail ?? 'auto')
      el.addEventListener('sky-detail', ((e: CustomEvent) => latest.current.onDetail?.(e.detail?.lowered === true)) as EventListener)
      el.setAttribute('density', window.matchMedia('(max-width: 700px)').matches ? '1.3' : '1')
      el.addEventListener('sky-tap', ((e: CustomEvent) => { const id = suggestion(e.detail); if (id) latest.current.onSuggest(id) }) as EventListener)
      el.addEventListener('sky-marker', ((e: CustomEvent) => { const id = e.detail?.id; if (typeof id === 'string') latest.current.onMarker?.(id) }) as EventListener)
      el.addEventListener('sky-view', ((e: CustomEvent) => { const f = Number(e.detail?.fov_deg); if (Number.isFinite(f)) latest.current.onWidth?.(f) }) as EventListener)
      const packed = new Promise<void>((ok, no) => { el.addEventListener('sky-pack', () => ok(), { once: true }); el.addEventListener('sky-pack-error', () => no(new Error('pack')), { once: true }) })
      el.setAttribute('pack-base', at.pack) // the box's own data, read through dataSource above (never a URL from data)
      el.addEventListener('sky-error', ((e: CustomEvent) => console.warn('sky map frame:', e.detail?.message)) as EventListener)
      box.replaceChildren(el)
      elRef.current = el
      await Promise.race([Promise.all([el.ready, packed]), new Promise((_, no) => window.setTimeout(() => no(new Error('timeout')), 20000))])
      if (dead) return
      await safe(() => (el.constructor as unknown as SkyViewClass).coordsReady?.())
      if (dead) return
      safe(() => { el.layers = withField(latest.current.layers, !!fieldRect(latest.current.status)) })
      // the DSS2 colour tiles the package carries (read from the box, never from the internet); a box without them keeps the pack's own all-sky picture
      void colourTiles(at).then((c) => {
        if (!c || dead) return
        safe(() => el.addSurvey({ id: 1, order_min: c.order_min, order_max: c.order_max, tile_w: c.tile_w }, async (order, npix) => {
          const r = await fetch(c.base + tilePath(order, npix)).catch(() => null)
          return r && r.ok ? r.blob() : null
        }))
      }).catch(() => { /* no colour tiles: the map is the same without them */ })
      // the deep stars the package carries: the component reads them once, the first time the field is under 3 degrees; a box without them draws the base pack's stars
      void deepPack(at).then((d) => {
        if (!d || dead) return
        deepBase.current = d
        safe(() => el.setAttribute('pack-deep', d))
      }).catch(() => { /* no deep stars: the map is the same without them */ })
      placed.current = false
      set('ready')
    })().catch((e) => { console.warn('sky map did not start:', (e as Error)?.message ?? e); if (!dead) set('failed') })
    return () => { dead = true; elRef.current = null; placed.current = false; box.replaceChildren() }
  }, [attempt, set])

  // the sheet's handle on the map
  useEffect(() => {
    apiRef.current = {
      zoom: (f) => { const el = elRef.current; if (el) safe(() => { const v = el.getView(); el.setView(v.ra_deg, v.dec_deg, Math.min(MAX_FOV, Math.max(MIN_FOV, v.fov_deg * f))) }) },
      recentre: () => place(),
      layerDefs: () => safe(() => elRef.current?.layerDefs ?? []) ?? [],
      packInfo: () => safe(() => elRef.current?.packInfo ?? null) ?? null,
      scrubOffset: (pos) => safe(() => { const f = (elRef.current?.constructor as unknown as SkyViewClass | undefined)?.scrubOffset; return f ? f(pos) : undefined })?? pos * 3 * 86400,
      frame: () => {
        const el = elRef.current, id = latest.current.selectedId
        if (!el) return
        safe(() => {
          if (framed.current || !id) { el.clearFrame(); framed.current = false; latest.current.onFramed?.(false); return }
          const pos = el.hostPosition(id)
          if (!pos) return
          el.setFrame(pos[0], pos[1])
          framed.current = true
          latest.current.onFramed?.(true)
          const fr = fieldRect(latest.current.status)
          centreOn(id, fr ? Math.max(fr.w, fr.h) * 3 : undefined)
        })
      },
    }
    return () => { apiRef.current = null }
  }, [apiRef, centreOn, home, place])

  // the app's theme, and a change of it
  useEffect(() => {
    const apply = () => { const el = elRef.current; if (el) safe(() => { el.theme = skyTheme(document.documentElement.dataset.theme) }) }
    apply()
    const mo = new MutationObserver(apply)
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
    return () => mo.disconnect()
  }, [theme, state])

  // site and time from the box, every second while the map is open
  useEffect(() => {
    if (state !== 'ready') return
    const tick = () => {
      const el = elRef.current, site = latest.current.status?.site
      const now = boxNow(clock.current.serverMs, clock.current.at, performance.now())
      if (!el || now == null) return
      safe(() => {
        const at = now + latest.current.timeOffset * 1000 // the slider moves the map's time, never the mount's
        el.setEpochJd(julianDay(at))
        if (latest.current.fixed) {
          if (site) el.setSite(site.latitude, lstDeg(at, site.longitude))
          if (el.viewMode !== 'sky') el.viewMode = 'sky'
          if (!placed.current) { placed.current = true; const v = latest.current.fixed; el.setView(v.ra_deg, v.dec_deg, v.fov_deg) }
        } else if (site) {
          el.setSite(site.latitude, lstDeg(at, site.longitude))
          if (el.viewMode !== 'horizon') el.viewMode = 'horizon'
          if (!placed.current) { placed.current = true; place() }
        } else if (!placed.current) placed.current = true
      })
    }
    tick()
    const id = window.setInterval(tick, 1000)
    return () => window.clearInterval(id)
  }, [state, place])

  // the time slider: the component draws the sky (and the bodies it computes) for the time; back at the present it forgets the time and the box's bodies return
  useEffect(() => {
    const el = elRef.current
    if (state !== 'ready' || !el) return
    safe(() => {
      const now = boxNow(clock.current.serverMs, clock.current.at, performance.now())
      if (timeOffset !== 0 && now != null) { timed.current = true; el.setTime(now + timeOffset * 1000); el.bodies = null } else if (timed.current) { timed.current = false; el.clearTime(); applyBodies() }
    })
  }, [state, timeOffset]) // eslint-disable-line react-hooks/exhaustive-deps

  // the Sun, Moon and planets the box computed
  const bodiesKey = JSON.stringify([status?.sky_sun, status?.sky_targets])
  const applyBodies = () => {
    const el = elRef.current
    if (!el || latest.current.timeOffset !== 0) return // while the slider is off the present the component computes them for its time
    safe(() => {
      // the pictures' phase and bright-limb angle: the component's own tables for the box's clock; positions stay the box's
      const now = boxNow(clock.current.serverMs, clock.current.at, performance.now())
      const site = latest.current.status?.site
      const looks: Record<string, BodyLook> = {}
      if (now != null) {
        const cls = el.constructor as unknown as { bodiesAt?: (ms: number, place?: { lat_deg: number; lon_deg: number } | null) => { name: string; image?: string; phase?: number; limb_deg?: number }[] }
        for (const b of safe(() => cls.bodiesAt?.(now, site ? { lat_deg: site.latitude, lon_deg: site.longitude } : null)) ?? []) if (b.image) looks[b.image] = { phase: b.phase, limb_deg: b.limb_deg }
      }
      el.bodies = bodiesFrom(latest.current.status, t('sky.map.sun'), looks)
    })
  }
  useEffect(() => { if (state === 'ready') applyBodies() }, [state, bodiesKey]) // eslint-disable-line react-hooks/exhaustive-deps

  // the mount's crosshair (J2000 degrees; the mount reports of date)
  const mp = mountPoint(status)
  const mountSet = useRef<{ ra: number; dec: number } | null>(null)
  useEffect(() => {
    const el = elRef.current
    if (state !== 'ready' || !el) return
    safe(() => {
      if (!mp) { el.removeAttribute('mount'); mountSet.current = null; return }
      // a tracking mount's reading moves a little every second: the crosshair is redrawn only when it moved by more than 0.01 degree
      const was = mountSet.current
      if (was && Math.abs(was.ra - mp.ra) * Math.cos(mp.dec * Math.PI / 180) < 0.01 && Math.abs(was.dec - mp.dec) < 0.01) return
      mountSet.current = { ra: mp.ra, dec: mp.dec }
      const [ra, dec] = el.precess(mp.ra, mp.dec, false)
      el.setAttribute('mount', `${ra.toFixed(4)},${dec.toFixed(4)}`)
    })
  }, [state, mp?.ra, mp?.dec]) // eslint-disable-line react-hooks/exhaustive-deps

  // the camera's field around the crosshair, from the optics and the frame (never the component's default box)
  const fr = fieldRect(status, fieldAngle)
  const frKey = fr ? `${fr.w.toFixed(5)},${fr.h.toFixed(5)},${fr.rot.toFixed(2)}` : ''
  useEffect(() => {
    const el = elRef.current
    if (state !== 'ready' || !el) return
    safe(() => {
      if (frKey) el.setAttribute('fov-rect', frKey)
      el.layers = withField(latest.current.layers, !!frKey)
    })
  }, [state, frKey])

  // another object was picked: the field goes back to the mount (it was framed on the one before)
  useEffect(() => { const el = elRef.current; if (framed.current && el) { framed.current = false; safe(() => el.clearFrame()); latest.current.onFramed?.(false) } }, [selectedId])

  useEffect(() => {
    const el = elRef.current
    if (state === 'ready' && el && fixed) safe(() => { el.viewMode = 'sky'; el.setView(fixed.ra_deg, fixed.dec_deg, fixed.fov_deg) })
  }, [state, fixed?.ra_deg, fixed?.dec_deg, fixed?.fov_deg]) // eslint-disable-line react-hooks/exhaustive-deps

  // the selection: the same id the card shows
  useEffect(() => { if (state === 'ready' && !latest.current.fixed) centreOn(selectedId, selFov()) }, [state, selectedId, centreOn, selFov])

  // the panel changed height (a card opened, the handle was used): the selected object goes to the middle of what still shows
  useEffect(() => { if (state === 'ready' && latest.current.selectedId && !latest.current.fixed) centreOn(latest.current.selectedId) }, [state, covered.top, covered.bottom, covered.right, centreOn])

  // the plan's own objects are told to the component (the markers name them by id); the numbers and states are the markers' (below), not the observation list's
  const listKey = list ? JSON.stringify([list.ids, list.path, list.next, list.own]) : ''
  useEffect(() => {
    const el = elRef.current
    if (state !== 'ready' || !el || !list) return
    safe(() => { el.setUserObjects(list.own) })
  }, [state, listKey]) // eslint-disable-line react-hooks/exhaustive-deps

  // the plan's targets as markers (numbered, by state): the component keeps what it was told, so a change is told again; `[]` clears them
  const markersKey = markers ? JSON.stringify(markers) : ''
  useEffect(() => {
    const el = elRef.current
    if (state !== 'ready' || !el || !markers) return
    safe(() => { el.setMarkers(markers) })
  }, [state, markersKey]) // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => { const el = elRef.current; if (state === 'ready' && el) el.setAttribute('detail', detail) }, [state, detail])
  // slow mode comes and goes after the map started (the probe takes a moment, the person can switch it)
  useEffect(() => { const el = elRef.current; if (state === 'ready' && el) applyKnobs(el, hostKnobs(window.matchMedia('(max-width: 700px)').matches, slow)) }, [state, slow])

  // the person's layer changes
  const layersKey = JSON.stringify(layers)
  useEffect(() => { const el = elRef.current; if (state === 'ready' && el) safe(() => { el.layers = withField(layers, !!fieldRect(latest.current.status)) }) }, [state, layersKey]) // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <div className="sky-map" data-testid="sky-map" data-state={state} data-list={state === 'ready' && list ? list.ids.join(' ') : undefined} data-markers={state === 'ready' && markers ? JSON.stringify(markers.map((m) => [m.label, m.state, !!m.selected])) : undefined}>
      <div className="sky-map-host" ref={host} />
      {state === 'loading' && <div className="sky-map-note" role="status" data-testid="sky-map-loading"><i className="sky-map-bar" aria-hidden="true" /><span>{t('sky.map.loading')}</span></div>}
      {state === 'failed' && (
        <div className="sky-map-note needs" role="status" data-testid="sky-map-failed">
          <b>{t('sky.map.failed_title')}</b><p>{t('sky.map.failed_text')}</p>
          <div className="btnrow"><button type="button" onClick={() => setAttempt((n) => n + 1)}>{t('sky.map.retry')}</button></div>
        </div>
      )}
    </div>
  )
}


