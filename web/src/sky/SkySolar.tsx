import { useEffect, useState } from 'react'
import { Status } from '../api'
import { t } from '../i18n'
import { ProfileId, isSun, profileOf } from '../profile'
import { separation } from '../components/GotoCard'
import { usePick } from './pick'
import { objectCard, Visibility } from './skyApi'
import { formatTime } from '../timeofday'
import { ComingUp, useEvents } from './ComingUp'
import { MoonTerminator } from './MoonTerminator'
import { setMapOffset } from './mapTime'
import './solar.css'

/**
 * The Solar system part of the Sky sheet (milestone I10, ADR 0021): the profile chooses what the sheet opens on and in what order, it never locks anything.
 * The rows come from the status the page already has (`sky_targets`, the one model of where the bodies are), a row opens the object's CARD and never
 * moves the mount (R5); a body that is down is quieter with its reason in words, and still opens. The 15 degrees are the server's Sun guard
 * (`SUN_GUARD_DEG`): the server decides, this line only says so first.
 */
export type SolarTab = 'tonight' | 'solar' | 'recent' | 'lists'
const SUN_GUARD_DEG = 15

/** The tab the sheet opens on for a profile, when the person has not chosen one: the bodies for the Sun, the Moon and the planets. */
export const defaultTab = (p: ProfileId): SolarTab => (p === 'other' || p === 'deep_sky' ? 'tonight' : 'solar')
// `other` (deep sky) opens on Tonight (SkyTonight.tsx, GET /api/sky/tonight); search is in the head on every profile.

/** The order of the tabs: the bodies first on the Sun, Moon and planet profiles, last on `other` (deep sky first). */
export const tabOrder = (p: ProfileId): SolarTab[] => (p === 'other' || p === 'deep_sky' ? ['tonight', 'recent', 'lists', 'solar'] : ['solar', 'recent', 'lists'])

type Body = NonNullable<Status['sky_targets']>[number]

/** The Sun is not in `sky_targets` (its numbers are `sky_sun`, the one model of the Sun): the rows put it first of the bodies. */
export function allBodies(status: Status | null): Body[] {
  const s = status?.sky_sun
  return [...(s ? [{ id: 'sun', name: 'Sun', altitude_deg: s.altitude_deg, azimuth_deg: s.azimuth_deg, ra_hours: s.ra_hours, dec_deg: s.dec_deg }] : []), ...(status?.sky_targets ?? []).filter((b) => b.id !== 'sun')]
}

const DIRS = ['sky.dir.n', 'sky.dir.ne', 'sky.dir.e', 'sky.dir.se', 'sky.dir.s', 'sky.dir.sw', 'sky.dir.w', 'sky.dir.nw']
const dirWord = (az: number) => t(DIRS[Math.round((((az % 360) + 360) % 360) / 45) % 8])
const clock = (unix: number, tz?: string) => {
  const f = (zone?: string) => formatTime(new Date(unix * 1000), { hour: '2-digit', minute: '2-digit', timeZone: zone })
  try { return f(tz) } catch { return f() }
}

/** The order of the rows, by profile: planets by what is up now (highest first) on the planet profile; the Moon first on the Moon profile; the Sun first on the Sun's. */
export function orderBodies(p: ProfileId, bodies: Body[]): Body[] {
  const byAlt = (a: Body, b: Body) => b.altitude_deg - a.altitude_deg
  const sun = bodies.filter((b) => b.id === 'sun')
  const moon = bodies.filter((b) => b.id === 'moon')
  const planets = bodies.filter((b) => b.id !== 'sun' && b.id !== 'moon')
  if (p === 'planet') { const up = planets.filter((b) => b.altitude_deg >= 0).sort(byAlt), down = planets.filter((b) => b.altitude_deg < 0).sort(byAlt); return [...up, ...down, ...moon, ...sun] }
  if (p === 'moon') return [...moon, ...sun, ...planets.sort(byAlt)]
  if (p === 'other' || p === 'deep_sky') return [...moon, ...planets.sort(byAlt), ...sun]
  return [...sun, ...moon, ...planets.sort(byAlt)]
}

/** The lit part of the Moon and whether it grows, from the same positions of the Sun and the Moon the status carries (display only). */
export function moonPhase(bodies: Body[]): { percent: number; waxing: boolean } | null {
  const sun = bodies.find((b) => b.id === 'sun'), moon = bodies.find((b) => b.id === 'moon')
  if (!sun || !moon) return null
  const elong = separation(sun.ra_hours, sun.dec_deg, moon.ra_hours, moon.dec_deg)
  const ahead = (((moon.ra_hours - sun.ra_hours) % 24) + 24) % 24 // the Moon east of the Sun grows
  return { percent: Math.round(((1 - Math.cos((elong * Math.PI) / 180)) / 2) * 100), waxing: ahead > 0 && ahead < 12 }
}

function MoonLine({ status, bodies }: { status: Status; bodies: Body[] }) {
  const ph = moonPhase(bodies)
  const [vis, setVis] = useState<Visibility | null>(null)
  const tz = status.server_tz?.name
  useEffect(() => {
    const ctl = new AbortController()
    void objectCard('body:Moon', ctl.signal).then((r) => { if (r.ok && !ctl.signal.aborted) setVis(r.value.visibility) })
    return () => ctl.abort()
  }, [])
  const parts = [
    ph ? t(ph.waxing ? 'sky.solar.phase_waxing' : 'sky.solar.phase_waning', { percent: ph.percent }) : null,
    vis?.rise != null && vis.now.alt_deg < 0 ? t('sky.solar.moon_rises', { time: clock(vis.rise, tz) }) : null,
    vis?.set != null && vis.now.alt_deg >= 0 ? t('sky.solar.moon_sets', { time: clock(vis.set, tz) }) : null,
  ].filter((x): x is string => !!x)
  return parts.length ? <ul className="sky-dots sky-row-meta" data-testid="sky-moon-line">{parts.map((x) => <li key={x}>{x}</li>)}</ul> : null
}

/** `coming`: the Sky sheet adds Coming up under the bodies (its tap moves the map of the sheet; the deep-sky search pop-over has its own, in the night picker). */
export function SolarList({ status, coming = false }: { status: Status | null; coming?: boolean }) {
  const pick = usePick()
  const profile = profileOf(status)
  const events = useEvents()
  const bodies = allBodies(status)
  if (!bodies.length) return <div className="needs sky-note" role="note" data-testid="sky-solar-nosite"><p>{t('sky.solar.no_site')}</p></div>
  const sun = bodies.find((b) => b.id === 'sun')
  const sunUp = !!sun && sun.altitude_deg > -1
  const rows = orderBodies(profile, bodies)
  const why = (b: Body): string[] => {
    const out: string[] = []
    out.push(b.altitude_deg >= 0 ? t('sky.solar.up', { alt: Math.round(b.altitude_deg), dir: dirWord(b.azimuth_deg) }) : t('sky.solar.below'))
    if (b.id !== 'sun' && sun && sunUp) {
      const sep = separation(b.ra_hours, b.dec_deg, sun.ra_hours, sun.dec_deg)
      if (sep < SUN_GUARD_DEG) out.push(t('sky.solar.near_sun', { deg: Math.round(sep) }))
    }
    return out
  }
  return (
    <div className="sky-solar" data-testid="sky-solar" data-profile={profile}>
      {isSun(profile) && <div className="needs sky-note" role="note" data-testid="sky-sun-safety"><b>{t('sky.solar.sun_title')}</b><p>{t('sky.solar.sun_text')}</p></div>}
      {!isSun(profile) && sunUp && <p className="hint-text" data-testid="sky-daytime">{t('sky.solar.daytime')}</p>}
      <p className="hint-text sky-solar-order">{isSun(profile) ? t('sky.solar.order_sun') : profile === 'planet' ? t('sky.solar.order_planets') : null}</p>
      <ul className="sky-results" aria-label={t('sky.solar.list')}>
        {rows.map((b) => {
          const down = b.altitude_deg < 0
          return (
            <li key={b.id}>
              <button type="button" className={`sky-row sky-solar-row${down ? ' down' : ''}`} onClick={() => pick(`body:${b.name}`)} data-testid="sky-solar-row" data-body={b.id}>
                <span className="sky-row-name">{b.name}</span>
                <ul className="sky-dots sky-row-meta">{why(b).map((x) => <li key={x}>{x}</li>)}</ul>
                {b.id === 'moon' && (profile === 'moon' || profile === 'other' || profile === 'deep_sky') ? <MoonLine status={status!} bodies={bodies} /> : null}
              </button>
              {coming && b.id === 'moon' && <MoonTerminator openByProfile={profile === 'moon'} />}
            </li>
          )
        })}
      </ul>
      {coming && <ComingUp onMap events={events} profile={profile} tz={status?.server_tz?.name} onPick={(r) => setMapOffset(r.t - Math.floor(Date.now() / 1000), r.title)} />}
    </div>
  )
}
