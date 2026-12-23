// The four built-in drawings (ADR 0091): JSON files in the same schema as a person's own, checked by the server's validator in its tests.
// Their tube takes its proportions from the optical setup's aperture and focal length.
import refractor from './builtin/refractor.json'
import sct from './builtin/sct.json'
import maksutov from './builtin/maksutov.json'
import newtonian from './builtin/newtonian.json'
import type { Part, Spec } from './schema'

export const BUILTIN_TYPES = ['refractor', 'sct', 'maksutov', 'newtonian'] as const
export type BuiltinType = (typeof BUILTIN_TYPES)[number]
const BUILTINS: Record<BuiltinType, Spec> = { refractor, sct, maksutov, newtonian }
export const isBuiltin = (s: string | null | undefined): s is BuiltinType => (BUILTIN_TYPES as readonly string[]).includes(s ?? '')

/** Guessed from the name first, then from the aperture and focal ratio; a refractor when nothing says otherwise. */
export function guessType(name: string, aperture: number | null, focal: number | null): BuiltinType {
  const n = name.toLowerCase()
  if (/newton|\bdob|quattro|[0-9]{3} ?pds|[0-9]{3}p\b/.test(n)) return 'newtonian'
  if (/\bmak|maksutov|skymax|\bmct\b/.test(n)) return 'maksutov'
  if (/\bsct\b|schmidt|edge ?hd|rasa|ritchey|\brc ?[0-9]|\bc ?(5|6|8|9\.25|925|11|14)\b/.test(n)) return 'sct'
  const ratio = aperture && focal ? focal / aperture : null
  if (ratio && aperture! >= 130 && ratio <= 5.5) return 'newtonian'
  if (ratio && aperture! >= 200 && ratio >= 8) return 'sct'
  return 'refractor'
}

/** The tube's length and widest diameter in millimetres: from the aperture and focal length, unless the setup says otherwise. */
export function tubeSize(type: BuiltinType, aperture: number | null, focal: number | null, size?: { length_mm: number | null; diameter_mm: number | null } | null): { length: number; diameter: number; aperture: number } {
  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
  const a = aperture ?? { refractor: 80, sct: 280, maksutov: 150, newtonian: 200 }[type]
  const length = { refractor: (focal ?? a * 6) * 0.9, sct: a * 2.2, maksutov: a * 2.6, newtonian: (focal ?? a * 4) * 0.95 }[type]
  const diameter = a * { refractor: 1.25, sct: 1.12, maksutov: 1.2, newtonian: 1.16 }[type]
  return { length: Math.round(clamp(size?.length_mm ?? length, 60, 2500)), diameter: Math.round(clamp(size?.diameter_mm ?? diameter, 30, 600)), aperture: a }
}

/** The parts that are the tube itself; the accessories behind it keep their real size. */
const TUBE = ['dew_shield', 'lens_cell', 'corrector_cell', 'tube', 'rear_cell']

/** A built-in drawing at the given tube size. Positions along the tube (rings, dovetail, focus motor) move with it. */
export function builtin(type: BuiltinType, size: { length: number; diameter: number }): Spec {
  const ref = BUILTINS[type]
  const tube = ref.optical_tube.filter((p) => TUBE.includes(p.part))
  const kl = size.length / tube.reduce((n, p) => n + p.length_mm, 0)
  const kd = size.diameter / tube.find((p) => p.part === 'tube')!.diameter_mm
  const scale = (p: Part): Part => (TUBE.includes(p.part)
    ? { ...p, length_mm: p.length_mm * kl, diameter_mm: p.diameter_mm * kd, ...(p.diameter_back_mm ? { diameter_back_mm: p.diameter_back_mm * kd } : {}) }
    : p)
  const parts = ref.optical_tube.map(scale)
  /** the same place on the resized tube */
  const at = (x: number) => {
    let a = 0, b = 0
    for (let i = 0; i < parts.length; i++) {
      const from = ref.optical_tube[i].length_mm, to = parts[i].length_mm
      if (x <= a + from) return b + ((x - a) / from) * to
      a += from; b += to
    }
    return b + (x - a)
  }
  const mt = ref.mounting
  const motor = ref.focus_motor
  return {
    ...ref,
    optical_tube: parts,
    side_focuser: ref.side_focuser && { ...ref.side_focuser, at_mm: at(ref.side_focuser.at_mm) },
    focus_motor: motor && { ...motor, at_mm: ref.side_focuser ? motor.at_mm : at(motor.at_mm) },
    mounting: mt && {
      ...mt,
      rings_at_mm: mt.rings_at_mm?.map(at),
      dovetail: mt.dovetail && { ...mt.dovetail, from_mm: at(mt.dovetail.from_mm), to_mm: at(mt.dovetail.to_mm) },
    },
  }
}

export const GUIDING_KINDS = ['guide_scope', 'oag', 'none'] as const
export type GuidingKind = (typeof GUIDING_KINDS)[number]
export const isGuiding = (s: string | null | undefined): s is GuidingKind => (GUIDING_KINDS as readonly string[]).includes(s ?? '')

/** The setup's Guiding answer drawn: an off-axis guider goes in the train before the filter wheel and there is no guide tube. */
export function withGuiding(spec: Spec, kind: GuidingKind): Spec {
  const train = (spec.train ?? ['rotator', 'filter_wheel', 'camera']).filter((k) => k !== 'oag')
  if (kind === 'oag') {
    const at = [train.indexOf('filter_wheel'), train.indexOf('camera'), train.length].find((i) => i >= 0)!
    train.splice(at, 0, 'oag')
  }
  const guide_scope = spec.guiding?.guide_scope ?? BUILTINS.refractor.guiding?.guide_scope
  return { ...spec, train, guiding: kind === 'guide_scope' ? { kind, guide_scope } : { kind } }
}
