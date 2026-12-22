// The built-in exposure presets of the Inspector (LRGB, L only, SHO, Ha + OIII, Colour camera). They fill the target's table in the page, matched to the names of the
// connected wheel's filters; no schema change and no user presets (cohesion/README.md, Q6). A preset the wheel cannot serve is greyed with the filter it lacks.
import type { PlanBlock } from '../plan/api'

export type PresetId = 'lrgb' | 'l_only' | 'sho' | 'ha_oiii' | 'colour'

/** The names a filter goes by; the first that the wheel has is used. */
const NAMES: Record<string, string[]> = {
  L: ['l', 'lum', 'luminance', 'clear'],
  R: ['r', 'red'],
  G: ['g', 'green'],
  B: ['b', 'blue'],
  Ha: ['ha', 'h-alpha', 'halpha', 'h alpha', 'h-a'],
  OIII: ['oiii', 'o3', 'o-iii', 'o iii'],
  SII: ['sii', 's2', 's-ii', 's ii'],
}

export const PRESETS: { id: PresetId; filters: string[] }[] = [
  { id: 'lrgb', filters: ['L', 'R', 'G', 'B'] },
  { id: 'l_only', filters: ['L'] },
  { id: 'sho', filters: ['SII', 'Ha', 'OIII'] },
  { id: 'ha_oiii', filters: ['Ha', 'OIII'] },
  { id: 'colour', filters: [] },
]

/** The wheel's own name for a preset filter, or null when it has none. */
export const wheelName = (key: string, wheel: string[]): string | null => {
  const names = NAMES[key] ?? [key.toLowerCase()]
  return wheel.find((w) => names.includes(w.trim().toLowerCase())) ?? null
}

/** What stops a preset: the first filter the wheel lacks (`wheel` null: no wheel at all), or null when it can be filled. */
export function presetMissing(id: PresetId, wheel: string[] | null): { filter: string } | { nowheel: true } | null {
  const p = PRESETS.find((x) => x.id === id)
  if (!p || p.filters.length === 0) return null
  if (!wheel) return { nowheel: true }
  const miss = p.filters.find((k) => !wheelName(k, wheel))
  return miss ? { filter: miss } : null
}

/** The blocks a preset makes: one per filter, each with the seconds, frames and gain of the target's first block (the colour camera: one block with no filter). */
export function presetBlocks(id: PresetId, wheel: string[] | null, old: PlanBlock[]): PlanBlock[] {
  const p = PRESETS.find((x) => x.id === id)
  const base = old[0]
  const names = !p || p.filters.length === 0 ? [''] : p.filters.map((k) => wheelName(k, wheel ?? []) ?? k)
  return names.map((filter, i) => ({ id: old[i]?.id ?? '', enabled: true, filter, exposure_s: base?.exposure_s || 120, count: base?.count ?? 20, gain: base?.gain ?? null }))
}
