import { memo, useCallback, useEffect, useRef, useState, ReactNode } from 'react'
import { countRender } from './renderCount'
import { api, reportError, Status } from '../api'
import { t } from '../i18n'
import { ErrorLine, ToneIcon } from '../components/ui'
import { RecBar } from '../boxsettings/SettingsShell'
import { separation } from '../components/GotoCard'
import { isSun, profileOf } from '../profile'
import { openSettings } from '../boxsettings/route'
import { AddToList, OwnMark } from './AddToList'
import { FramingBlock } from './Framing'
import { SkyHome } from './SkyLists'
import { closeSky, selectSky, useSkyRoute } from './route'
import { GotoFoot, Why } from './GotoFoot'
import { MapApi, MapState, SkyMap } from './SkyMap'
import { Covered, layerChanges, NOTHING, readLayerChoice } from './mapLogic'
import { LayersSheet } from './Layers'
import { TimeBar } from './TimeBar'
import { fieldRect } from './mapLogic'
import { useMoreBelow } from './moreBelow'
import { objectCard, ObjectAnswer, Problem, searchObjects, SkyObject, Visibility } from './skyApi'
import { formatTime } from '../timeofday'

/**
 * The Sky sheet without the map (milestone I3 of the sky plan): search, the object card, and a Go to that is shown greyed with its reason until the
 * server can take an object (milestone I2). A full-screen layer over the app, in three rows that never change height: the head, the body and (while
 * the mount moves) the 64 px Stop strip lying over the foot of the body. The status bar of the app stays visible under it. The page never scrolls.
 */

const KIND_KEYS: Record<string, string> = {
  galaxy: 'sky.type.galaxy', galaxy_group: 'sky.type.galaxy_group', globular_cluster: 'sky.type.globular_cluster', open_cluster: 'sky.type.open_cluster',
  cluster_nebula: 'sky.type.cluster_nebula', planetary_nebula: 'sky.type.planetary_nebula', emission_nebula: 'sky.type.emission_nebula',
  reflection_nebula: 'sky.type.reflection_nebula', dark_nebula: 'sky.type.dark_nebula', nebula: 'sky.type.nebula',
  supernova_remnant: 'sky.type.supernova_remnant', star_group: 'sky.type.star_group', nova: 'sky.type.nova', other: 'sky.type.other',
  star: 'sky.type.star', sun: 'sky.type.sun', moon: 'sky.type.moon', planet: 'sky.type.planet',
}
const kindWord = (k: string) => t(KIND_KEYS[k] ?? 'sky.type.other')

const DIRS = ['sky.dir.n', 'sky.dir.ne', 'sky.dir.e', 'sky.dir.se', 'sky.dir.s', 'sky.dir.sw', 'sky.dir.w', 'sky.dir.nw']
const dirWord = (az: number) => t(DIRS[Math.round((((az % 360) + 360) % 360) / 45) % 8])

const RECENTS = 'rf-sky-recents'
interface Recent { id: string; name: string; kind: string }
const readRecents = (): Recent[] => {
  try { const v = JSON.parse(localStorage.getItem(RECENTS) ?? '[]'); return Array.isArray(v) ? v.filter((r) => r && typeof r.id === 'string' && typeof r.name === 'string').slice(0, 8) : [] } catch { return [] }
}
const remember = (o: { id: string; name: string; kind: string }) => {
  try { localStorage.setItem(RECENTS, JSON.stringify([{ id: o.id, name: o.name, kind: o.kind }, ...readRecents().filter((r) => r.id !== o.id)].slice(0, 8))) } catch { /* not kept: still works */ }
}

function clock(unix: number | null | undefined, tz?: string): string {
  if (unix == null) return ''
  const f = (zone?: string) => formatTime(new Date(unix * 1000), { hour: '2-digit', minute: '2-digit', timeZone: zone })
  try { return f(tz) } catch { return f() }
}
const num = (v: number, digits = 0) => v.toFixed(digits)

type Search =
  | { s: 'idle' }
  | { s: 'loading' }
  | { s: 'ok'; q: string; objects: SkyObject[] }
  | { s: 'problem'; problem: Problem }

/** What the search box has asked: debounced, the stale request aborted, a busy pool asked again after its Retry-After. */
function useSearch(query: string): Search {
  const [state, setState] = useState<Search>({ s: 'idle' })
  useEffect(() => {
    const q = query.trim()
    if (!q) { setState({ s: 'idle' }); return }
    setState((s) => (s.s === 'ok' ? s : { s: 'loading' }))
    const ctl = new AbortController()
    let timer = 0
    const ask = async (tries: number) => {
      const r = await searchObjects(q, ctl.signal)
      if (ctl.signal.aborted) return
      if (r.ok) { setState({ s: 'ok', q, objects: r.value.objects }); return }
      if (r.problem.kind === 'aborted') return
      setState({ s: 'problem', problem: r.problem })
      if (r.problem.kind === 'busy' && tries < 4) timer = window.setTimeout(() => { void ask(tries + 1) }, r.problem.retryS * 1000)
    }
    timer = window.setTimeout(() => { void ask(0) }, 250)
    return () => { ctl.abort(); window.clearTimeout(timer) }
  }, [query])
  return state
}

/**
 * The map's width in degrees changes on every frame of a pinch: it goes to the one small label that shows it (a subscription), never through the sheet's
 * state, so a zoom does not render the whole sheet.
 */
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

/** The search results: rendered again only when the answer changes, not on a status update or a keystroke that has no new answer yet. */
const ResultsList = memo(function ResultsList({ objects, onPick }: { objects: SkyObject[]; onPick: (id: string) => void }) {
  countRender('SkyResults')
  return (
    <ul className="sky-results" data-testid="sky-results" aria-label={t('sky.results')}>
      {objects.map((o) => (
        <li key={o.id}>
          <button type="button" className="sky-row" onClick={() => onPick(o.id)} data-testid="sky-result">
            <span className="sky-row-name">{o.name}</span>
            <ul className="sky-dots sky-row-meta">{[o.names.find((n) => n !== o.name) ?? null, kindWord(o.kind), o.mag != null ? t('sky.card.mag', { mag: num(o.mag, 1) }) : null].filter((x): x is string => !!x).map((x) => <li key={x}>{x}</li>)}</ul>
          </button>
        </li>
      ))}
    </ul>
  )
})

type Card = { s: 'loading' } | { s: 'ok'; a: ObjectAnswer } | { s: 'problem'; problem: Problem }
function useCard(id: string | null): Card | null {
  const [card, setCard] = useState<Card | null>(null)
  useEffect(() => {
    if (!id) { setCard(null); return }
    setCard({ s: 'loading' })
    const ctl = new AbortController()
    let timer = 0
    const ask = async (tries: number) => {
      const r = await objectCard(id, ctl.signal)
      if (ctl.signal.aborted) return
      if (r.ok) { setCard({ s: 'ok', a: r.value }); remember({ id: r.value.object.id, name: r.value.object.name, kind: r.value.object.kind }); return }
      if (r.problem.kind === 'aborted') return
      setCard({ s: 'problem', problem: r.problem })
      if (r.problem.kind === 'busy' && tries < 4) timer = window.setTimeout(() => { void ask(tries + 1) }, r.problem.retryS * 1000)
    }
    void ask(0)
    return () => { ctl.abort(); window.clearTimeout(timer) }
  }, [id])
  return card
}

/** A refusal of the sky routes in words that say what to do. */
function ProblemNote({ p, tone = 'warn', id }: { p: Problem; tone?: 'warn' | 'info'; id?: string | null }) {
  switch (p.kind) {
    case 'busy': return <div className="needs sky-note" role="status" data-testid="sky-busy"><b>{t('sky.busy.title')}</b><p>{t('sky.busy.text', { seconds: p.retryS })}</p></div>
    case 'recording': return <div className="needs sky-note" role="status" data-testid="sky-waits"><b>{t('sky.waits.title')}</b><p>{t('sky.waits.text')}</p></div>
    case 'no_data': return <div className="needs sky-note" role="status" data-testid="sky-nodata"><b>{p.damaged ? t('sky.damaged.title') : t('sky.no_data.title')}</b><p>{p.damaged ? t('sky.damaged.text') : t('sky.no_data.text')}</p></div>
    case 'no_site': return null
    case 'not_found': return <div className="needs sky-note" role="status" data-testid="sky-notfound"><b>{t('sky.notfound.title')}</b><p>{id?.startsWith('user:') ? t('sky.notfound.user') : t('sky.notfound.text')}</p></div>
    case 'failed': return <div className={`sky-note ${tone}`}><ErrorLine error={p.message || t('sky.failed')} /></div>
    default: return null
  }
}

/** Why Go to is greyed, in the order a person can act on it; none left means it can be asked. */
function goReason(status: Status | null, vis: Visibility | null | undefined, name: string, tz?: string): Why | null {
  if (!status?.mount) return { key: 'nomount', text: t('sky.goto.nomount', { name }), fix: 'aim' }
  if (status.mount.park === 'parked' || status.mount.park === 'parking') return { key: 'parked', text: t('sky.goto.parked', { name }), fix: 'aim' }
  if (status.capture.state !== 'idle') return { key: 'rec', text: t('sky.goto.rec') }
  if (status.goto) return { key: 'moving', text: t('sky.goto.moving') }
  if (!status.site) return { key: 'nosite', text: t('sky.goto.nosite', { name }), fix: 'site' }
  if (vis && vis.now.alt_deg < 0) return { key: 'below', text: vis.rise != null ? t('sky.goto.below_rises', { name, time: clock(vis.rise, tz) }) : t('sky.goto.below', { name }) }
  return null
}

/** The size line of the card: arcseconds under one arcminute (the planets), and Saturn says that its rings are not in the number. */
function sizeText(o: ObjectAnswer['object']): string | null {
  if (!o.size_arcmin) return null
  const [major, minor] = o.size_arcmin
  if (o.id === 'body:Saturn') return t('sky.card.size_saturn', { size: num(major * 60, 1) })
  if (major < 1) return t('sky.card.size_arcsec', { size: num(major * 60, 1) })
  return minor != null && Math.abs(minor - major) > 0.05 ? t('sky.card.size_two', { major: num(major, 1), minor: num(minor, 1) }) : t('sky.card.size_one', { size: num(major, 1) })
}

function ObjectCard({ a, status, close, toAim }: { a: ObjectAnswer; status: Status | null; close: () => void; toAim: () => void }) {
  const scrollRef = useMoreBelow()
  const o = a.object, v = a.visibility
  const tz = status?.server_tz?.name
  const common = o.names.find((n) => n !== o.name) ?? ''
  const size = sizeText(o)
  const meta = [kindWord(o.kind), size, o.constellation, o.mag != null ? t('sky.card.mag', { mag: num(o.mag, 1) }) : null, o.opacity != null ? t('sky.card.opacity', { n: o.opacity }) : null].filter((x): x is string => !!x)
  let verdict: string[] = []
  if (v) {
    verdict = v.state === 'never_rises' ? [t('sky.verdict.never_rises')]
      : v.now.above_limit ? [t('sky.verdict.up'), t('sky.verdict.high', { alt: num(v.now.alt_deg) }), dirWord(v.now.az_deg)]
        : v.now.alt_deg >= 0 ? [t('sky.verdict.low', { limit: num(v.limit_deg) }), t('sky.verdict.high', { alt: num(v.now.alt_deg) }), dirWord(v.now.az_deg)]
          : [t('sky.verdict.down')]
  }
  const reason = goReason(status, v, o.name, tz)
  return (
    <section className="sky-card" aria-label={o.name} data-testid="sky-card">
      <div className="sky-card-scroll" data-testid="sky-card-scroll" ref={scrollRef}>
      <header className="sky-card-head">
        <div>
          <h3>{o.name}</h3>
          {common && <p className="sky-common">{common}</p>}
        </div>
        <button type="button" className="sky-x" onClick={close} aria-label={t('sky.card.close')}><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
      </header>
      <ul className="sky-dots sky-meta" data-testid="sky-meta">{meta.map((m) => <li key={m}>{m}</li>)}</ul>
      <OwnMark o={o} />
      {v ? (
        <>
          <div className="sky-verdict-row"><ToneIcon tone={v.now.above_limit ? 'ok' : 'warn'} size={14} /><ul className="sky-dots sky-verdict" data-testid="sky-verdict">{verdict.map((x) => <li key={x}>{x}</li>)}</ul></div>
          <dl className="sky-facts" data-testid="sky-facts">
            {v.transit != null && v.transit_alt_deg != null && <><dt>{t('sky.facts.highest')}</dt><dd>{t('sky.facts.highest_value', { alt: num(v.transit_alt_deg), time: clock(v.transit, tz) })}</dd></>}
            {v.now.alt_deg >= 0 && v.set != null && <><dt>{t('sky.facts.sets')}</dt><dd>{clock(v.set, tz)}</dd></>}
            {v.now.alt_deg < 0 && v.rise != null && <><dt>{t('sky.facts.rises')}</dt><dd>{clock(v.rise, tz)}</dd></>}
            <dt>{t('sky.facts.moon')}</dt><dd>{t('sky.facts.moon_value', { sep: num(v.moon.separation_deg) })}</dd>
          </dl>
          <p className="hint-text sky-geometric">{t('sky.card.geometric')}</p>
        </>
      ) : (
        <div className="needs sky-note" role="note" data-testid="sky-nosite">
          <b>{t('sky.nosite.title')}</b><p>{t('sky.nosite.text')}</p>
          <div className="btnrow"><button type="button" onClick={() => openSettings('site')}>{t('sky.nosite.open')}</button></div>
        </div>
      )}
      <FramingBlock o={o} status={status} />
      <AddToList id={o.id} name={o.name} />
      </div>
      <GotoFoot id={o.id} name={o.name} why={reason} status={status} vis={v} toAim={toAim} openSite={() => openSettings('site')} />
    </section>
  )
}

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
const readLevel = (): Level => { try { const v = localStorage.getItem('rf-sky-panel'); return LEVELS.includes(v as Level) ? (v as Level) : 'half' } catch { return 'half' } }
const nextLevel = (l: Level): Level => { const n = LEVELS[(LEVELS.indexOf(l) + 1) % LEVELS.length]; try { localStorage.setItem('rf-sky-panel', n) } catch { /* kept for this visit only */ } return n }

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
  const [mapState, setMapState] = useState<MapState>('loading')
  const [covered, setCovered] = useState<Covered>(NOTHING)
  const [widthBus] = useState(makeWidthBus)
  countRender('SkySheet')
  const [level, setLevel] = useState<Level>(readLevel)
  const mapApi = useRef<MapApi | null>(null)
  const [layersOpen, setLayersOpen] = useState(false)
  const [timeOffset, setTimeOffset] = useState(0)
  const [framed, setFramed] = useState(false)
  const hasField = !!fieldRect(status)
  const layerKey = `rf-sky-layers-${profileOf(status)}`
  const [choice, setChoice] = useState<Record<string, boolean>>(() => { try { return readLayerChoice(localStorage.getItem(layerKey)) } catch { return {} } })
  const changeLayer = (id: string, on: boolean) => {
    const next = { ...choice, [id]: on }
    setChoice(next)
    // only what differs from the component's own defaults is kept on this phone, per profile
    try { const kept = layerChanges(mapApi.current?.layerDefs() ?? [], next); if (Object.keys(kept).length) localStorage.setItem(layerKey, JSON.stringify(kept)); else localStorage.removeItem(layerKey) } catch { /* kept for this visit only */ }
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
    if (search.s === 'ok' && search.objects.length) {
      body = (
        <ResultsList objects={search.objects} onPick={pick} />
      )
    } else if (search.s === 'ok') {
      body = <div className="sky-empty" role="status" data-testid="sky-none"><b>{t('sky.none.title', { text: search.q })}</b><p>{t('sky.none.text')}</p></div>
    } else if (search.s === 'problem') {
      body = <ProblemNote p={search.problem} />
    } else body = <p className="hint-text sky-empty" role="status">{t('sky.searching')}</p>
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
          {recording && <div className="needs sky-note" role="note" data-testid="sky-rec-note"><b>{t('sky.waits.title')}</b><p>{t('sky.waits.text')}</p></div>}
        </>
      } />
    )
  }

  return (
    <div className="sky-sheet" ref={sheet} role="dialog" aria-label={t('sky.title')} data-testid="sky-sheet" data-behind={behind ? '1' : undefined} style={{ ['--sky-kb' as string]: `${kb}px` }}>
      <header className="sky-head">
        <button type="button" className="sky-back" onClick={closeSky} aria-label={t('sky.back_aria')} data-tour="sky-back"><svg viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M8 2L4 6l4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg><span>{t('sky.back')}</span></button>
        <h2 className="sky-title">{t('sky.title')}</h2>
        <div className="sky-search" data-tour="sky-search">
          <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><circle cx="8.5" cy="8.5" r="5.5" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M13 13l4 4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" /></svg>
          <input ref={input} type="search" enterKeyHint="search" autoComplete="off" autoCapitalize="off" spellCheck={false} maxLength={64} value={query} onChange={(e) => setQuery(e.target.value)} onFocus={(e) => e.currentTarget.select()} placeholder={t('sky.search_placeholder')} aria-label={t('sky.search_label')} data-testid="sky-search" />
        </div>
        <button type="button" className="sky-help" onClick={openGuides} aria-label={t('sky.guides')}>?</button>
      </header>
      {recording && status && <RecBar status={status} />}
      <div className="sky-mapwrap" ref={mapWrap} data-hidden={typing ? '1' : undefined} style={{ ['--sky-cov-t' as string]: `${covered.top}px`, ['--sky-cov-b' as string]: `${covered.bottom}px`, ['--sky-cov-r' as string]: `${covered.right}px` }}>
        <SkyMap status={status} theme={appTheme} selectedId={route.id} covered={covered} layers={choice} timeOffset={timeOffset} onFramed={setFramed} apiRef={mapApi} onSuggest={suggest} onState={setMapState} onWidth={widthBus.emit} />
        {!typing && (
          <div className="sky-tools" data-testid="sky-tools">
            <div className="sky-tools-left">
              <button type="button" className="sky-layers-btn" onClick={() => setLayersOpen((v) => !v)} aria-expanded={layersOpen} data-tour="sky-layers" data-testid="sky-layers-open">
                <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M10 3l7 3.5-7 3.5-7-3.5zM3 10l7 3.5 7-3.5M3 13.5L10 17l7-3.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" strokeLinecap="round" /></svg>
                <span>{t('sky.layers.button')}</span>
              </button>
            </div>
            {mapState === 'ready' && <TimeBar nowMs={status?.server_time_unix_ms} offsetOf={(p) => mapApi.current?.scrubOffset(p) ?? p * 3 * 86400} onOffset={setTimeOffset} />}
            {mapState === 'ready' && (
            <div className="sky-tools-right">
              <SkyWidth bus={widthBus} />
              <button type="button" className="sky-tool" onClick={() => mapApi.current?.zoom(1 / 1.6)} aria-label={t('sky.map.zoom_in')} data-testid="sky-zoom-in"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
              <button type="button" className="sky-tool" onClick={() => mapApi.current?.zoom(1.6)} aria-label={t('sky.map.zoom_out')} data-testid="sky-zoom-out"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><path d="M3 8h10" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
              <button type="button" className="sky-tool" onClick={() => mapApi.current?.frame()} disabled={!hasField} aria-pressed={framed} aria-label={!hasField ? t('sky.map.frame_needs') : framed ? t('sky.map.frame_back') : t('sky.map.frame')} title={!hasField ? t('sky.map.frame_needs') : undefined} data-testid="sky-frame"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><path d="M2 5V2h3M11 2h3v3M14 11v3h-3M5 14H2v-3" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" /><rect x="5.5" y="5.5" width="5" height="5" rx="1" fill="none" stroke="currentColor" strokeWidth="1.4" /></svg></button>
              <button type="button" className="sky-tool" onClick={() => mapApi.current?.recentre()} aria-label={t('sky.map.recentre')} data-testid="sky-recentre"><svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true"><circle cx="8" cy="8" r="3.2" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M8 1v3M8 12v3M1 8h3M12 8h3" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" /></svg></button>
            </div>
            )}
          </div>
        )}
      </div>
      <div className="sky-body sky-panel" data-testid="sky-body" data-tour="sky-panel" ref={panel} data-mode={mode} data-h={level}>
        {mode !== 'results' && <button type="button" className="sky-handle" onClick={() => setLevel(nextLevel)} aria-label={t('sky.panel.size')} data-testid="sky-handle"><i aria-hidden="true" /></button>}
        {mode === 'layers' ? <LayersSheet defs={mapApi.current?.layerDefs() ?? []} state={choice} onChange={changeLayer} onClose={() => setLayersOpen(false)} /> : body}
      </div>
      {status && <StopStrip status={status} connected={connected} arrived={arrived} toCamera={toCamera} />}
    </div>
  )
}
