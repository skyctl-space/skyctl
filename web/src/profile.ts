import { Status } from './api'
import { t } from './i18n'

/** What is being imaged. The profile changes words and what is enabled; it never hides a control and the API refuses nothing. */
export type ProfileId = 'sun_white' | 'sun_ha' | 'moon' | 'planet' | 'deep_sky' | 'other'

type ProfileRow = { id: ProfileId; label: string; /** one line, under the picker */ short: string; /** the longer sentence, behind "What is this?" */ blurb: string; /** the tracking rate that suits it, for the one-tap offer on Aim (null: nothing assumed) */ rate: 'solar' | 'lunar' | 'sidereal' | null }
// the words are read when they are used (getters), so a change of language shows at once
export const PROFILES: ProfileRow[] = [
  { id: 'sun_white', get label() { return t('profile.sun_white.label') }, get short() { return t('profile.sun_white.short') }, get blurb() { return t('profile.sun_white.blurb') }, rate: 'solar' },
  { id: 'sun_ha', get label() { return t('profile.sun_ha.label') }, get short() { return t('profile.sun_ha.short') }, get blurb() { return t('profile.sun_ha.blurb') }, rate: 'solar' },
  { id: 'moon', get label() { return t('profile.moon.label') }, get short() { return t('profile.moon.short') }, get blurb() { return t('profile.moon.blurb') }, rate: 'lunar' },
  { id: 'planet', get label() { return t('profile.planet.label') }, get short() { return t('profile.planet.short') }, get blurb() { return t('profile.planet.blurb') }, rate: 'sidereal' },
  { id: 'deep_sky', get label() { return t('profile.deep_sky.label') }, get short() { return t('profile.deep_sky.short') }, get blurb() { return t('profile.deep_sky.blurb') }, rate: 'sidereal' },
  { id: 'other', get label() { return t('profile.other.label') }, get short() { return t('profile.other.short') }, get blurb() { return t('profile.other.blurb') }, rate: null },
]

export const profileOf = (status: Status | null | undefined): ProfileId => (status?.profile as ProfileId | undefined) ?? 'sun_ha'
/** Profiles whose pictures hold stars and name no body: the plate solver, the star measures and the star anchor apply (`other`, and `deep_sky`, ADR 0087). */
export const isStarry = (p: ProfileId) => p === 'other' || p === 'deep_sky'
export const isSun = (p: ProfileId) => p === 'sun_white' || p === 'sun_ha'

/** The noun the copy uses for the thing in the picture. */
export function noun(p: ProfileId): string {
  return p === 'moon' ? t('profile.noun.moon') : p === 'planet' ? t('profile.noun.planet') : p === 'other' || p === 'deep_sky' ? t('profile.noun.other') : t('profile.noun.sun')
}

/** Things a profile can switch off. `why` gives the reason shown under the greyed control, or null when it is available. */
export type Feature = 'corona' | 'prominence' | 'limb' | 'edgeCircle' | 'lanes' | 'flip' | 'planetTracker' | 'pauseGuide' | 'names'

const WHY: Record<Feature, { not: ProfileId[]; key: string }> = {
  corona: { not: ['moon', 'planet', 'deep_sky', 'other'], key: 'profile.why.corona' },
  prominence: { not: ['moon', 'planet', 'deep_sky', 'other'], key: 'profile.why.prominence' },
  limb: { not: ['planet'], key: 'profile.why.limb' },
  edgeCircle: { not: ['planet'], key: 'profile.why.edge_circle' },
  lanes: { not: ['planet'], key: 'profile.why.lanes' },
  planetTracker: { not: ['sun_white', 'sun_ha', 'moon', 'deep_sky', 'other'], key: 'profile.why.planet_tracker' },
  pauseGuide: { not: ['planet'], key: 'profile.why.pause_guide' },
  names: { not: ['sun_white', 'sun_ha', 'deep_sky', 'other'], key: 'profile.why.names' },
  flip: { not: ['deep_sky', 'other'], key: 'profile.why.flip' },
}

export function why(p: ProfileId, f: Feature): string | null {
  return WHY[f].not.includes(p) ? t(WHY[f].key) : null
}

/** The profile a Go to target belongs to, so Aim can offer the switch. */
export function profileForTarget(target: string): ProfileId | null {
  return target === 'sun' ? null : target === 'moon' ? 'moon' : 'planet'
}

/**
 * Clipping as the profile judges it. A planet covers a tenth of a percent of the frame, so "more than 0.1 % of the pixels at full scale"
 * can never be true of it before the whole planet is white: for the planet profile the brightest part of the picture (status
 * `camera.peak`, the 99.99th percentile) is what is checked.
 */
export function clipping(cam: { saturated: number; peak?: number }, p: ProfileId): { clipped: boolean; value: string; label: string; help: string } {
  if (p === 'planet') {
    const peak = cam.peak ?? 0
    return { clipped: peak >= 0.98, value: `${Math.round(peak * 100)}%`, label: t('profile.planet_at_full_scale'), help: t('profile.the_brightest_part_of_the') }
  }
  return { clipped: cam.saturated > 0.001, value: `${(cam.saturated * 100).toFixed(1)}%`, label: 'clipping', help: t('profile.pixels_at_full_scale_reduce') }
}
