import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { PanelSpec } from '../shell/types'
import { t } from '../i18n'
import { useDeviceSetting } from '../shell/device'
import { goTo } from '../shell/route'
import { setSelection, useSelection } from '../shell/selection'
import { SkyMapView, type LayerStore } from '../sky/SkyMapView'
import { useCard } from '../sky/skyCard'
import { TargetCard } from './plan/TargetCard'
import { PlanTargets } from './plan/PlanTargets'
import { FrameTab } from './plan/FrameTab'
import { useRunSync } from './plan/run'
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

/** The panel's width from which the rail docks (ADR 0084: 344 px rail, the map keeps at least 536 px), and the sheet's three heights. */
export const DOCK_MIN = 880
type Level = 'peek' | 'half' | 'full'
const LEVELS: Level[] = ['peek', 'half', 'full']
const nextLevel = (l: Level): Level => LEVELS[(LEVELS.indexOf(l) + 1) % LEVELS.length]

/** The rail's tabs: Target, Plan and Frame (Frame first in the Frame workspace; a phone reads Target and Plan only, map-component.md). */
type Tab = 'target' | 'plan' | 'frame'
function RailTabs({ tab, onTab, order }: { tab: Tab; onTab: (t: Tab) => void; order: Tab[] }) {
  const one = (id: Tab, label: string) => <button key={id} type="button" role="tab" aria-selected={tab === id} className={tab === id ? 'on' : ''} data-testid={`ds-tab-${id}`} onClick={() => onTab(id)}>{label}</button>
  return (
    <div className="ds-rail-tabs" role="tablist" aria-label={t('deepsky.rail.label')}>
      {order.map((id) => one(id, t(`deepsky.rail.${id}`)))}
    </div>
  )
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
  const [covered, setCovered] = useState<Covered>(NOTHING)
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
  // the rail (ADR 0084): docked when the PANEL (not the window) is wide enough, otherwise a sheet inside the panel; Sequence has none
  const outer = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState<number | null>(null)
  useLayoutEffect(() => {
    const el = outer.current
    if (!el) return
    const measure = () => setWidth(Math.round(el.getBoundingClientRect().width))
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  const rail: 'dock' | 'sheet' | null = view === 'sequence' || width === null ? null : width >= DOCK_MIN ? 'dock' : 'sheet'
  const ws2 = view === 'frame' ? 'frame' : 'plan'
  const order: Tab[] = c.phone ? ['target', 'plan'] : view === 'frame' ? ['frame', 'target', 'plan'] : ['target', 'plan', 'frame']
  const [tab, setTab] = useState<Tab>(view === 'frame' && !c.phone ? 'frame' : selected ? 'target' : 'plan')
  // the sky angle of the framing being drafted: the map draws the field at it; another object, another draft
  const [draft, setDraft] = useState<number | null>(null)
  useEffect(() => { setDraft(null) }, [selected])
  const plannedAngle = targets?.find((x) => x.object.id === selected)?.framing?.angle_deg ?? null
  // a pick from the map or the search opens the Target tab; a pick of a row of the plan stays on the Plan tab (the row says so with `rowPick`)
  const rowPick = useRef<string | null>(null)
  useEffect(() => { const row = rowPick.current; rowPick.current = null; if (selected && selected !== row) setTab(view === 'frame' && !c.phone ? 'frame' : 'target') }, [selected])
  useRunSync(c.status)
  const [level, setLevel] = useState<Level>('peek')
  const sheetBox = useRef<HTMLDivElement>(null)
  const picked = useCard(rail === 'sheet' ? selected : null)
  // a new selection lifts the sheet from its peek to half; the person's own size stays until the next selection
  useEffect(() => { setLevel(selected ? 'half' : 'peek') }, [selected])
  // the Plan and Frame tabs lift a peeking sheet too (the person asked for it)
  useEffect(() => { if (tab !== 'target') setLevel((l) => (l === 'peek' ? 'half' : l)) }, [tab])

  // what the sheet lies over the map: the map is not resized, "centre" lands in the part that shows
  useEffect(() => {
    const box = sheetBox.current
    if (!box) { setCovered(NOTHING); return }
    const measure = () => { const h = Math.round(box.getBoundingClientRect().height); setCovered((o) => (o.bottom === h ? o : { top: 0, bottom: h, right: 0 })) }
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(box)
    return () => ro.disconnect()
  }, [rail, level])

  const body = (
    <div className="ds-rail-body" data-testid="ds-rail-body" data-tab={tab}>
      {tab === 'plan' ? <PlanTargets c={c} onRowPick={(id) => { rowPick.current = id }} />
        : tab === 'frame' ? <FrameTab c={c} ws={ws2} draft={draft} setDraft={setDraft} />
          : <>
            <TargetCard c={c} ws={ws2} />
            {selected && !c.phone && <div className="btnrow"><button type="button" data-testid="ds-to-frame" onClick={() => setTab('frame')}>{t('deepsky.frame.open')}</button></div>}
          </>}
    </div>
  )
  return (
    <div className="ds-panelbox" ref={outer} data-rail={rail ?? 'none'} data-testid="ds-panelbox">
    <div className="ds-map" ref={wrap} data-view={view} data-search={chip ? undefined : ''} data-testid={`ds-map-${view}`} style={{ ['--sky-cov-t' as string]: '0px', ['--sky-cov-b' as string]: `${covered.bottom}px`, ['--sky-cov-r' as string]: '0px' }}>
      <SkyMapView view={view} status={c.status} theme={theme} selectedId={selected} onSelect={chip ? setTapped : select} covered={covered} layerStore={layerStore}
        layersOpen={layersOpen} onLayersOpen={setLayersOpen} phone={c.phone} recording={recording} list={list} fieldAngle={tab === 'frame' && rail ? (draft ?? plannedAngle) : null} />
      {!chip && <MapSearch status={c.status} phone={c.phone} select={select} />}
      {chip && tapped && (
        <div className="sky-map-chip ds-map-tap" role="status" data-testid="ds-map-tap">
          <span>{tappedCard?.s === 'ok' ? tappedCard.a.object.name : tapped}</span>
          <button type="button" data-testid="ds-map-open-plan" onClick={() => { setSelection('plan', tapped); setTapped(null); goTo('#/plan') }}>{t('deepsky.open_in_plan')}</button>
          <button type="button" aria-label={t('deepsky.close')} onClick={() => setTapped(null)}>{'\u00d7'}</button>
        </div>
      )}
      {rail === 'sheet' && (
        <div className="ds-sheet" ref={sheetBox} data-h={level} data-testid="ds-sheet">
          <button type="button" className="ds-sheet-handle" onClick={() => setLevel(nextLevel)} aria-label={t('deepsky.rail.size')} data-testid="ds-sheet-handle">
            <i aria-hidden="true" />
            <span>{!selected ? (plans.doc ? t('plan.list.plan', { name: plans.doc.name }) : t('plan.list.none')) : picked?.s === 'ok' ? picked.a.object.name : t('sky.loading')}</span>
          </button>
          {level !== 'peek' && <div className="ds-sheet-body" role="tabpanel"><RailTabs tab={tab} onTab={setTab} order={order} />{body}</div>}
        </div>
      )}
    </div>
    {rail === 'dock' && <aside className="ds-rail" data-testid="ds-rail" aria-label={t('deepsky.rail.label')}><RailTabs tab={tab} onTab={setTab} order={order} />{body}</aside>}
    </div>
  )
}



function Framing({ c }: { c: Parameters<NonNullable<PanelSpec['render']>>[0] }) {
  const view: ViewId = c.workspace === 'frame' ? 'frame' : c.workspace === 'sequence' ? 'sequence' : 'plan'
  return <MapBody key={view} view={view} c={c} />
}

export const framing: Partial<PanelSpec> = {
  // the rail docks in Plan and Frame (Sequence has none)
  needsWidth: (w) => (w === 'plan' || w === 'frame' ? DOCK_MIN : 0),
  data: { status: ['mount.*', 'camera.*', 'capture.state', 'goto', 'sky_targets', 'site', 'optics.*', 'plan_run', 'run_recovery', 'run_carried_on'] },
  actions: [
    { id: 'edit', route: 'PUT /api/plans/{id}', tag: 'settings', confirm: 'none' },
    { id: 'switch', route: 'PUT /api/plans/active', tag: 'settings', confirm: 'none' },
    { id: 'targets', route: 'POST /api/plans/{id}/targets', tag: 'settings', confirm: 'none' },
  ],
  render: (c) => <Framing c={c} />,
}
