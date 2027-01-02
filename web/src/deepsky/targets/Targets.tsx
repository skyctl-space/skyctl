import { useEffect, useMemo, useRef, useState } from 'react'
import type { PanelSpec, PanelCtx } from '../../shell/types'
import { t } from '../../i18n'
import { useDeviceSetting } from '../../shell/device'
import { useSelection } from '../../shell/selection'
import { openSettings } from '../../boxsettings/route'
import { SkyMapView, type LayerStore } from '../../sky/SkyMapView'
import { NOTHING, type Covered } from '../../sky/mapLogic'
import { PickContext } from '../../sky/pick'
import { SearchBox, SearchResults, useSearch } from '../../sky/SkySearch'
import { ListsPane } from '../../sky/SkyLists'
import { registerSearchFocus } from '../../sky/searchFocus'
import { readRecents } from '../../sky/skyCard'
import { formatTime } from '../../timeofday'
import { skyHeld } from '../../sky/held'
import { layerSettingKey } from '../../sky/views'
import type { MapList } from '../../sky/SkyMap'
import { MapSearch } from '../MapSearch'
import { useTheme } from '../useTheme'
import { planMarkers } from '../plan/markers'
import { rememberDeleted, selectTarget, showPlans, undoDelete, useCheck, useDeleted, usePlans, type Problem } from '../plan/api'
import { activeRun, endedRun, useRunSync } from '../plan/run'
import { useNight } from '../plan/Tonight'
import { useHorizon } from '../limits/horizon'
import { selectNode } from '../sequence/model'
import { Lanes, type Candidate } from './Lanes'
import { ObjectBody } from './ObjectPane'
import { skyName } from '../../sky/darkness'
import { freeOf, longest, overlap, spansAbove, useCards, useRanked } from './data'
import { idOf, useNights, useOtherScopes } from '../../fleet/nights'
import { scopeName } from '../../fleet/scopeName'
import { managed } from '../../fleet/managed'
import '../target.css'
import './targets.css'

/**
 * Targets (`ds.targets`, the planning screens approved 2026-12-23, docs/project/deep-sky/planning/): "what can I shoot tonight?". The candidates on tonight's time axis
 * (**List**, the default) or the sky map (**Sky**), remembered per device; the chosen object's card is beside it (`ds.object`). Looking changes nothing and nothing moves.
 */
type View = 'list' | 'sky'
type Chip = 'best' | 'free' | 'recent' | 'lists'
const CHIPS: Chip[] = ['best', 'free', 'recent', 'lists']
const chipLabel = (c: Chip) => (c === 'best' ? t('sky.chip.tonight_best') : c === 'free' ? t('targets.chip_free') : c === 'recent' ? t('sky.lists.tab_recent') : t('sky.lists.tab_lists'))
const MAX_ROWS = 10

function Switch({ view, onView }: { view: View; onView: (v: View) => void }) {
  return (
    <div className="tg-switch" role="group" aria-label={t('targets.view')}>
      {(['list', 'sky'] as View[]).map((v) => <button key={v} type="button" aria-pressed={view === v} data-testid={`targets-view-${v}`} onClick={() => onView(v)}>{t(`targets.view_${v}`)}</button>)}
    </div>
  )
}

/** On a managed computer the ranking is that computer's: its site, its field, its Moon (the server there answers the sky routes). */
function rankedFrom(): string {
  const scope = scopeName()
  return scope && scope !== managed!.name ? t('fleet.ranked_from', { box: managed!.name, scope }) : t('fleet.ranked_from_box', { box: managed!.name })
}

function Deleted() {
  const deleted = useDeleted()
  const [err, setErr] = useState<Problem | null>(null)
  if (!deleted) return null
  return (
    <p className="hint-text" role="status" data-testid="plan-deleted">{t('plan.deleted', { name: deleted.name })}{' '}
      <button type="button" data-testid="plan-undo-delete" onClick={() => void undoDelete(deleted).then((e) => { rememberDeleted(null); setErr(e) })}>{t('plan.undo')}</button>{err ? ` ${err.text}` : ''}</p>
  )
}

function List({ c, view, onView }: { c: PanelCtx; view: View; onView: (v: View) => void }) {
  const [selected, select] = useSelection('plan')
  const [chip, setChip] = useState<Chip>('best')
  const [query, setQuery] = useState('')
  const input = useRef<HTMLInputElement>(null)
  const search = useSearch(query)
  const p = usePlans()
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const check = useCheck(recording)
  const [night, retryNight] = useNight(p.doc?.night ?? null, recording)
  const [ranked, retryRanked] = useRanked()
  const tz = c.status?.server_tz?.name
  const horizon = useHorizon().points
  const others = useOtherScopes(!!c.status?.fleet && !c.phone)
  const otherNights = useNights(others)
  useEffect(() => registerSearchFocus(() => { input.current?.focus({ preventScroll: true }); input.current?.select() }), [])
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      const a = document.activeElement
      const typingElsewhere = a instanceof HTMLElement && a !== input.current && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.tagName === 'SELECT' || a.isContentEditable)
      if (e.key === '/' && !e.ctrlKey && !e.metaKey && !e.altKey && a !== input.current && !typingElsewhere) { e.preventDefault(); input.current?.focus({ preventScroll: true }) }
      else if (e.key === 'Escape') setQuery('')
    }
    document.addEventListener('keydown', k)
    return () => document.removeEventListener('keydown', k)
  }, [])
  const pick = (id: string) => { setQuery(''); select(id); const x = p.doc?.form.targets.find((y) => y.object.id === id); if (x) { selectTarget(x.id); selectNode(x.id) } }

  const n = night.kind === 'night' ? night.night : null
  const dark = useMemo(() => (n ? n.dark.map((d) => ({ a: d.start.t, b: d.end.t })) : []), [n])
  const free = useMemo(() => freeOf(dark, (check?.targets ?? []).filter((x) => x.start && x.end).map((x) => ({ a: x.start!.t, b: x.end!.t }))), [dark, check])
  const rows = ranked.s === 'ok' ? ranked.rows : []
  const candidates: Candidate[] = chip === 'recent'
    ? readRecents().filter((r) => !r.id.startsWith('body:')).slice(0, MAX_ROWS).map((r) => ({ id: r.id, name: r.name, kind: r.kind }))
    : rows.slice(0, chip === 'free' ? 20 : MAX_ROWS).map((r) => ({ id: r.id, name: r.name, kind: r.kind, row: r }))
  const nightKey = p.doc?.night ?? n?.date ?? ''
  const cards = useCards(candidates.map((x) => x.id), nightKey)
  const minAlt = typeof p.doc?.form.targets[0]?.constraints?.min_alt_deg === 'number' ? (p.doc.form.targets[0].constraints!.min_alt_deg as number) : null
  const gap = longest(free)
  const shown = chip === 'free'
    ? candidates.filter((x) => { const v = cards.get(x.id)?.visibility; if (!v || !gap) return false; const f = longest(overlap(spansAbove(v.curve, minAlt ?? v.limit_deg), [gap])); return !!f && f.b - f.a >= 1800 }).slice(0, MAX_ROWS)
    : candidates
  // the first candidate is shown on the card until the person chooses
  const first = shown[0]?.id ?? null
  useEffect(() => { if (!selected && first) select(first) }, [selected, first]) // eslint-disable-line react-hooks/exhaustive-deps
  const now = c.status?.server_time_unix_ms ? c.status.server_time_unix_ms / 1000 : null
  const window_ = n ? { a: (n.twilight.sunset.dusk?.t ?? n.window.start.t) - 900, b: (n.twilight.sunset.dawn?.t ?? n.window.end.t) + 900 } : null
  const skyWord = ranked.s === 'ok' ? skyName(ranked.sky) : null
  const moonPct = n && n.moon.illuminated > 0.5 ? String(Math.round(n.moon.illuminated * 100)) : null
  // one sentence per case (ADR 0053): the Moon when it is bright, the sky when it is set
  const ranking = skyWord && ranked.s === 'ok'
    ? t(`targets.ranked_${moonPct ? 'moon_' : ''}${ranked.sky?.sqm != null ? 'sqm' : 'sky'}`, { pct: moonPct ?? '', sky: skyWord })
    : moonPct ? t('targets.ranked_moon', { pct: moonPct }) : t('targets.ranked')
  const typing = query.trim().length > 0

  return (
    <div className="tg-list" data-testid="targets-list">
      <div className="tg-head">
        <span className="tg-ranking" data-testid="targets-ranking">{ranking}{managed && <small className="tg-from" data-testid="targets-ranked-from">{rankedFrom()}</small>}</span>
        <Switch view={view} onView={onView} />
      </div>
      <div className="tg-bar">
        <SearchBox inputRef={input} value={query} onChange={setQuery} testid="ds-search-input" />
        <div className="tg-chips" role="group" aria-label={t('sky.lists.tabs')}>
          {CHIPS.map((x) => <button key={x} type="button" className={`ds-chip${chip === x && !typing ? ' on' : ''}`} aria-pressed={chip === x && !typing} data-testid={`targets-chip-${x}`} onClick={() => { setQuery(''); setChip(x) }}>{chipLabel(x)}</button>)}
        </div>
      </div>
      <Deleted />
      <div className="tg-body">
        {typing ? <SearchResults search={search} onPick={pick} testid="ds-search" />
          : chip === 'lists' ? <PickContext.Provider value={pick}><ListsPane /></PickContext.Provider>
            : night.kind === 'nosite' || (ranked.s === 'ok' && ranked.nosite) ? (
              <div className="needs sky-note" role="note" data-testid="targets-nosite"><p>{t('srv.error.sky.no_site')}</p><div className="btnrow"><button type="button" onClick={() => openSettings('site')}>{t('sky.nosite.open')}</button></div></div>
            ) : night.kind === 'failed' ? <div className="needs sky-note" role="status"><p>{night.text}</p><div className="btnrow"><button type="button" onClick={retryNight}>{t('targets.retry')}</button></div></div>
              : !window_ ? <p className="hint-text" role="status">{t('sky.loading')}</p>
                : <>
                  <Lanes sky={ranked.s === 'ok' ? skyName(ranked.sky) : null} ax={window_} night={n} dark={dark} now={now} tz={tz} doc={p.doc} check={check} free={free} list={chip === 'best' || chip === 'free' || chip === 'recent' ? shown : []} cards={cards} minAlt={minAlt} selected={selected} onPick={pick} horizon={horizon}
                    scope={others.length ? scopeName() : null} others={others.map((b) => ({ box: b, night: otherNights.get(idOf(b)) }))} />
                  {chip !== 'recent' && ranked.s === 'loading' && <p className="hint-text" role="status">{t('sky.loading')}</p>}
                  {chip !== 'recent' && ranked.s === 'problem' && <p className="hint-text" role="status" data-testid="targets-problem">{ranked.p.kind === 'recording' ? t('sky.waits.text') : ranked.p.kind === 'no_data' ? t('sky.no_data.text') : t('sky.busy.title')}{' '}<button type="button" onClick={retryRanked}>{t('targets.retry')}</button></p>}
                  {chip === 'free' && !shown.length && ranked.s === 'ok' && <p className="hint-text" data-testid="targets-none-free">{t('targets.none_free')}</p>}
                  {chip === 'recent' && !shown.length && <p className="hint-text" data-testid="ds-search-no-recents">{t('sky.hint')}</p>}
                </>}
      </div>
    </div>
  )
}

function Sky({ c, view, onView }: { c: PanelCtx; view: View; onView: (v: View) => void }) {
  const [selected, select] = useSelection('plan')
  const [stored, setStored] = useDeviceSetting<Record<string, boolean>>(layerSettingKey('plan'), {})
  const [layersOpen, setLayersOpen] = useState(false)
  const theme = useTheme()
  const latest = useRef(stored)
  latest.current = stored
  const layerStore: LayerStore = { get: () => latest.current, set: setStored }
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const p = usePlans()
  const targets = p.doc?.form.targets
  const list = useMemo<MapList | null>(() => {
    if (!targets) return null
    const own = targets.filter((x) => x.object.id.startsWith('user:') && typeof x.object.ra_deg === 'number' && typeof x.object.dec_deg === 'number').map((x) => ({ id: x.object.id, name: x.object.name, ra_deg: x.object.ra_deg as number, dec_deg: x.object.dec_deg as number }))
    return { ids: targets.map((x) => x.object.id), path: true, next: null, own }
  }, [targets])
  const check = useCheck(recording)
  const run = activeRun(c.status) ?? endedRun(c.status)
  const markers = useMemo(() => (!targets ? null : planMarkers(targets, { run: run && run.plan_id === p.doc?.id ? run : null, check: check && check.plan_id === p.doc?.id ? check : null, selectedObject: selected })),
    [targets, run, check, p.doc?.id, selected])
  const markerTap = (id: string) => { const x = targets?.find((y) => y.id === id); if (x) { selectTarget(x.id); selectNode(x.id); select(x.object.id) } }
  const covered: Covered = NOTHING
  return (
    <div className="ds-panelbox">
    <div className="ds-map" data-view="plan" data-search="" data-testid="ds-map-plan">
      <SkyMapView view="plan" status={c.status} theme={theme} selectedId={selected} onSelect={select} covered={covered} layerStore={layerStore}
        layersOpen={layersOpen} onLayersOpen={setLayersOpen} phone={c.phone} recording={skyHeld(c.status)} list={list} markers={markers} onMarker={markerTap} />
      <MapSearch status={c.status} phone={c.phone} select={select} />
      <div className="tg-onmap"><Switch view={view} onView={onView} /></div>
    </div>
    </div>
  )
}

function TargetsBody({ c }: { c: PanelCtx }) {
  const [view, setView] = useDeviceSetting<View>('targets.view', 'list')
  useEffect(() => { showPlans() }, [])
  useRunSync(c.status)
  const body = view === 'sky' ? <Sky c={c} view="sky" onView={setView} /> : <List c={c} view="list" onView={setView} />
  // an iPad held upright has no column: the object's card sits under the list or the sky
  return c.size === 'tablet' && c.orientation === 'portrait' ? <div className="tg-portrait">{body}<div className="tg-under"><ObjectBody c={c} /></div></div> : body
}

/** The card's title: which night is listed. */
function Heading() {
  const p = usePlans()
  const [night] = useNight(p.doc?.night ?? null, false)
  // on a managed computer the card says whose night is listed (mockup 12: "Tonight · for C11")
  const who = managed ? (scopeName() ?? managed.name) : null
  if (night.kind !== 'night') return <>{who ? t('fleet.tonight_for', { name: who }) : t('targets.tonight')}</>
  const date = formatTime(new Date(`${night.night.date}T12:00:00Z`), { weekday: 'short', day: 'numeric', month: 'short', timeZone: 'UTC' })
  return <>{who ? t(p.doc?.night ? 'fleet.night_of_for' : 'fleet.tonight_of_for', { date, name: who }) : t(p.doc?.night ? 'targets.night_of' : 'targets.tonight_of', { date })}</>
}

export const targets: Partial<PanelSpec> = {
  heading: () => <Heading />,
  data: { status: ['mount.*', 'camera.*', 'capture.state', 'goto', 'sky_targets', 'site', 'optics.*', 'plan_run', 'run_recovery'] },
  actions: [{ id: 'targets', route: 'POST /api/plans/{id}/targets', tag: 'settings', confirm: 'none' }],
  render: (c) => <TargetsBody c={c} />,
}
