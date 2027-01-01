import { useCallback, useEffect, useRef, useState } from 'react'
import { Term } from '../components/Term'
import { createPortal } from 'react-dom'
import type { Status } from '../api'
import { t } from '../i18n'
import { LayersSheet } from './Layers'
import { objectCard } from './skyApi'
import { Covered, fieldRect, layerChanges } from './mapLogic'
import { MapApi, MapList, MapMarker, MapState, SkyMap } from './SkyMap'
import { SkyStrip, type StripMode } from './SkyStrip'
import { isSun, profileOf } from '../profile'
import { setMapOffset, useMapLabel, useMapOffset } from './mapTime'
import { VIEWS, ViewId, viewDefs, viewLayers } from './views'
import { detailAttr, useSlowMode } from './jitProbe'
import { useStarOffset } from './starDensity'

/**
 * The map and its tools row (Layers, the time bar, the width label, zoom, Frame, re-centre), for every place the map is drawn (docs/project/deep-sky/sky-map.md).
 * It knows nothing of panels, stores or routes: it takes props and calls back. What differs per place is `VIEWS[view]` (views.ts), nothing else branches on the view.
 * It draws as siblings: the host's wrapper (`.sky-mapwrap` in the sheet, `.ds-map` in a panel) is the positioned box, and measures what it covers.
 */

/** The map's width in degrees changes on every frame of a pinch: it goes to the one small label that shows it (a subscription), never through the host's state. */
function makeWidthBus() {
  let value: number | null = null
  const subs = new Set<() => void>()
  let raf = 0
  return {
    get: () => value,
    emit: (deg: number) => {
      value = deg
      if (raf) return
      raf = requestAnimationFrame(() => { raf = 0; subs.forEach((f) => f()) })
    },
    sub: (f: () => void) => { subs.add(f); return () => { subs.delete(f) } },
  }
}
type WidthBus = ReturnType<typeof makeWidthBus>
function SkyWidth({ bus }: { bus: WidthBus }) {
  const [fov, setFov] = useState<number | null>(bus.get())
  useEffect(() => { setFov(bus.get()); return bus.sub(() => setFov(bus.get())) }, [bus])
  if (fov == null) return null
  return <span className="sky-width" data-testid="sky-width" aria-live="off">{t('sky.map.width', { deg: fov < 10 ? fov.toFixed(1) : String(Math.round(fov)) })}</span>
}

/** Where the person's layer changes are kept (only what differs from the view's defaults). */
export interface LayerStore { get(): Record<string, boolean>; set(changes: Record<string, boolean>): void }

export interface SkyMapViewProps {
  view: ViewId
  status: Status | null
  theme: string
  selectedId: string | null
  /** a tap's suggestion; the profile says whether it is passed on */
  onSelect: (id: string) => void
  /** what the host lays over the map, so "centre" lands in the part that shows */
  covered: Covered
  layerStore: LayerStore
  /** the Layers list is open (the host decides where it shows: `layersSlot`, else a pop-over on the map) */
  layersOpen: boolean
  onLayersOpen: (open: boolean) => void
  layersSlot?: HTMLElement | null
  /** the list shows in `layersSlot` (the sheet's panel), even before the slot exists */
  layersInSlot?: boolean
  /** the tools row is not drawn (the sheet while a search is typed) */
  hideTools?: boolean
  /** a phone: the actions are greyed with their reason (select, zoom and Layers stay) */
  phone?: boolean
  /** a video recording runs (`skyHeld`): new searches wait (ADR 0072) */
  recording?: boolean
  /** the plan's targets (only a view whose profile draws them uses it) */
  list?: MapList | null
  /** the plan's targets as target markers (only a view whose profile draws them uses it), and a tap on one */
  markers?: MapMarker[] | null
  onMarker?: (id: string) => void
  /** the Frame tab's draft angle: the field is drawn at it */
  fieldAngle?: number | null
}

/** Where the guide explains slow mode (docs/guide/sky.md). */
export const SLOW_HELP_URL = 'https://github.com/skyctl-space/skyctl/blob/main/docs/guide/sky.md#slow-mode'

/** The lower-detail chip shows once per visit (page load): closed, or shown once, it stays away until the page is loaded again. */
let detailChipDone = false

export function SkyMapView({ view, status, theme, selectedId, onSelect, covered, layerStore, layersOpen, onLayersOpen, layersSlot, layersInSlot, hideTools, phone, recording, list, markers, onMarker, fieldAngle }: SkyMapViewProps) {
  const profile = VIEWS[view]
  const mapApi = useRef<MapApi | null>(null)
  const [mapState, setMapState] = useState<MapState>('loading')
  const timeOffset = useMapOffset() // one store: the strip, Coming up and the object card all move and read the map's time
  const mapWhy = useMapLabel()
  const setTimeOffset = useCallback((s: number) => setMapOffset(s), [])
  useEffect(() => () => setMapOffset(0), [])
  const [framed, setFramed] = useState(false)
  const [widthBus] = useState(makeWidthBus)
  const [choice, setChoice] = useState<Record<string, boolean>>(() => layerStore.get())
  const { slow, setting } = useSlowMode()
  const starOffset = useStarOffset()
  const [slowShut, setSlowShut] = useState(false) // the chip is closed for this visit; the mode stays
  const [lowered, setLowered] = useState(false) // the component lowered how finely it draws (sky-detail)
  const [detailShut, setDetailShut] = useState(detailChipDone)
  const wasSlow = useRef(false)
  if (slow) wasSlow.current = true
  const slowMode = slow ? 'on' : wasSlow.current ? 'back' : 'off'
  const stripMode: StripMode = view !== 'sheet' ? 'deep' : isSun(profileOf(status)) ? 'sun' : 'night'
  const hasField = !!fieldRect(status)
  const actions = !(phone && profile.readOnlyOnPhone)

  const changeLayer = (id: string, on: boolean) => {
    const next = { ...choice, [id]: on }
    setChoice(next)
    layerStore.set(layerChanges(viewDefs(view, mapApi.current?.layerDefs() ?? [], slow), next))
  }
  // a tap may land on a star the map draws and the box has no card for: that selects nothing, like the empty sky, never an error card
  const tapped = useRef(0)
  const suggest = useCallback((id: string) => {
    if (!profile.tapSelects) return
    const mine = ++tapped.current
    void objectCard(id, new AbortController().signal).then((r) => { if (tapped.current === mine && !(!r.ok && r.problem.kind === 'not_found')) onSelect(id) })
  }, [profile.tapSelects, onSelect])

  // the Frame view puts the field on the selected target at the start and on every new selection
  useEffect(() => {
    if (mapState === 'ready' && profile.framePressed && selectedId && hasField && actions) mapApi.current?.frame()
  }, [mapState, selectedId, hasField, profile.framePressed, actions])

  const layers = (
    <LayersSheet defs={viewDefs(view, mapApi.current?.layerDefs() ?? [], slow)} state={choice} onChange={changeLayer} onClose={() => onLayersOpen(false)} />
  )
  const frameLabel = !actions ? t('sky.map.frame_phone') : !hasField ? t('sky.map.frame_needs') : framed ? t('sky.map.frame_back') : t('sky.map.frame')
  return (
    <>
      <SkyMap status={status} theme={theme} selectedId={selectedId} covered={covered} layers={viewLayers(view, choice, slowMode, starOffset)} timeOffset={timeOffset} onFramed={setFramed} apiRef={mapApi}
        onSuggest={suggest} onState={setMapState} onWidth={widthBus.emit} start={profile.start === 'framing' ? 'framing' : 'selected'} list={profile.planList ? list : null} markers={profile.planList ? markers : null} onMarker={onMarker} fieldAngle={fieldAngle} slow={slow}
        detail={detailAttr(setting)} onDetail={(l) => { setLowered(l); if (l) detailChipDone = true }} />
      {slow && !slowShut && (
        <div className="sky-slow-chip" role="status" data-testid="sky-slow-chip">
          <span>{setting === 'always' ? t('sky.map.slow_chip_chosen') : t('sky.map.slow_chip')}</span>
          <a href={SLOW_HELP_URL} target="_blank" rel="noopener noreferrer">{t('sky.map.slow_help')}</a>
          <button type="button" onClick={() => setSlowShut(true)} aria-label={t('sky.map.slow_close')} data-testid="sky-slow-close">×</button>
        </div>
      )}
      {lowered && !detailShut && !slow && (
        <div className="sky-slow-chip" role="status" data-testid="sky-detail-chip">
          <span>{t('sky.map.detail_chip')}</span>
          <a href={SLOW_HELP_URL} target="_blank" rel="noopener noreferrer">{t('sky.map.detail_why')}</a>
          <button type="button" onClick={() => setDetailShut(true)} aria-label={t('sky.map.slow_close')} data-testid="sky-detail-close">×</button>
        </div>
      )}
      {mapWhy && timeOffset !== 0 && (
        <div className="sky-slow-chip sky-when-chip" role="status" data-testid="sky-when-chip">
          <span>{t('coming.chip', { what: mapWhy })}</span>
          <button type="button" className="sky-when-back" onClick={() => setMapOffset(0)} data-testid="sky-when-back">{t('coming.back')}</button>
        </div>
      )}
      {profile.waitsChip && recording && <div className="sky-map-chip" role="status" data-testid="sky-map-waits">{t('sky.map.waits_chip')}</div>}
      {!hideTools && (
        <div className="sky-tools" data-testid="sky-tools" data-view={view}>
          <div className="sky-tools-left">
            <button type="button" className="sky-layers-btn" onClick={() => onLayersOpen(!layersOpen)} aria-expanded={layersOpen} data-tour="sky-layers" data-testid="sky-layers-open">
              <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M10 3l7 3.5-7 3.5-7-3.5zM3 10l7 3.5 7-3.5M3 13.5L10 17l7-3.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" /></svg>
              <span>{t('sky.layers.button')}</span>
            </button>
            <Term id="sky-layers"><></></Term>
          </div>
          {mapState === 'ready' && profile.timeBar && <SkyStrip mode={stripMode} status={status} selectedId={selectedId} onOffset={setTimeOffset} />}
          {mapState === 'ready' && (
            <div className="sky-tools-right">
              <SkyWidth bus={widthBus} />
              <button type="button" className="sky-tool" onClick={() => mapApi.current?.zoom(1 / 1.6)} aria-label={t('sky.map.zoom_in')} data-testid="sky-zoom-in"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
              <button type="button" className="sky-tool" onClick={() => mapApi.current?.zoom(1.6)} aria-label={t('sky.map.zoom_out')} data-testid="sky-zoom-out"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><path d="M3 8h10" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
              {profile.frameButton && (
                <button type="button" className="sky-tool" onClick={() => mapApi.current?.frame()} disabled={!hasField || !actions} aria-pressed={framed} aria-label={frameLabel} title={!hasField || !actions ? frameLabel : undefined} data-testid="sky-frame"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><path d="M2 5V2h3M11 2h3v3M14 11v3h-3M5 14H2v-3" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" /><rect x="5.5" y="5.5" width="5" height="5" rx="1" fill="none" stroke="currentColor" strokeWidth="1.4" /></svg></button>
              )}
              {profile.frameButton && actions && !hasField && <p className="sky-frame-why" data-testid="sky-frame-why">{t('sky.map.frame_needs_short')}</p>}
              <button type="button" className="sky-tool" onClick={() => mapApi.current?.recentre()} aria-label={t('sky.map.recentre')} data-testid="sky-recentre"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><circle cx="8" cy="8" r="3.2" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M8 1v3M8 12v3M1 8h3M12 8h3" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" /></svg></button>
            </div>
          )}
          {layersOpen && !layersInSlot && <div className="sky-layers-pop" data-testid="sky-layers-pop">{layers}</div>}
        </div>
      )}
      {layersOpen && layersSlot && createPortal(layers, layersSlot)}
    </>
  )
}
