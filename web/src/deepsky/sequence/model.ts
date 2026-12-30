// The sequence tree's model (ds.sequence_tree, docs/project/deep-sky/sequencer.md): the plan's generated tree (`tree` of `GET /api/plans/{id}`), read, never sent. The page
// reads the document the box compiled from the form; it does not compile one itself.
import { useSyncExternalStore } from 'react'
import type { PlanRunStatus, Status } from '../../api'
import { t } from '../../i18n'
import { baseId } from '../mosaic/model'
import type { PlanDoc, PlanTargetDoc } from '../plan/api'

/** One node of the box's tree: a stable id, a kind (a string: a kind from a newer box is shown as it is), children, and whatever else it carries. */
export interface TreeNode { id: string; kind: string; children?: TreeNode[]; [k: string]: unknown }
export interface TreeDoc { start: TreeNode[]; targets: TreeNode[]; end: TreeNode[]; triggers: TreeNode[] }
export const treeOf = (d: PlanDoc | null): TreeDoc | null => {
  const x = (d as (PlanDoc & { tree?: Partial<TreeDoc> }) | null)?.tree
  return x ? { start: x.start ?? [], targets: x.targets ?? [], end: x.end ?? [], triggers: x.triggers ?? [] } : null
}

// ------------------------------------------------------------------ what is selected and what is open
interface View { selected: string | null; open: Record<string, boolean>; mode: 'targets' | 'steps' }
let view: View = { selected: null, open: {}, mode: 'targets' }
const listeners = new Set<() => void>()
const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f) } }
const put = (v: Partial<View>) => { view = { ...view, ...v }; listeners.forEach((f) => f()) }
export const useTreeView = (): View => useSyncExternalStore(subscribe, () => view)
export const selectedNode = (): string | null => view.selected
export const selectNode = (id: string | null): void => { if (view.selected !== id) put({ selected: id }) }
export const setMode = (mode: View['mode']): void => { if (view.mode !== mode) put({ mode }) }
export const setOpen = (id: string, on: boolean): void => put({ open: { ...view.open, [id]: on } })

// ------------------------------------------------------------------ finding things
export const flatten = (n: TreeNode): TreeNode[] => [n, ...(n.children ?? []).flatMap(flatten), ...(n.kind === 'target' ? targetTriggers(n) : [])]
export const allNodes = (d: TreeDoc): TreeNode[] => [...d.start, ...d.targets, ...d.end, ...d.triggers].flatMap(flatten)
export const findNode = (d: TreeDoc | null, id: string | null): TreeNode | null => (d && id ? allNodes(d).find((n) => n.id === id) ?? null : null)
/** The target a node belongs to (the node itself when it is one): a generated id starts with its target's id and a dot. */
export const targetOfNode = (d: PlanDoc | null, id: string): PlanTargetDoc | null => (d?.form.targets ?? []).find((x) => x.id === baseId(id) || baseId(id).startsWith(`${x.id}.`)) ?? null
const obj = (v: unknown): Record<string, unknown> => (v && typeof v === 'object' ? (v as Record<string, unknown>) : {})
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null)
const str = (v: unknown): string | null => (typeof v === 'string' && v !== '' ? v : null)
const fmt = (v: number): string => String(Math.round(v * 100) / 100)

// ------------------------------------------------------------------ the run's marks
/** A target's place in the run that holds the plan: imaging now, visited, or still to come; `interrupted` when the box found the run cut by a restart and waits for a person. */
export type Mark = 'running' | 'done' | 'waiting' | 'interrupted'
const ENDED = ['done', 'ended', 'stopped', 'failed']
export function liveRunOf(status: Status | null): PlanRunStatus | null {
  const r = status?.plan_run
  return r && !ENDED.includes(r.state) ? r : null
}
/** Mark of each target node of the tree, by the box's status; empty when no run holds the plan. The one in hand is `target_id` of the status, else its 1-based `target_index`. */
export function marksOf(d: TreeDoc | null, status: Status | null): Map<string, Mark> {
  const out = new Map<string, Mark>()
  const r = liveRunOf(status)
  if (!d || !r) return out
  // a mosaic's panels are one target here
  const ids = [...new Set(d.targets.map((x) => baseId(x.id)))]
  const byId = r.target_id ? ids.indexOf(baseId(r.target_id)) : -1
  const cur = byId >= 0 ? byId : r.target_index - 1
  const cut = !!status?.run_recovery && (status.run_recovery.run_id === r.run_id || r.run_id == null)
  ids.forEach((id, i) => {
    if (cur < 0) out.set(id, 'waiting')
    else out.set(id, i < cur ? 'done' : i === cur ? (cut ? 'interrupted' : 'running') : 'waiting')
  })
  for (const x of d.targets) { const m = out.get(baseId(x.id)); if (m) out.set(x.id, m) }
  return out
}

// ------------------------------------------------------------------ the words of a node
/** The node's one line, in the page's language. The box sends fields, never sentences (ADR 0053): a sentence here is one key with named parameters. */
export function nodeLine(n: TreeNode, parent?: TreeNode): string {
  const f = n as Record<string, unknown>
  switch (n.kind) {
    case 'unpark': return t('seq.node.unpark')
    case 'cool_camera': return t('seq.node.cool_camera', { target: fmt(num(f.target_c) ?? 0) })
    case 'warm_camera': return f.cooler_off ? t('seq.node.cooler_off') : num(f.minutes) != null ? t('seq.node.warm_camera_min', { minutes: fmt(num(f.minutes) ?? 0) }) : t('seq.node.warm_camera')
    case 'wait_until': {
      const rule = str(f.rule)
      if (rule === 'sun_below') return t('seq.node.wait_dark', { deg: fmt(Math.abs(num(f.deg) ?? 0)) })
      if (rule === 'at_time') return t('seq.node.wait_time', { time: str(f.at_local) ?? '' })
      if (rule === 'when_up') { const a = num(f.min_alt_deg); return a == null ? t('seq.node.wait_rise') : t('seq.node.wait_up', { alt: fmt(a) }) }
      return t('seq.node.unknown', { kind: n.kind })
    }
    case 'target': return str(obj(f.object).name) ?? n.id
    case 'slew': return t('seq.node.slew', { name: objName(parent) })
    case 'slew_center': return t('seq.node.slew_center', { name: objName(parent) })
    case 'rotate': return t('seq.node.rotate', { angle: fmt(num(f.sky_angle_deg) ?? 0) })
    case 'autofocus': return t('seq.node.autofocus')
    case 'sequential': return t('seq.node.one_after_another')
    case 'loop': return t('seq.node.in_turn', { count: num(f.times) ?? 1 })
    case 'switch_filter': return t('seq.node.filter', { filter: str(f.filter) ?? '' })
    case 'expose': return t('seq.node.expose', { count: num(f.count) ?? 0, seconds: fmt(num(f.exposure_s) ?? 0) })
    case 'park': return t('seq.node.park')
    case 'home': return t('seq.node.home')
    case 'notify': return t('seq.node.notify')
    case 'annotation': { const at = str(f.at_local); return at ? t('seq.node.end_at', { time: at }) : t('seq.node.end_dawn', { deg: fmt(num(f.when_sun_above_deg) ?? 0) }) }
    case 'meridian_flip': return t('seq.node.flip', { minutes: fmt(num(f.after_min) ?? 0) })
    default: return t('seq.node.unknown', { kind: n.kind })
  }
}
const objName = (p?: TreeNode): string => str(obj(p?.object).name) ?? ''

/** The small facts next to a line (the gain and the rounds of an exposure), each its own chip. */
export function nodeChips(n: TreeNode): string[] {
  const f = n as Record<string, unknown>
  const out: string[] = []
  if (n.kind === 'expose') {
    const g = num(f.gain)
    if (g != null) out.push(t('seq.chip.gain', { gain: fmt(g) }))
    const r = num(f.rounds)
    if (r != null && r > 1) out.push(t('seq.chip.rounds', { count: r }))
  }
  return out
}

/** The triggers a target carries (data of the node, with ids of their own), as small nodes so they can be read and selected like the rest. */
export function targetTriggers(n: TreeNode): TreeNode[] {
  const list = (n as Record<string, unknown>).triggers
  return Array.isArray(list) ? list.filter((x): x is TreeNode => !!x && typeof x === 'object' && typeof (x as TreeNode).id === 'string').map((x) => ({ ...x, kind: `trigger_${String((x as TreeNode).kind)}` })) : []
}
export function triggerLine(n: TreeNode): string {
  const f = n as Record<string, unknown>
  const every = num(f.every_frames) ?? 0
  if (n.kind === 'trigger_dither') return t('seq.node.dither', { count: every })
  if (n.kind === 'trigger_autofocus') return t('seq.node.autofocus_every', { count: every })
  return t('seq.node.unknown', { kind: String(n.kind).replace(/^trigger_/, '') })
}

/** The frames a target node takes and the exposure time they add up to, from its `expose` nodes (a round of a `loop` or a `rounds` field repeats them). */
export function targetTotals(n: TreeNode): { frames: number; seconds: number } {
  let frames = 0, seconds = 0
  const walk = (x: TreeNode, times: number) => {
    const f = x as Record<string, unknown>
    if (x.kind === 'expose') { const c = (num(f.count) ?? 0) * (num(f.rounds) ?? 1) * times; frames += c; seconds += c * (num(f.exposure_s) ?? 0) }
    const own = x.kind === 'loop' ? times * (num(f.times) ?? 1) : times
    for (const k of x.children ?? []) walk(k, own)
  }
  walk(n, 1)
  return { frames, seconds }
}
export const hm = (seconds: number): { hours: string; minutes: string } => ({ hours: String(Math.floor(seconds / 3600)), minutes: String(Math.round((seconds % 3600) / 60)) })

/** One row of a target card: a filter and its exposure, from the `expose` nodes in the order the box compiled them (the filter in force is the last `switch_filter` before it). */
export interface FilterRow { id: string; filter: string; count: number; seconds: number; gain: number | null }
export function filterRows(n: TreeNode): FilterRow[] {
  const out: FilterRow[] = []
  let filter = ''
  const walk = (x: TreeNode, times: number) => {
    const f = x as Record<string, unknown>
    if (x.kind === 'switch_filter') filter = str(f.filter) ?? ''
    if (x.kind === 'expose') out.push({ id: x.id, filter, count: (num(f.count) ?? 0) * (num(f.rounds) ?? 1) * times, seconds: num(f.exposure_s) ?? 0, gain: num(f.gain) })
    const own = x.kind === 'loop' ? times * (num(f.times) ?? 1) : times
    for (const k of x.children ?? []) walk(k, own)
  }
  walk(n, 1)
  return out
}
