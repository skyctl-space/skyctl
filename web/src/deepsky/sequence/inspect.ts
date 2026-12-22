// What the Inspector can change for each node of the tree (ds.inspector): only what the plan document already has. A node's values live in the plan's FORM (the tree is made from it),
// so a field reads and writes the form and the box makes the tree again; the page never edits a tree. A node with no field here says so.
import { t } from '../../i18n'
import type { PlanBlock, PlanDoc, PlanForm, PlanTargetDoc } from '../plan/api'
import { parseClock } from '../plan/api'
import type { TreeNode } from './model'

type Rec = Record<string, unknown>
const rec = (o: Rec, k: string): Rec => {
  const v = o[k]
  if (v && typeof v === 'object' && !Array.isArray(v)) return v as Rec
  const n: Rec = {}
  o[k] = n
  return n
}
const nz = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)

interface Base { id: string; label: string; /** What the box must have for the field to do anything (else greyed with the reason, never hidden). */ needs?: 'gain' | 'focuser' | 'solver' | 'dither' }
export type Field =
  | (Base & { kind: 'number'; get: (f: PlanForm) => number | null; set: (f: PlanForm, v: number | null) => void; min: number; max: number; nullable?: boolean; integer?: boolean })
  | (Base & { kind: 'switch'; get: (f: PlanForm) => boolean; set: (f: PlanForm, v: boolean) => void })
  | (Base & { kind: 'select'; options: { value: string; label: string }[]; get: (f: PlanForm) => string; set: (f: PlanForm, v: string) => void })
  | (Base & { kind: 'text'; get: (f: PlanForm) => string; set: (f: PlanForm, v: string) => void })
  | (Base & { kind: 'clock'; get: (f: PlanForm) => string | null; set: (f: PlanForm, v: string | null) => void })
  | (Base & { kind: 'filter'; get: (f: PlanForm) => string; set: (f: PlanForm, v: string) => void })

export interface Spec {
  /** The plan's own settings (start, end, flip) or one target's. A live run changes only targets. */
  scope: 'plan' | 'target'
  target: PlanTargetDoc | null
  fields: Field[]
}

const num = (id: string, label: string, min: number, max: number, get: (f: PlanForm) => number | null, set: (f: PlanForm, v: number | null) => void, more: { nullable?: boolean; integer?: boolean; needs?: 'gain' | 'focuser' } = {}): Field =>
  ({ kind: 'number', id, label, min, max, get, set, ...more })

/** The block a node of a target belongs to (`<target>.<block>.expose` or `.filter`), found by id. */
export function blockOf(x: PlanTargetDoc, nodeId: string): PlanBlock | null {
  return (x.blocks ?? []).find((b) => nodeId === `${x.id}.${b.id}.expose` || nodeId === `${x.id}.${b.id}.filter`) ?? null
}

export function specOf(n: TreeNode, doc: PlanDoc, target: PlanTargetDoc | null): Spec | null {
  const tid = target?.id ?? ''
  const tg = (f: PlanForm): PlanTargetDoc => f.targets.find((x) => x.id === tid) ?? ({} as PlanTargetDoc)
  const tr = (f: PlanForm): Rec => tg(f) as Rec
  const blk = (f: PlanForm): PlanBlock => (tg(f).blocks ?? []).find((b) => b.id === blockOf(target as PlanTargetDoc, n.id)?.id) ?? ({} as PlanBlock)
  const planned = (fields: Field[]): Spec => ({ scope: 'plan', target: null, fields })
  const own = (fields: Field[]): Spec => ({ scope: 'target', target, fields })
  void doc
  switch (n.kind) {
    case 'cool_camera':
      return planned([num('cool', t('seq.insp.cool_to'), -60, 40, (f) => nz(rec(rec(f as Rec, 'start'), 'cool').target_c), (f, v) => { rec(rec(f as Rec, 'start'), 'cool').target_c = v })])
    case 'wait_until': {
      if (n.id === 'start.dark') return planned([num('sun_below', t('seq.insp.sun_below'), 0, 30, (f) => { const v = nz(rec(f as Rec, 'start').when_sun_below_deg); return v == null ? null : Math.abs(v) }, (f, v) => { rec(f as Rec, 'start').when_sun_below_deg = v == null ? 12 : -Math.abs(v) })])
      if (!target) return null
      if ((n as Rec).rule === 'when_up') return own([num('min_alt', t('seq.insp.min_alt'), 0, 89, (f) => nz(rec(tr(f), 'constraints').min_alt_deg), (f, v) => { rec(tr(f), 'constraints').min_alt_deg = v }, { nullable: true })])
      return own([{ kind: 'clock', id: 'start_time', label: t('seq.insp.start_time'), get: (f) => tg(f).start?.at_local ?? null, set: (f, v) => { tg(f).start = v ? { rule: 'at_time', at_local: v } : { rule: 'asap', at_local: null } } }])
    }
    case 'slew':
    case 'slew_center':
      return target ? own([{ kind: 'switch', id: 'centre', label: t('seq.insp.centre'), get: (f) => tg(f).centre_on_start !== false, set: (f, v) => { tg(f).centre_on_start = v } }]) : null
    case 'rotate':
      return target ? own([num('angle', t('seq.insp.angle'), 0, 360, (f) => nz(tg(f).framing?.angle_deg), (f, v) => { tg(f).framing = { ...(tg(f).framing ?? {}), angle_deg: v } }, { nullable: true })]) : null
    case 'autofocus':
      return target ? own([{ kind: 'switch', id: 'af_start', label: t('seq.insp.autofocus_start'), get: (f) => tg(f).autofocus?.at_start === true, set: (f, v) => { tg(f).autofocus = { ...(tg(f).autofocus ?? {}), at_start: v } } }]) : null
    case 'sequential':
    case 'loop':
      return target ? own([
        { kind: 'select', id: 'order', label: t('seq.insp.order'), options: [{ value: 'in_turn', label: t('seq.insp.order_turn') }, { value: 'one_after_another', label: t('seq.node.one_after_another') }], get: (f) => (tg(f).order as string | undefined) ?? 'in_turn', set: (f, v) => { tg(f).order = v } },
        num('rounds', t('seq.insp.rounds'), 1, 100, (f) => tg(f).rounds ?? 1, (f, v) => { tg(f).rounds = Math.round(v ?? 1) }, { integer: true }),
      ]) : null
    case 'switch_filter':
      return target && blockOf(target, n.id) ? own([{ kind: 'filter', id: 'filter', label: t('seq.insp.filter'), get: (f) => blk(f).filter ?? '', set: (f, v) => { (blk(f) as Rec).filter = v === '' ? null : v } }]) : null
    case 'expose':
      return target && blockOf(target, n.id) ? own([
        num('seconds', t('seq.insp.seconds'), 0.001, 3600, (f) => nz(blk(f).exposure_s), (f, v) => { blk(f).exposure_s = v ?? 1 }),
        num('count', t('seq.insp.frames'), 1, 100000, (f) => nz(blk(f).count), (f, v) => { blk(f).count = Math.round(v ?? 1) }, { integer: true }),
        num('gain', t('seq.insp.gain'), 0, 10000, (f) => nz(blk(f).gain), (f, v) => { blk(f).gain = v }, { nullable: true, needs: 'gain' }),
      ]) : null
    case 'target':
      return target ? own([
        num('min_alt_t', t('seq.insp.min_alt'), 0, 89, (f) => nz(rec(tr(f), 'constraints').min_alt_deg), (f, v) => { rec(tr(f), 'constraints').min_alt_deg = v }, { nullable: true }),
        num('moon_sep', t('seq.insp.moon_sep'), 0, 180, (f) => nz(rec(tr(f), 'constraints').moon_min_sep_deg), (f, v) => { rec(tr(f), 'constraints').moon_min_sep_deg = v }, { nullable: true }),
        { kind: 'text', id: 'note', label: t('seq.insp.note'), get: (f) => tg(f).note ?? '', set: (f, v) => { tg(f).note = v } },
      ]) : null
    case 'trigger_dither':
      return target && target.dither ? own([
        num('dither_every', t('seq.insp.every_frames'), 1, 1000, (f) => nz(tg(f).dither?.every_frames), (f, v) => { const d = tg(f).dither; if (d) d.every_frames = Math.round(v ?? 1) }, { integer: true }),
        num('dither_arcsec', t('seq.insp.dither_arcsec'), 0, 60, (f) => nz(tg(f).dither?.arcsec), (f, v) => { const d = tg(f).dither; if (d) d.arcsec = v ?? 5 }),
        num('dither_settle', t('seq.insp.settle'), 0, 600, (f) => nz(tg(f).dither?.settle_s), (f, v) => { const d = tg(f).dither; if (d) d.settle_s = v ?? 10 }),
      ]) : null
    case 'trigger_autofocus':
      return target ? own([num('af_every', t('seq.insp.every_frames'), 1, 10000, (f) => nz(tg(f).autofocus?.every_frames), (f, v) => { tg(f).autofocus = { ...(tg(f).autofocus ?? {}), every_frames: v == null ? null : Math.round(v) } }, { integer: true })]) : null
    case 'warm_camera':
      return planned([{ kind: 'switch', id: 'cooler_off', label: t('seq.insp.cooler_off'), get: (f) => rec(f as Rec, 'end').cooler_off === true, set: (f, v) => { rec(f as Rec, 'end').cooler_off = v } }])
    case 'park':
    case 'home':
      return planned([{ kind: 'select', id: 'then', label: t('deepsky.then'), options: [{ value: 'park', label: t('seq.node.park') }, { value: 'home', label: t('seq.node.home') }, { value: 'none', label: t('deepsky.then_none') }], get: (f) => { const v = rec(f as Rec, 'end').then as string | undefined; return v === 'park' || v === 'home' ? v : 'none' }, set: (f, v) => { rec(f as Rec, 'end').then = v } }])
    case 'annotation':
      if (n.id !== 'end.dawn') return null
      return planned([
        num('sun_above', t('seq.insp.sun_above'), -30, 0, (f) => nz(rec(f as Rec, 'end').when_sun_above_deg), (f, v) => { rec(f as Rec, 'end').when_sun_above_deg = v ?? -12 }),
        { kind: 'clock', id: 'end_at', label: t('seq.insp.end_at'), get: (f) => (rec(f as Rec, 'end').at_local as string | null | undefined) ?? null, set: (f, v) => { rec(f as Rec, 'end').at_local = v } },
      ])
    case 'meridian_flip':
      return planned([
        num('flip_after', t('seq.insp.flip_after'), 0, 120, (f) => nz(rec(f as Rec, 'flip').after_min), (f, v) => { rec(f as Rec, 'flip').after_min = v ?? 5 }),
        { kind: 'switch', id: 'flip_recentre', label: t('seq.insp.flip_recentre'), get: (f) => rec(f as Rec, 'flip').recentre !== false, set: (f, v) => { rec(f as Rec, 'flip').recentre = v } },
        num('flip_settle', t('seq.insp.flip_settle'), 0, 600, (f) => nz(rec(f as Rec, 'flip').settle_s), (f, v) => { rec(f as Rec, 'flip').settle_s = v ?? 10 }),
      ])
    default:
      return null
  }
}

/** A time typed to HH:MM (or empty), or undefined when it is not a time. */
export const clockOf = (text: string): string | null | undefined => (text.trim() === '' ? null : parseClock(text) ?? undefined)

/** The `then` values of an If it fails choice, in the order shown. */
export const ON_ERROR_THEN = ['skip_to_end', 'skip_target', 'wait'] as const

/**
 * The target's Advanced fold (one fold for everything the simple view leaves out): the limits, the note, centre at the start, the sky angle, autofocus at the start and every N
 * frames, the order of the filters, dither and its three numbers, the files' format and what happens when the target fails (empty: the plan's default).
 */
export function advancedFields(target: PlanTargetDoc): Field[] {
  const tid = target.id
  const tg = (f: PlanForm): PlanTargetDoc => f.targets.find((x) => x.id === tid) ?? ({} as PlanTargetDoc)
  const tr = (f: PlanForm): Rec => tg(f) as Rec
  const d = (f: PlanForm) => tg(f).dither
  const out: Field[] = [
    num('min_alt_t', t('seq.insp.min_alt'), 0, 89, (f) => nz(rec(tr(f), 'constraints').min_alt_deg), (f, v) => { rec(tr(f), 'constraints').min_alt_deg = v }, { nullable: true }),
    num('moon_sep', t('seq.insp.moon_sep'), 0, 180, (f) => nz(rec(tr(f), 'constraints').moon_min_sep_deg), (f, v) => { rec(tr(f), 'constraints').moon_min_sep_deg = v }, { nullable: true }),
    { kind: 'text', id: 'note', label: t('seq.insp.note'), get: (f) => tg(f).note ?? '', set: (f, v) => { tg(f).note = v } },
    { kind: 'switch', id: 'centre', label: t('seq.insp.centre'), needs: 'solver', get: (f) => tg(f).centre_on_start !== false, set: (f, v) => { tg(f).centre_on_start = v } },
    num('angle', t('seq.insp.angle'), 0, 360, (f) => nz(tg(f).framing?.angle_deg), (f, v) => { tg(f).framing = { ...(tg(f).framing ?? {}), angle_deg: v } }, { nullable: true }),
    { kind: 'switch', id: 'af_start', label: t('seq.insp.autofocus_start'), needs: 'focuser', get: (f) => tg(f).autofocus?.at_start === true, set: (f, v) => { tg(f).autofocus = { ...(tg(f).autofocus ?? {}), at_start: v } } },
    num('af_every', t('seq.insp.autofocus_every'), 1, 10000, (f) => nz(tg(f).autofocus?.every_frames), (f, v) => { tg(f).autofocus = { ...(tg(f).autofocus ?? {}), every_frames: v == null ? null : Math.round(v) } }, { integer: true, nullable: true, needs: 'focuser' }),
    { kind: 'select', id: 'order', label: t('seq.insp.order'), options: [{ value: 'in_turn', label: t('seq.insp.order_turn') }, { value: 'one_after_another', label: t('seq.node.one_after_another') }], get: (f) => (tg(f).order as string | undefined) ?? 'in_turn', set: (f, v) => { tg(f).order = v } },
    { kind: 'switch', id: 'dither', label: t('seq.insp.dither'), needs: 'dither', get: (f) => !!d(f), set: (f, v) => { tg(f).dither = v ? { every_frames: 1, arcsec: 10, settle_s: 5 } : null } },
  ]
  if (target.dither) {
    out.push(
      num('dither_every', t('seq.insp.every_frames'), 1, 1000, (f) => nz(d(f)?.every_frames), (f, v) => { const x = d(f); if (x) x.every_frames = Math.round(v ?? 1) }, { integer: true }),
      num('dither_arcsec', t('seq.insp.dither_arcsec'), 0, 60, (f) => nz(d(f)?.arcsec), (f, v) => { const x = d(f); if (x) x.arcsec = v ?? 5 }),
      num('dither_settle', t('seq.insp.settle'), 0, 600, (f) => nz(d(f)?.settle_s), (f, v) => { const x = d(f); if (x) x.settle_s = v ?? 10 }),
    )
  }
  out.push(
    { kind: 'select', id: 'format', label: t('deepsky.files'), options: [{ value: 'fits', label: t('deepsky.files_fits') }, { value: 'ser', label: t('deepsky.files_ser') }], get: (f) => f.defaults?.format ?? 'fits', set: (f, v) => { f.defaults = { ...(f.defaults ?? {}), format: v } } },
    { kind: 'select', id: 'on_error', label: t('seq.insp.on_error'), options: [{ value: '', label: t('seq.insp.err_default') }, ...ON_ERROR_THEN.map((v) => ({ value: v, label: t(`seq.insp.err_${v}`) }))], get: (f) => ((tr(f).on_error as Rec | undefined)?.then as string | undefined) ?? '', set: (f, v) => { const x = tr(f); if (v) x.on_error = { ...((x.on_error as Rec | undefined) ?? {}), then: v }; else delete x.on_error } },
  )
  return out
}

/** The All night fold: what holds for every target (autofocus every N frames, written to each target) and what a failing step does when nothing says otherwise (`defaults.on_error`). */
export function allNightFields(): Field[] {
  return [
    num('all_af_every', t('seq.insp.all_af_every'), 1, 10000, (f) => nz(f.targets.find((x) => x.autofocus?.every_frames != null)?.autofocus?.every_frames), (f, v) => { for (const x of f.targets) x.autofocus = { ...(x.autofocus ?? {}), every_frames: v == null ? null : Math.round(v) } }, { integer: true, nullable: true, needs: 'focuser' }),
    { kind: 'select', id: 'default_on_error', label: t('seq.insp.default_on_error'), options: ON_ERROR_THEN.map((v) => ({ value: v, label: t(`seq.insp.err_${v}`) })), get: (f) => ((rec((f.defaults ?? {}) as Rec, 'on_error').then as string | undefined) ?? 'skip_to_end'), set: (f, v) => { f.defaults = { ...(f.defaults ?? {}) }; rec(f.defaults as Rec, 'on_error').then = v } },
  ]
}
