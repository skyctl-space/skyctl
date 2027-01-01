import { ProfileId } from '../profile'
import { t, fmtNumber } from '../i18n'

/**
 * Coming up (#1389): the next eight weeks of sky events (`GET /api/sky/events`), as rows. The server computes the events; this file only says them in words
 * (one key per sentence, ADR 0053) and orders them for the profile. The profile orders and never hides (ADR 0021).
 */
export interface SkyEvent {
  kind: 'moon_phase' | 'moon_conjunction' | 'conjunction' | 'opposition' | 'greatest_elongation' | 'meteor_shower' | 'solar_eclipse' | 'lunar_eclipse'
  t: number; t_local: string; body?: string; other?: string; phase?: string; value?: number; alt_deg?: number
  name?: string; zhr?: number; moon_illuminated?: number; here?: { visible: boolean }
}
export interface EventRow { key: string; t: number; kind: SkyEvent['kind']; title: string; sub: string; dim: boolean; night: string }

const PLANETS = ['mercury', 'venus', 'mars', 'jupiter', 'saturn', 'uranus', 'neptune']
const body = (id?: string) => (id && (PLANETS.includes(id) || id === 'moon' || id === 'sun') ? t(`coming.body.${id}`) : (id ?? ''))

/** The evening of the night an event belongs to (`YYYY-MM-DD`, the site's local date; before noon it is the evening before). `hour` is the local hour the server says (`t_local`). */
export function nightOf(unix: number, tz: string | undefined, hour: number): string {
  const parts = (zone?: string) => {
    const [y, m, d] = new Date(unix * 1000).toLocaleDateString('en-CA', { timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit' }).split('-').map(Number) // en-CA is YYYY-MM-DD
    return { y, m, d }
  }
  let p
  try { p = parts(tz) } catch { p = parts() }
  return new Date(Date.UTC(p.y, p.m - 1, p.d - (hour < 12 ? 1 : 0))).toISOString().slice(0, 10)
}

export function describe(e: SkyEvent, tz?: string): EventRow {
  let title = '', sub = ''
  const below = e.alt_deg != null && e.alt_deg < 0
  switch (e.kind) {
    case 'moon_phase':
      title = t(`coming.phase.${e.phase}`)
      sub = t(`coming.phase_note.${e.phase}`)
      break
    case 'moon_conjunction': case 'conjunction':
      title = t('coming.near', { a: body(e.body), b: body(e.other) })
      sub = t('coming.apart', { deg: fmtNumber(e.value ?? 0, { maximumFractionDigits: 1 }), time: e.t_local })
      break
    case 'opposition':
      title = t('coming.opposition', { body: body(e.body) })
      sub = t('coming.opposition_note')
      break
    case 'greatest_elongation':
      title = t('coming.elongation', { body: body(e.body) })
      sub = t(e.phase === 'east' ? 'coming.elongation_east' : 'coming.elongation_west', { deg: fmtNumber(e.value ?? 0, { maximumFractionDigits: 0 }) })
      break
    case 'meteor_shower':
      title = t('coming.shower', { name: t(`coming.shower_name.${e.name}`) })
      sub = t('coming.shower_note', { zhr: e.zhr ?? 0, pct: Math.round((e.moon_illuminated ?? 0) * 100) })
      break
    case 'solar_eclipse': case 'lunar_eclipse':
      title = t(`coming.${e.kind}.${e.phase}`)
      sub = e.here && !e.here.visible ? t('coming.eclipse_hidden') : t('coming.eclipse_seen')
      break
  }
  const hidden = (e.kind === 'solar_eclipse' || e.kind === 'lunar_eclipse') && !!e.here && !e.here.visible
  const lowSky = below && e.kind !== 'moon_phase' && e.kind !== 'solar_eclipse' && e.kind !== 'lunar_eclipse'
  if (lowSky) sub = `${sub} · ${t('coming.below')}`
  return { key: `${e.kind}:${e.body ?? e.name ?? ''}:${e.other ?? ''}:${e.t}`, t: e.t, kind: e.kind, title, sub, dim: hidden || lowSky, night: nightOf(e.t, tz, Number(e.t_local.slice(0, 2))) }
}

/** Which events lead, by profile: planets first on the planet profile, the phases on the Moon's, the eclipses on the Sun's, the new Moons and showers on deep sky. */
const lead: Record<string, (e: SkyEvent) => boolean> = {
  planet: (e) => e.kind === 'opposition' || e.kind === 'greatest_elongation' || e.kind === 'conjunction' || e.kind === 'moon_conjunction',
  moon: (e) => e.kind === 'moon_phase' || e.kind === 'moon_conjunction' || e.kind === 'lunar_eclipse',
  sun: (e) => e.kind === 'solar_eclipse' || e.kind === 'lunar_eclipse',
  deep: (e) => (e.kind === 'moon_phase' && (e.phase === 'new' || e.phase === 'full')) || e.kind === 'meteor_shower',
}
const group = (p: ProfileId): string => (p === 'planet' ? 'planet' : p === 'moon' ? 'moon' : p === 'sun_white' || p === 'sun_ha' ? 'sun' : 'deep')
/** The showers are the last on the Sun and planet profiles (a shower is not what they are for); they are still in the list. */
const rank = (p: ProfileId, e: SkyEvent) => (lead[group(p)](e) ? 0 : e.kind === 'meteor_shower' && (group(p) === 'sun' || group(p) === 'planet') ? 2 : 1)

export function orderEvents(p: ProfileId, events: SkyEvent[], rows = 8): SkyEvent[] {
  return events.map((e, i) => ({ e, i })).sort((a, b) => rank(p, a.e) - rank(p, b.e) || a.i - b.i).slice(0, rows).map((x) => x.e).sort((a, b) => a.t - b.t)
}
