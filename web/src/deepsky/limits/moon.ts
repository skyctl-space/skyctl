import type { Constraints, PlanBlock } from '../plan/api'

/** The one Moon choice of a target (approved 2026-12-23): does not matter, far enough (and not too lit) while it is up, or only when it is down. */
export type MoonRule = 'none' | 'far' | 'down'
export const FAR_DEG = 40

export const moonOf = (c: Constraints | undefined): MoonRule => (c?.moon_down_only ? 'down' : c?.moon_min_sep_deg != null || c?.moon_max_illumination_pct != null ? 'far' : 'none')

/** Narrowband filters (Ha, OIII, SII and dual-band ones) stand the Moon; anything else, a colour camera included, is broadband. */
const NARROW = /^(h(a|-?alpha| alpha|-a)?$|o-? ?(iii|3)|s-? ?(ii|2)$)|extreme|enhance|ultimate|duo|dual|narrow|\bnb\b/
export const narrowband = (blocks: PlanBlock[]) => blocks.length > 0 && blocks.every((b) => { const f = (b.filter ?? '').trim().toLowerCase(); return f !== 'h' && NARROW.test(f) })
export const ruleFor = (blocks: PlanBlock[]): MoonRule => (narrowband(blocks) ? 'far' : 'down')

/** The constraints with this Moon choice; the other choices' fields are cleared. */
export function setMoon(c: Constraints | undefined, rule: MoonRule): Constraints {
  const next: Constraints = { ...(c ?? {}) }
  delete next.moon_min_sep_deg; delete next.moon_max_illumination_pct; delete next.moon_down_only
  if (rule === 'far') { next.moon_min_sep_deg = c?.moon_min_sep_deg ?? FAR_DEG; if (c?.moon_max_illumination_pct != null) next.moon_max_illumination_pct = c.moon_max_illumination_pct }
  if (rule === 'down') next.moon_down_only = true
  return next
}

/** What a new target starts with: a rule the plan's defaults already say stays. */
export const withMoonRule = (c: Constraints | undefined, blocks: PlanBlock[]): Constraints => (moonOf(c) !== 'none' ? { ...c } : setMoon(c, ruleFor(blocks)))
