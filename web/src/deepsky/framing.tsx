import { useEffect, useMemo, useRef, useState } from 'react'
import type { PanelSpec } from '../shell/types'
import { t } from '../i18n'
import { useDeviceSetting } from '../shell/device'
import { goTo } from '../shell/route'
import { setSelection, useSelection } from '../shell/selection'
import { useSkyRoute } from '../sky/route'
import { SkyMapView, type LayerStore } from '../sky/SkyMapView'
import { ObjectCard, ProblemNote, useCard } from '../sky/skyCard'
import { NOTHING, type Covered } from '../sky/mapLogic'
import type { MapList } from '../sky/SkyMap'
import { startPlans, usePlans } from './plan/api'
import { MapSearch } from './MapSearch'
import { layerSettingKey, VIEWS, type ViewId } from '../sky/views'

/**
 * Sky map and framing (`ds.framing`): one panel in Plan and Frame, the Sky sheet's map with the profile of the workspace it is drawn in
 * (docs/project/deep-sky/sky-map.md). The map never moves the mount: a tap selects, and a Go to goes through the card and the server.
 * At most one map is mounted at a time: while the Sky sheet is open over the workspace, this panel lets go of its map.
 */
const useTheme = () => {
  const [v, setV] = useState(() => document.documentElement.dataset.theme ?? 'night')
  useEffect(() => {
    const mo = new MutationObserver(() => setV(document.documentElement.dataset.theme ?? 'night'))
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
    return () => mo.disconnect()
  }, [])
  return v
}

function MapBody({ view, c }: { view: ViewId; c: Parameters<NonNullable<PanelSpec['render']>>[0] }) {
  const ws = view === 'frame' ? 'frame' : view === 'sequence' ? 'sequence' : 'plan'
  const [selected, select] = useSelection(ws)
  // Sequence: a tap selects nothing of the run and moves nothing; it names the object with a way to Plan (sky-map.md, Q6)
  const [tapped, setTapped] = useState<string | null>(null)
  const chip = VIEWS[view].tapChip
  const tappedCard = useCard(chip ? tapped : null)
  const [stored, setStored] = useDeviceSetting<Record<string, boolean>>(layerSettingKey(view), {})
  const [layersOpen, setLayersOpen] = useState(false)
  const theme = useTheme()
  const wrap = useRef<HTMLDivElement>(null)
  const cardBox = useRef<HTMLDivElement>(null)
  const [covered, setCovered] = useState<Covered>(NOTHING)
  const card = useCard(view === 'plan' && c.phone ? selected : null)
  const latest = useRef(stored)
  latest.current = stored
  const layerStore: LayerStore = { get: () => latest.current, set: setStored }
  const recording = !!c.status && c.status.capture.state !== 'idle'
  // the plan's targets on the map: numbered, in plan order, with the path (the list is the plan's, never the sheet's)
  const plans = usePlans()
  useEffect(() => { if (view === 'plan') startPlans() }, [view])
  const targets = plans.doc?.form.targets
  const list = useMemo<MapList | null>(() => {
    if (view !== 'plan' || !targets) return null
    const own = targets.filter((x) => x.object.id.startsWith('user:') && typeof x.object.ra_deg === 'number' && typeof x.object.dec_deg === 'number').map((x) => ({ id: x.object.id, name: x.object.name, ra_deg: x.object.ra_deg as number, dec_deg: x.object.dec_deg as number }))
    return { ids: targets.map((x) => x.object.id), path: true, next: null, own }
  }, [view, targets])
  // a wide screen has the target card in its own panel (ds.target_card); a phone has no room for a column, so its card stays on the map, read only
  const showCard = view === 'plan' && !!selected && c.phone

  // what the card lies over the map: the map is not resized, "centre" lands in the part that shows
  useEffect(() => {
    const box = cardBox.current
    if (!box) { setCovered(NOTHING); return }
    const measure = () => { const h = Math.round(box.getBoundingClientRect().height); setCovered((o) => (o.bottom === h ? o : { top: 0, bottom: h, right: 0 })) }
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(box)
    return () => ro.disconnect()
  }, [showCard, card?.s])

  return (
    <div className="ds-map" ref={wrap} data-view={view} data-search={chip ? undefined : ''} data-testid={`ds-map-${view}`} style={{ ['--sky-cov-t' as string]: '0px', ['--sky-cov-b' as string]: `${covered.bottom}px`, ['--sky-cov-r' as string]: '0px' }}>
      <SkyMapView view={view} status={c.status} theme={theme} selectedId={selected} onSelect={chip ? setTapped : select} covered={covered} layerStore={layerStore}
        layersOpen={layersOpen} onLayersOpen={setLayersOpen} phone={c.phone} recording={recording} list={list} />
      {!chip && <MapSearch status={c.status} phone={c.phone} select={select} />}
      {chip && tapped && (
        <div className="sky-map-chip ds-map-tap" role="status" data-testid="ds-map-tap">
          <span>{tappedCard?.s === 'ok' ? tappedCard.a.object.name : tapped}</span>
          <button type="button" data-testid="ds-map-open-plan" onClick={() => { setSelection('plan', tapped); setTapped(null); goTo('#/plan') }}>{t('deepsky.open_in_plan')}</button>
          <button type="button" aria-label={t('deepsky.close')} onClick={() => setTapped(null)}>{'\u00d7'}</button>
        </div>
      )}
      {showCard && (
        <div className="ds-map-card" ref={cardBox} data-testid="ds-map-card">
          {!card || card.s === 'loading' ? <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
            : card.s === 'problem' ? <><ProblemNote p={card.problem} id={selected} /><div className="btnrow"><button type="button" onClick={() => select(null)}>{t('sky.back_to_search')}</button></div></>
              : <ObjectCard a={card.a} status={c.status} close={() => select(null)} toAim={() => goTo('#/equipment')} readOnly={c.phone} />}
        </div>
      )}
    </div>
  )
}

function Framing({ c }: { c: Parameters<NonNullable<PanelSpec['render']>>[0] }) {
  const sky = useSkyRoute()
  const view: ViewId = c.workspace === 'frame' ? 'frame' : c.workspace === 'sequence' ? 'sequence' : 'plan'
  if (sky.open) return <p className="hint-text ds-map-yield" role="status" data-testid="ds-map-yield">{t('deepsky.map_in_sheet')}</p>
  return <MapBody key={view} view={view} c={c} />
}

export const framing: Partial<PanelSpec> = {
  data: { status: ['mount.*', 'camera.*', 'capture.state', 'goto', 'sky_targets'] },
  render: (c) => <Framing c={c} />,
}
