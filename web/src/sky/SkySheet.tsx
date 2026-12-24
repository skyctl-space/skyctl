import { useCallback, useEffect, useRef, useState, ReactNode } from 'react'
import { countRender } from './renderCount'
import { api, reportError, Status } from '../api'
import { t } from '../i18n'
import { RecBar } from '../boxsettings/SettingsShell'
import { separation } from '../components/GotoCard'
import { isSun, profileOf } from '../profile'
import { SkyHome } from './SkyLists'
import { closeSky, selectSky, useSkyRoute } from './route'
import { kindWord, num, ObjectCard, ProblemNote, readRecents, useCard } from './skyCard'
import { SearchBox, SearchResults, useSearch } from './SkySearch'
import { SkyMapView, LayerStore } from './SkyMapView'
import { skyHeld } from './held'
import { Covered, NOTHING, readLayerChoice } from './mapLogic'

/**
 * The Sky sheet without the map (milestone I3 of the sky plan): search, the object card, and a Go to that is shown greyed with its reason until the
 * server can take an object (milestone I2). A full-screen layer over the app, in three rows that never change height: the head, the body and (while
 * the mount moves) the 64 px Stop strip lying over the foot of the body. The status bar of the app stays visible under it. The page never scrolls.
 */


/** Where a running move's Stop lives while the sheet is open: 64 px, at the foot of the body, nothing within 12 px of it. */
function StopStrip({ status, connected, arrived, toCamera }: { status: Status; connected: boolean; arrived: { name: string; stopped: boolean } | null; toCamera: () => void }) {
  const g = status.goto
  const bodies = status.sky_targets ?? []
  const nameOf = (id: string, own?: string) => (id === 'point' ? own || t('sky.move.point') : id === 'sun' ? t('gotocard.the_sun') : bodies.find((b) => b.id === id)?.name ?? id)
  const [err, setErr] = useState<string | null>(null)
  if (g) {
    const total = g.from_ra_hours != null && g.from_dec_deg != null ? separation(g.from_ra_hours, g.from_dec_deg, g.ra_hours, g.dec_deg) : null
    const left = g.distance_deg
    const pct = total && left != null && total > 0 ? Math.max(0, Math.min(100, 100 * (1 - left / total))) : null
    return (
      <div className="sky-strip moving" data-testid="sky-strip" role="region" aria-label={t('sky.move.region')}>
        <div className="sky-strip-text" role="status">
          <b>{t('sky.move.going', { name: nameOf(g.target, g.name) })}</b>
          <span>{!connected ? t('sky.move.lost') : left != null ? (g.attempt > 0 ? t('sky.move.left_step2', { deg: num(left, left < 10 ? 1 : 0) }) : t('sky.move.left', { deg: num(left, left < 10 ? 1 : 0) })) : t('sky.move.starting')}</span>
          {pct != null && <i className="sky-bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={t('sky.move.progress')}><b style={{ width: `${pct}%` }} /></i>}
        </div>
        <button type="button" className="danger stop sky-stop" data-testid="sky-stop" aria-disabled={!connected} onClick={() => { if (!connected) return; api('POST', '/mount/stop').catch((e) => { setErr((e as Error).message); reportError(e, t('gotocard.stop')) }) }}>{t('gotocard.stop')}</button>
        {err && <span className="sr-only" role="alert">{err}</span>}
      </div>
    )
  }
  if (arrived) {
    return (
      <div className="sky-strip arrived" data-testid="sky-strip" role="region" aria-label={t('sky.move.region')}>
        <div className="sky-strip-text" role="status"><b>{arrived.stopped ? t('sky.move.stopped', { name: arrived.name }) : t('sky.move.at', { name: arrived.name })}</b><span>{arrived.stopped ? t('sky.move.stopped_text') : t('sky.move.always_says')}</span></div>
        <button type="button" className="primary sky-camera" onClick={toCamera}>{t('sky.move.show_camera')}</button>
      </div>
    )
  }
  return null
}

type Level = 'peek' | 'half' | 'full'
const LEVELS: Level[] = ['peek', 'half', 'full']
// 'full' covers the whole map and is never remembered: a sheet opened again must show the map (a stored 'full' of an older version reads as 'half').
const remember = (l: Level) => (l === 'full' ? 'half' : l)
const readLevel = (): Level => { try { const v = localStorage.getItem('rf-sky-panel'); return LEVELS.includes(v as Level) ? remember(v as Level) : 'half' } catch { return 'half' } }
const keepLevel = (l: Level) => { try { localStorage.setItem('rf-sky-panel', remember(l)) } catch { /* kept for this visit only */ } return l }
const nextLevel = (l: Level): Level => keepLevel(LEVELS[(LEVELS.indexOf(l) + 1) % LEVELS.length])

/** The app's theme (`data-theme`), followed as it changes. */
function useAppTheme(): string {
  const [v, setV] = useState(() => document.documentElement.dataset.theme ?? 'night')
  useEffect(() => {
    const mo = new MutationObserver(() => setV(document.documentElement.dataset.theme ?? 'night'))
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
    return () => mo.disconnect()
  }, [])
  return v
}

export function SkySheet({ status, connected, toCamera, toAim, openGuides }: { status: Status | null; connected: boolean; toCamera: () => void; toAim: () => void; openGuides: () => void }) {
  const route = useSkyRoute()
  const [query, setQuery] = useState('')
  const [recents] = useState(readRecents)
  const search = useSearch(query)
  const card = useCard(route.id)
  const input = useRef<HTMLInputElement>(null)
  const sheet = useRef<HTMLDivElement>(null)
  const sheet_ = sheet
  const [kb, setKb] = useState(0)
  const behind = route.behindSettings
  const [covered, setCovered] = useState<Covered>(NOTHING)
  countRender('SkySheet')
  const [level, setLevel] = useState<Level>(readLevel)
  const [layersOpen, setLayersOpen] = useState(false)
  const [layersSlot, setLayersSlot] = useState<HTMLDivElement | null>(null)
  // the person's layer changes are kept on this phone, per profile (the Sky sheet's own key)
  const layerKey = `rf-sky-layers-${profileOf(status)}`
  const layerStore: LayerStore = {
    get: () => { try { return readLayerChoice(localStorage.getItem(layerKey)) } catch { return {} } },
    set: (kept) => { try { if (Object.keys(kept).length) localStorage.setItem(layerKey, JSON.stringify(kept)); else localStorage.removeItem(layerKey) } catch { /* kept for this visit only */ } },
  }
  const mapWrap = useRef<HTMLDivElement>(null)
  const panel = useRef<HTMLDivElement>(null)
  const appTheme = useAppTheme()

  // the move: what ended while the sheet was open says so, with a way back to the camera
  const [arrived, setArrived] = useState<{ name: string; stopped: boolean } | null>(null)
  const last = useRef<{ id: string; left: number | null; name?: string } | null>(null)
  const g = status?.goto ?? null
  useEffect(() => {
    if (g) { last.current = { id: g.target, left: g.distance_deg, name: g.name }; setArrived(null) }
    else if (last.current) {
      const { id, left, name } = last.current
      last.current = null
      setArrived({ name: id === 'point' ? name || t('sky.move.point') : id === 'sun' ? t('gotocard.the_sun') : (status?.sky_targets ?? []).find((b) => b.id === id)?.name ?? id, stopped: left != null && left > 1 })
    }
  }, [g?.target, g?.distance_deg]) // eslint-disable-line react-hooks/exhaustive-deps

  // the keyboard: the list ends above it where the browser says how high it is
  useEffect(() => {
    const vv = window.visualViewport
    if (!vv) return
    const on = () => setKb(Math.max(0, Math.round(window.innerHeight - vv.height - vv.offsetTop)))
    on()
    vv.addEventListener('resize', on)
    return () => vv.removeEventListener('resize', on)
  }, [])

  // focus: the search field when the sheet opens, and back to what opened it when it closes
  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null
    if (!route.id) input.current?.focus({ preventScroll: true })
    return () => { if (opener && document.contains(opener)) opener.focus({ preventScroll: true }) }
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // Escape closes a result list, then the card, then the sheet (not while Settings or the tour is in front)
  useEffect(() => {
    if (behind) return
    const k = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !document.querySelector('.tour, .settings-back, .term-bubble')) {
        e.preventDefault()
        if (query) setQuery('')
        else if (route.id) selectSky(null)
        else closeSky()
      } else if (e.key === '/' && document.activeElement?.tagName !== 'INPUT') { e.preventDefault(); input.current?.focus() }
    }
    document.addEventListener('keydown', k)
    return () => document.removeEventListener('keydown', k)
  }, [behind, query, route.id])

  const recording = !!status && status.capture.state !== 'idle'
  const typing = query.trim().length > 0
  const mode: 'results' | 'card' | 'home' | 'layers' = typing ? 'results' : layersOpen ? 'layers' : route.id ? 'card' : 'home'

  // what the panel, the recording bar and the Stop strip cover of the map, so that "centre on" lands in the part that shows (the canvas is never resized)
  const measure = useCallback(() => {
    const wrap = mapWrap.current, p = panel.current, sheet = sheet_.current
    if (!wrap || !p || !sheet) return
    const m = wrap.getBoundingClientRect(), pr = p.getBoundingClientRect()
    const strip = sheet.querySelector('.sky-strip')?.getBoundingClientRect()
    const rec = sheet.querySelector('.settings-rec')?.getBoundingClientRect()
    const column = pr.width < m.width * 0.8
    const bottom = column ? (strip ? Math.max(0, m.bottom - strip.top) : 0) : Math.max(0, m.bottom - Math.min(pr.top, strip?.top ?? Infinity))
    const right = column ? Math.max(0, m.right - pr.left) : 0
    const top = rec ? Math.max(0, rec.bottom - m.top) : 0
    setCovered((c) => (c.bottom === Math.round(bottom) && c.right === Math.round(right) && c.top === Math.round(top) ? c : { top: Math.round(top), bottom: Math.round(bottom), right: Math.round(right) }))
  }, [])
  useEffect(() => {
    measure()
    const ro = new ResizeObserver(measure)
    for (const el of [mapWrap.current, panel.current, sheet_.current]) if (el) ro.observe(el)
    window.addEventListener('resize', measure)
    return () => { ro.disconnect(); window.removeEventListener('resize', measure) }
  }, [measure, mode, level, !!status?.goto, recording])
  const pick = useCallback((id: string) => { setQuery(''); selectSky(id) }, [])
  const suggest = useCallback((id: string) => { setQuery(''); selectSky(id) }, [])

  let body: ReactNode
  if (typing) {
    body = <SearchResults search={search} onPick={pick} />
  } else if (route.id) {
    body = !card || card.s === 'loading' ? <p className="hint-text sky-empty" role="status">{t('sky.loading')}</p>
      : card.s === 'problem' ? <><ProblemNote p={card.problem} id={route.id} /><div className="btnrow"><button type="button" onClick={() => selectSky(null)}>{t('sky.back_to_search')}</button></div></>
        : <ObjectCard a={card.a} status={status} close={() => selectSky(null)} toAim={toAim} />
  } else {
    body = (
      <SkyHome status={status} recent={
        <>
          {recents.length > 0 ? (
            <>
              <h3 className="sky-h">{t('sky.recent')}</h3>
              <ul className="sky-results">
                {recents.map((r) => <li key={r.id}><button type="button" className="sky-row" onClick={() => pick(r.id)} data-testid="sky-recent"><span className="sky-row-name">{r.name}</span><ul className="sky-dots sky-row-meta"><li>{kindWord(r.kind)}</li></ul></button></li>)}
              </ul>
            </>
          ) : <p className="hint-text sky-empty">{isSun(profileOf(status)) ? t('sky.hint_sun') : t('sky.hint')}</p>}
          {skyHeld(status) && <div className="needs sky-note" role="note" data-testid="sky-rec-note"><b>{t('sky.waits.title')}</b><p>{t('sky.waits.text')}</p></div>}
        </>
      } />
    )
  }

  return (
    <div className="sky-sheet" ref={sheet} role="dialog" aria-label={t('sky.title')} data-testid="sky-sheet" data-behind={behind ? '1' : undefined} style={{ ['--sky-kb' as string]: `${kb}px` }}>
      <header className="sky-head">
        <button type="button" className="sky-back" onClick={closeSky} aria-label={t('sky.back_aria')} data-tour="sky-back"><svg viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M8 2L4 6l4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg><span>{t('sky.back')}</span></button>
        <h2 className="sky-title">{t('sky.title')}</h2>
        <SearchBox inputRef={input} value={query} onChange={setQuery} testid="sky-search" tour="sky-search" />
        <button type="button" className="sky-help" onClick={openGuides} aria-label={t('sky.guides')}>?</button>
      </header>
      {recording && status && <RecBar status={status} />}
      <div className="sky-mapwrap" ref={mapWrap} data-hidden={typing ? '1' : undefined} style={{ ['--sky-cov-t' as string]: `${covered.top}px`, ['--sky-cov-b' as string]: `${covered.bottom}px`, ['--sky-cov-r' as string]: `${covered.right}px` }}>
        <SkyMapView view="sheet" status={status} theme={appTheme} selectedId={route.id} onSelect={suggest} covered={covered} layerStore={layerStore} layersOpen={layersOpen} onLayersOpen={setLayersOpen} layersSlot={layersSlot} layersInSlot hideTools={typing} />
      </div>
      <div className="sky-body sky-panel" data-testid="sky-body" data-tour="sky-panel" ref={panel} data-mode={mode} data-h={level}>
        {mode !== 'results' && <button type="button" className="sky-handle" onClick={() => setLevel(nextLevel)} aria-label={t('sky.panel.size')} data-testid="sky-handle"><i aria-hidden="true" /></button>}
        {level === 'full' && (mode === 'home' || mode === 'card') && <button type="button" className="sky-showmap" onClick={() => setLevel(keepLevel('half'))} data-testid="sky-showmap">{t('sky.panel.show_map')}</button>}
        {mode === 'layers' ? <div ref={setLayersSlot} className="sky-layers-slot" /> : body}
      </div>
      {status && <StopStrip status={status} connected={connected} arrived={arrived} toCamera={toCamera} />}
    </div>
  )
}
