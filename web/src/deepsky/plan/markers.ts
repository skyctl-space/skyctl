import { baseId } from '../mosaic/model'
import type { PlanRunStatus } from '../../api'
import type { CheckDoc, PlanTargetDoc } from './api'

/**
 * The plan's targets as the map's markers (skyview `setMarkers`, docs/project/deep-sky/map-component.md): one marker per target, numbered in plan order, its
 * state from the run (the one the run is on is `running`, the ones before it `done`) or else from the plan's own check (`skipped`: switched off, or the
 * check says the night will not image it). The component draws and reports a tap; nothing is edited on the map.
 */
export type MarkerState = 'planned' | 'running' | 'done' | 'skipped'
export interface PlanMarker { id: string; object: string; label: string; state: MarkerState; selected?: boolean }

/** skyview cuts a label at 24 characters and draws it as text only: a longer name is cut here, with an ellipsis, so the number is never the part that is lost. */
export const LABEL_MAX = 24
export function markerLabel(n: number, name: string): string {
  const full = Array.from(`${n} ${name}`.replace(/\s+/g, ' ').trim())
  return full.length <= LABEL_MAX ? full.join('') : full.slice(0, LABEL_MAX - 1).join('').trimEnd() + '\u2026'
}

/** `run` is the plan's run (`status.plan_run`) only when it belongs to this plan. */
export function planMarkers(targets: PlanTargetDoc[], opts: { run: PlanRunStatus | null; check: CheckDoc | null; selectedObject: string | null }): PlanMarker[] {
  const { run, check, selectedObject } = opts
  const ended = !!run && ['done', 'ended', 'stopped', 'failed'].includes(run.state)
  // where the run is, among the targets that are on (a switched-off target is not run)
  const running = !!run && !ended
  const at = running && run!.target_id ? targets.findIndex((x) => x.id === baseId(run!.target_id!)) : -1
  return targets.slice(0, 500).map((x, i) => {
    let state: MarkerState = 'planned'
    const verdict = check?.targets.find((c) => c.id === x.id)?.status
    if (x.enabled === false || verdict === 'off') state = 'skipped'
    else if (running && at >= 0) state = i < at ? 'done' : i === at ? 'running' : verdict === 'skipped' ? 'skipped' : 'planned'
    else if (run && ended && run.state === 'done') state = 'done'
    else if (verdict === 'skipped') state = 'skipped'
    const m: PlanMarker = { id: x.id, object: x.object.id, label: markerLabel(i + 1, x.object.name), state }
    if (selectedObject && x.object.id === selectedObject) m.selected = true
    return m
  })
}
