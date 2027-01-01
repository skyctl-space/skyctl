import { useMapOffset } from './mapTime'
import { ReactNode, useEffect, useState } from 'react'
import type { Status } from '../api'
import { t } from '../i18n'
import { ErrorLine, ToneIcon } from '../components/ui'
import { openSettings } from '../boxsettings/route'
import { AddToList, OwnMark } from './AddToList'
import { FramingBlock } from './Framing'
import { GotoFoot, Why } from './GotoFoot'
import { useMoreBelow } from './moreBelow'
import { objectCard, ObjectAnswer, Problem, Visibility } from './skyApi'
import { formatTime } from '../timeofday'
import { useEntry } from '../entry'
import { WhereToLook } from './WhereToLook'
import { PlanActions } from '../deepsky/plan/PlanActions'
import { LiveStackFromMap } from '../deepsky/capture/LiveStackFromMap'

/** The object card of the Sky sheet (search answer, visibility, Framing block, Add to list, Go to), shared by the sheet and the deep-sky Plan map until the target card exists. */
const KIND_KEYS: Record<string, string> = {
  galaxy: 'sky.type.galaxy', galaxy_group: 'sky.type.galaxy_group', globular_cluster: 'sky.type.globular_cluster', open_cluster: 'sky.type.open_cluster',
  cluster_nebula: 'sky.type.cluster_nebula', planetary_nebula: 'sky.type.planetary_nebula', emission_nebula: 'sky.type.emission_nebula',
  reflection_nebula: 'sky.type.reflection_nebula', dark_nebula: 'sky.type.dark_nebula', nebula: 'sky.type.nebula',
  supernova_remnant: 'sky.type.supernova_remnant', star_group: 'sky.type.star_group', nova: 'sky.type.nova', other: 'sky.type.other',
  star: 'sky.type.star', sun: 'sky.type.sun', moon: 'sky.type.moon', planet: 'sky.type.planet',
}
export const kindWord = (k: string) => t(KIND_KEYS[k] ?? 'sky.type.other')

export const RECENTS = 'rf-sky-recents'
export interface Recent { id: string; name: string; kind: string }
export const readRecents = (): Recent[] => {
  try { const v = JSON.parse(localStorage.getItem(RECENTS) ?? '[]'); return Array.isArray(v) ? v.filter((r) => r && typeof r.id === 'string' && typeof r.name === 'string').slice(0, 8) : [] } catch { return [] }
}
export const remember = (o: { id: string; name: string; kind: string }) => {
  try { localStorage.setItem(RECENTS, JSON.stringify([{ id: o.id, name: o.name, kind: o.kind }, ...readRecents().filter((r) => r.id !== o.id)].slice(0, 8))) } catch { /* not kept: still works */ }
}

export function clock(unix: number | null | undefined, tz?: string): string {
  if (unix == null) return ''
  const f = (zone?: string) => formatTime(new Date(unix * 1000), { hour: '2-digit', minute: '2-digit', timeZone: zone })
  try { return f(tz) } catch { return f() }
}
export const num = (v: number, digits = 0) => v.toFixed(digits)

export type Card = { s: 'loading' } | { s: 'ok'; a: ObjectAnswer } | { s: 'problem'; problem: Problem }
export function useCard(id: string | null): Card | null {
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
export function ProblemNote({ p, tone = 'warn', id }: { p: Problem; tone?: 'warn' | 'info'; id?: string | null }) {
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
export function goReason(status: Status | null, vis: Visibility | null | undefined, name: string, tz?: string, mapped = false): Why | null {
  // the map shows another date or time (a tap in Coming up, the strip): the mount would go to where the body is NOW, which is not what the map shows
  if (mapped) return { key: 'maptime', text: t('sky.goto.maptime') }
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

/** The box says `never_rises` of anything that never gets above the limit: an object that does rise, and stays under it, says so. */
const neverRises = (v: Visibility) => (v.transit_alt_deg != null && v.transit_alt_deg > 0 ? t('sky.verdict.never_above', { limit: num(v.limit_deg) }) : t('sky.verdict.never_rises'))

/** `slots` are for the Plan's target card (the Target tab): what it adds after the facts (the altitude curve) and in place of the two plan buttons (the target's own line and actions). */
export interface CardSlots { facts?: ReactNode; actions?: ReactNode }
export function ObjectCard({ a, status, close, toAim, readOnly = false, slots, listMenu = false }: { a: ObjectAnswer; status: Status | null; close: () => void; toAim: () => void; readOnly?: boolean; slots?: CardSlots; listMenu?: boolean }) {
  const [menu, setMenu] = useState(false)
  const scrollRef = useMoreBelow()
  const deep = useEntry() === 'deepsky'
  const o = a.object, v = a.visibility
  const tz = status?.server_tz?.name
  const common = o.names.find((n) => !o.name.includes(n)) ?? ''
  const size = sizeText(o)
  const meta = [kindWord(o.kind), size, o.constellation, o.mag != null ? t('sky.card.mag', { mag: num(o.mag, 1) }) : null, o.opacity != null ? t('sky.card.opacity', { n: o.opacity }) : null].filter((x): x is string => !!x)
  let verdict: string[] = []
  if (v) {
    verdict = v.state === 'never_rises' ? [neverRises(v)]
      : v.now.above_limit ? [t('sky.verdict.up'), t('sky.verdict.high', { alt: num(v.now.alt_deg) })]
        : v.now.alt_deg >= 0 ? [t('sky.verdict.low', { limit: num(v.limit_deg) }), t('sky.verdict.high', { alt: num(v.now.alt_deg) })]
          : [t('sky.verdict.down')]
  }
  const mapped = useMapOffset() !== 0
  const reason = goReason(status, v, o.name, tz, mapped)
  return (
    <section className="sky-card" aria-label={o.name} data-testid="sky-card">
      <div className="sky-card-scroll" data-testid="sky-card-scroll" ref={scrollRef}>
      <header className="sky-card-head">
        <div>
          <h3 title={o.name}>{o.name}</h3>
          {common && <p className="sky-common">{common}</p>}
        </div>
        {listMenu && !readOnly && <button type="button" className="sky-x sky-more" onClick={() => setMenu((m) => !m)} aria-expanded={menu} aria-label={t('sky.card.more')} data-testid="sky-card-menu"><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><circle cx="3" cy="8" r="1.4" fill="currentColor" /><circle cx="8" cy="8" r="1.4" fill="currentColor" /><circle cx="13" cy="8" r="1.4" fill="currentColor" /></svg></button>}
        <button type="button" className="sky-x" onClick={close} aria-label={t('sky.card.close')}><svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg></button>
      </header>
      <ul className="sky-dots sky-meta" data-testid="sky-meta">{meta.map((m) => <li key={m}>{m}</li>)}</ul>
      <OwnMark o={o} />
      <WhereToLook o={o} vis={v} status={status} />
      {listMenu && !readOnly && menu && <AddToList id={o.id} name={o.name} />}
      {v ? (
        <>
          <div className="sky-verdict-row"><ToneIcon tone={v.now.above_limit ? 'ok' : 'warn'} size={14} /><ul className="sky-dots sky-verdict" data-testid="sky-verdict">{verdict.map((x) => <li key={x}>{x}</li>)}</ul></div>
          <dl className="sky-facts" data-testid="sky-facts">
            {v.transit != null && v.transit_alt_deg != null && <><dt>{t('sky.facts.highest')}</dt><dd>{t('sky.facts.highest_value', { alt: num(v.transit_alt_deg), time: clock(v.transit, tz) })}</dd></>}
            {v.now.alt_deg >= 0 && v.set != null && <><dt>{t('sky.facts.sets')}</dt><dd>{clock(v.set, tz)}</dd></>}
            {v.now.alt_deg < 0 && v.rise != null && <><dt>{t('sky.facts.rises')}</dt><dd>{clock(v.rise, tz)}</dd></>}
            <dt>{t('sky.facts.moon')}</dt><dd>{t('sky.facts.moon_value', { sep: num(v.moon.separation_deg) })}</dd>
          </dl>
          {slots?.facts}
          <p className="hint-text sky-geometric">{t('sky.card.geometric')}</p>
        </>
      ) : (
        <div className="needs sky-note" role="note" data-testid="sky-nosite">
          <b>{t('sky.nosite.title')}</b><p>{t('sky.nosite.text')}</p>
          <div className="btnrow"><button type="button" onClick={() => openSettings('site')}>{t('sky.nosite.open')}</button></div>
        </div>
      )}
      <FramingBlock o={o} status={status} />
      {!readOnly && !listMenu && <AddToList id={o.id} name={o.name} />}
      {deep && (slots?.actions ?? <PlanActions id={o.id} name={o.name} phone={readOnly} />)}
      {deep && <LiveStackFromMap o={o} status={status} phone={readOnly} />}
      </div>
      {!readOnly && <GotoFoot id={o.id} name={o.name} why={reason} status={status} vis={v} toAim={toAim} openSite={() => openSettings('site')} />}
    </section>
  )
}
