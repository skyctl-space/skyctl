// Start from a plan and the run's state (U5 of docs/project/deep-sky/plan-workspace.md): `POST /api/run` (tag `moves`: it asks first), `status.plan_run`, and the reasons Start is greyed.
// U6 adds the Start choice (`preauth`: *Wait for me* / *Go back to the plan*) and the recovery (`recovery.ts`). The edits of a running plan with Undo are U7 (`api.ts`, `editLive`).
import { managed } from '../../fleet/managed'
import { useEffect, useRef } from 'react'
import { api, type PlanRunStatus, type Status } from '../../api'
import { t, tr } from '../../i18n'
import { formatTime } from '../../timeofday'
import { baseId, panelCount, runPlace } from '../mosaic/model'
import { activeBlocks } from '../capture/model'
import { readPlans, refreshPlans, setRunInfo, type CheckDoc, type PlanDoc } from './api'

const ENDED = ['done', 'ended', 'stopped', 'failed']

/** The run of a plan that is going now (its executor has not ended), or null. */
export function activeRun(status: Status | null): PlanRunStatus | null {
  const r = status?.plan_run
  return r && !ENDED.includes(r.state) ? r : null
}

/** The last run's end (`done`, `ended`, `stopped`, `failed`), or null while one is going or none has run. */
export function endedRun(status: Status | null): PlanRunStatus | null {
  const r = status?.plan_run
  return r && ENDED.includes(r.state) ? r : null
}

/** The box says a run is going, so the plan's lock (read from the plan list) is read again when it starts and when it ends: the Plan panels and the Target form grey and free together. */
export function useRunSync(status: Status | null): void {
  const active = activeRun(status)
  const id = active ? (active.run_id ?? active.plan_id) : null
  const first = useRef(true)
  useEffect(() => {
    void (first.current ? readPlans() : refreshPlans()) // drawn: the shared read; a run that starts or ends: a fresh one
    first.current = false
  }, [id])
  const cur = active?.target_id ? baseId(active.target_id) : null, n = active?.target_index ?? 0
  const pr = active
  const locked = pr?.locked_targets, lockedKey = locked ? locked.join('|') : null
  useEffect(() => {
    setRunInfo(id ? { target_id: cur, target_index: n, run_id: pr?.run_id ?? null, revision: pr?.revision, locked: locked?.map(baseId) ?? undefined, undo: pr ? (pr.undo_revision ?? (pr.revision != null ? null : undefined)) : undefined } : null)
  }, [id, cur, n, pr?.revision, pr?.undo_revision, lockedKey]) // eslint-disable-line react-hooks/exhaustive-deps
}

/** What the box may do by itself if the night is interrupted and nobody answers (unattended-nights.md): nothing that moves (the default), or go back to the plan. */
export type Preauth = 'wait_for_me' | 'go_back_to_the_plan'

/** Starts the run of a plan (the caller has asked the person, with the choice shown). The box's refusal comes back as an Error with its own text. */
export function startPlanRun(planId: string, preauth: Preauth = 'wait_for_me', unpark = false, cool = true): Promise<unknown> {
  return api('POST', '/run', { plan_id: planId, preauth, ...(unpark ? { unpark: true } : {}), ...(cool ? {} : { cool: false }) })
}

/** What Start cools the camera to (the server's `cool_target`): the plan's temperature, else the camera's last target, else -10 °C; null when the plan says not to. */
export function coolTarget(doc: PlanDoc, status: Status | null): number | null {
  const plan = doc.form.start?.cool
  if (plan?.off) return null
  const cam = status?.camera?.cooler
  if (!cam?.available) return plan?.target_c ?? null
  const v = plan?.target_c ?? cam.target_c ?? -10
  return Math.min(Math.max(v, cam.target_min_c ?? v), cam.target_max_c ?? v)
}

/** Stops the run wherever it is: the same stop as the night's. It never asks, it is never greyed. */
export function stopPlanRun(): Promise<unknown> {
  return api('POST', '/night/plan/stop')
}

/** Why Start of the plan cannot be pressed now, or null. In the order a person would fix them. */
export function startWhy(status: Status | null, doc: PlanDoc | null, lockedBy: string | null, check: CheckDoc | null): string | null {
  if (!doc) return t('plan.run.why.no_plan')
  if (activeRun(status) || status?.filter_plan?.phase === 'running') return t('plan.run.why.running')
  if (lockedBy) return t('plan.run.why.locked')
  if (status && status.capture.state !== 'idle') return t('plan.run.why.recording')
  if (status?.camera?.cooler?.warmup) return t('plan.run.why.warming')
  if (status?.mount?.alt_az) return t('plan.run.why.alt_az')
  if (!status?.camera) return managed ? t('fleet.why_no_camera', { name: managed.name }) : t('plan.run.why.no_camera')
  if (!doc.form.targets.some((x) => x.enabled !== false && activeBlocks(x).length > 0)) return t('plan.run.why.no_target')
  if (!check) return t('plan.run.why.checking')
  if (check.blocking.length > 0) return t('plan.run.why.blocking', { count: check.blocking.length })
  return null
}

/** The enabled targets and the frames the plan has now (rounds included), for the question. */
export function planSize(doc: PlanDoc): { targets: number; frames: number } {
  const ts = doc.form.targets.filter((x) => x.enabled !== false && activeBlocks(x).length > 0)
  return { targets: ts.length, frames: ts.reduce((a, x) => a + activeBlocks(x).reduce((n, b) => n + b.count, 0) * (x.rounds ?? 1) * panelCount(x), 0) }
}

/** What the box says it does now, in the person's language (the server's own key, else its English). */
export function runHeadline(r: PlanRunStatus): string {
  return tr(r.message_key, r.message_params ?? null, r.message)
}

/** "Waiting until 22:00, in 18 minutes", on the BOX's clock (its time in the status, so a phone with a wrong clock reads the same), or null when the run is not waiting for a known time. */
export function waitingLine(r: PlanRunStatus, serverMs: number | undefined): string | null {
  if (r.state !== 'waiting' || r.waiting_until_unix == null) return null
  const left = serverMs ? Math.max(0, Math.round(r.waiting_until_unix - serverMs / 1000)) : null
  const time = formatTime(new Date(r.waiting_until_unix * 1000))
  if (left == null) return t('plan.run.waiting_until', { time })
  const minutes = Math.floor(left / 60)
  return minutes >= 1 ? t('plan.run.waiting_until_in', { time, minutes: String(minutes) }) : t('plan.run.waiting_until_soon', { time })
}

/** The one line of the chip and the status bar: the plan, the target and where it is. */
export function runChipText(r: PlanRunStatus): string {
  // a mosaic's run counts a target a panel: the plan counts one
  if (r.panel) return t('mosaic.chip', { target: runPlace(r, null).name, n: String(r.panel.n), total: String(r.panel.of) })
  return r.targets_total > 0 && r.target_index > 0
    ? t('plan.run.chip_target', { n: String(r.target_index), total: String(r.targets_total), target: r.target_name ?? '' })
    : t('plan.run.chip', { plan: r.plan_name })
}
