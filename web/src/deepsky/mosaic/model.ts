/**
 * A mosaic as the page reads it (ADR 0092). The plan keeps ONE target; the box's tree, check, run and journal have one target per panel, with the id
 * `<target>-pnl_..` (and `~<round>` when a night goes round the panels). Everything the screens join with the plan goes through here.
 */
import type { PlanRunStatus } from '../../api'
import type { CheckDoc, CheckTarget, MosaicDoc, PlanDoc, PlanTargetDoc } from '../plan/api'

const PANEL = /-(pnl_[A-Za-z0-9]+)(~\d+)?/
/** The plan's own target of a target (or node) id of the box. */
export const baseId = (id: string): string => id.replace(PANEL, '')
export const panelIdOf = (id: string): string | null => PANEL.exec(id)?.[1] ?? null

export const mosaicOf = (t: PlanTargetDoc | null | undefined): MosaicDoc | null => t?.framing?.mosaic ?? null
/** The panels in their order (P1 first). */
export const panelsOf = (m: MosaicDoc) => [...(m.panels ?? [])].sort((a, b) => (a.seq ?? 0) - (b.seq ?? 0))
export const enabledPanels = (m: MosaicDoc) => panelsOf(m).filter((p) => p.enabled !== false)
export const labelOf = (p: { seq?: number }) => `P${p.seq ?? 0}`
/** How many times the plan's exposures are taken: once, or once a panel. */
export const panelCount = (t: PlanTargetDoc): number => { const m = mosaicOf(t); return m ? enabledPanels(m).length : 1 }

/** The check with one entry per plan target; a mosaic's panels stay in `panels`, and the lines and issues speak of the plan's target. */
export function foldCheck(c: CheckDoc): CheckDoc {
  const out: CheckTarget[] = []
  for (const x of c.targets) {
    const id = baseId(x.id), panel = panelIdOf(x.id)
    if (!panel) { out.push(x); continue }
    let into = out.find((y) => y.id === id)
    if (!into) { into = { ...x, id, panels: [], frames_done: 0, frames_total: 0, start: null, end: null }; out.push(into) }
    into.panels!.push({ ...x, panel })
    into.frames_done += x.frames_done
    into.frames_total += x.frames_total
    if (x.start && (!into.start || x.start.t < into.start.t)) into.start = x.start
    if (x.end && (!into.end || x.end.t > into.end.t)) into.end = x.end
    if (x.status === 'imaged') { into.status = 'imaged'; into.reason = null }
  }
  const fold = <T extends { target_id: string | null }>(l: T[]) => l.map((i) => (i.target_id ? { ...i, target_id: baseId(i.target_id) } : i))
  return { ...c, targets: out, blocking: fold(c.blocking), warnings: fold(c.warnings), ...(c.timeline ? { timeline: fold(c.timeline) } : {}) }
}

/** Where a panel stands in the model night: its first and last moment (several visits are one span); null when the night does not take it. */
export function panelSpan(t: CheckTarget | null, panel: string): { start: NonNullable<CheckTarget['start']>; end: NonNullable<CheckTarget['end']>; done: boolean } | null {
  const visits = (t?.panels ?? []).filter((p) => p.panel === panel && p.status === 'imaged' && p.start && p.end)
  if (!visits.length) return null
  return { start: visits[0].start!, end: visits[visits.length - 1].end!, done: visits.every((p) => p.frames_done >= p.frames_total) }
}

/** A mosaic target of the model night cut into its panels, in the order the night takes them (the Night strip and the Logs lane): null when it is not one. */
export function panelParts(c: CheckTarget, doc: PlanDoc | null): { from: NonNullable<CheckTarget['start']>; to: NonNullable<CheckTarget['end']>; label: string }[] | null {
  const panels = mosaicOf(doc?.form.targets.find((x) => x.id === c.id))?.panels
  if (!c.panels || !panels) return null
  return c.panels.filter((q) => q.start && q.end).map((q, i) => ({ from: q.start!, to: q.end!, label: labelOf(panels.find((z) => z.id === q.panel) ?? { seq: i + 1 }) }))
}

/** What the run is at, in the plan's words: the target's number and name, and the panel. */
export interface RunPlace { number: number; name: string; panel: NonNullable<PlanRunStatus['panel']> | null; target: PlanTargetDoc | null }
export function runPlace(r: PlanRunStatus, doc: PlanDoc | null): RunPlace {
  const at = doc && doc.id === r.plan_id && r.target_id ? doc.form.targets.findIndex((x) => x.id === baseId(r.target_id!)) : -1
  const target = at >= 0 ? doc!.form.targets[at] : null
  const panel = r.panel ?? null
  const name = target?.object.name ?? (panel ? (r.target_name ?? '').replace(new RegExp(` ${panel.label}$`), '') : r.target_name ?? '')
  return { number: at >= 0 ? at + 1 : r.target_index, name, panel, target }
}

/** How much of a panel is done (0 to 1), from the light kept: against the goal per filter, else against the plan's exposures of one panel. */
export function panelShare(t: PlanTargetDoc, kept: Record<string, number> | undefined, done?: boolean): number {
  if (done) return 1
  const wanted: Record<string, number> = {}
  if (t.goal_h && Object.keys(t.goal_h).length) for (const [f, h] of Object.entries(t.goal_h)) wanted[f] = h * 3600
  else for (const b of t.blocks ?? []) if (b.enabled !== false) wanted[b.filter ?? ''] = (wanted[b.filter ?? ''] ?? 0) + b.count * b.exposure_s * (t.rounds ?? 1)
  const total = Object.values(wanted).reduce((a, b) => a + b, 0)
  return total > 0 ? Object.entries(wanted).reduce((a, [f, s]) => a + Math.min(s, kept?.[f] ?? 0), 0) / total : 0
}
