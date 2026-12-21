// What the Target form edits and what Start runs (U3 of docs/project/deep-sky/plan-workspace.md): the SELECTED TARGET of the active plan (its blocks, start and end,
// centre at the start, autofocus, dither) and the plan's own settings, read from and written to the plan document (`PUT /api/plans/{id}` with `If-Match`, `plan/api.ts`).
// The old device setting `capture-plan` is read once by the migration in `plan/api.ts` and is no longer written.
// With no target (an empty plan, or no plan) the form keeps a DRAFT in memory, so a run by hand still works; the draft is never saved anywhere (a gap named in panels.md).
import { useSyncExternalStore } from 'react'
import { api, type Status } from '../../api'
import { useAction } from '../../components/ui'
import { useExposureMode } from '../../exposureMode'
import { t } from '../../i18n'
import { editPlan, runLockedWhy, selectTarget, startPlans, targetOf, usePlans, type PlanBlock, type PlanForm, type PlanTargetDoc, type Problem } from '../plan/api'
import { lockWhy } from '../plan/PlanTargets'
import { exposureOf, nextClockTime } from './store'
import { useEffect } from 'react'

/** The draft block's exposure 0 means "the camera's exposure as it is" (a block of a plan always has seconds). */
const draftBlock = (): PlanBlock => ({ id: 'draft-1', enabled: true, filter: '', exposure_s: 0, count: 30, gain: null })
const draftTarget = (): PlanTargetDoc => ({
  id: 'draft', object: { id: '', name: '' }, enabled: true, start: { rule: 'asap', at_local: null }, end: { when_done: true, at_next_start: true, at_local: null, below_alt_deg: null },
  centre_on_start: true, autofocus: { at_start: false, every_frames: null }, dither: null, rounds: 1, blocks: [draftBlock()],
})
const draftForm = (target: PlanTargetDoc): PlanForm => ({
  defaults: { format: 'fits' }, start: { when_sun_below_deg: -12 }, end: { when_sun_above_deg: -12, at_local: null, then: 'none', cooler_off: false }, flip: { after_min: 5 }, targets: [target],
})

interface Draft { target: PlanTargetDoc; form: PlanForm; names: Record<string, string> }
let draft: Draft = { target: draftTarget(), form: draftForm(draftTarget()), names: {} }
const listeners = new Set<() => void>()
const setDraft = (d: Draft) => { draft = d; listeners.forEach((f) => f()) }
const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f) } }

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
/** The enabled blocks of a target that take pictures. */
export const activeBlocks = (tg: PlanTargetDoc): PlanBlock[] => (tg.blocks ?? []).filter((b) => b.enabled !== false && b.count > 0)

export interface Core {
  planned: boolean
  /** The selected target of the active plan, or the draft. */
  target: PlanTargetDoc
  form: PlanForm
  /** The name of the files: what the person typed for this target, else the target's own name. */
  name: string
  setName: (n: string | null) => void
  named: boolean
  /** Changes the target (and the plan's settings, in the same request). A plan's edit is one PUT; the draft's is local. null: done; else the box's reason. */
  edit: (f: (tg: PlanTargetDoc, form: PlanForm) => void) => Promise<Problem | null>
}

export function useCore(): Core {
  const p = usePlans()
  const d = useSyncExternalStore(subscribe, () => draft)
  useEffect(() => { startPlans() }, [])
  const real = targetOf(p)
  const key = real?.id ?? 'draft'
  const target = real ?? d.target
  const form = real && p.doc ? p.doc.form : d.form
  const typed = d.names[key]
  return {
    planned: !!real, target, form, name: typed ?? target.object.name, named: typed !== undefined,
    setName: (n) => { const names = { ...draft.names }; if (n === null) delete names[key]; else names[key] = n; setDraft({ ...draft, names }) },
    edit: async (f) => {
      if (!real) {
        const form2 = structuredClone(draft.form), tg = form2.targets[0]
        f(tg, form2)
        setDraft({ ...draft, target: tg, form: form2 })
        return null
      }
      const r = await editPlan((fm) => { const tg = fm.targets.find((x) => x.id === real.id); if (tg) f(tg, fm) })
      return r.ok ? null : r.problem
    },
  }
}

/** Why the form cannot be edited now (a phone reads, a running plan is changed through the run, a conflict waits for the reload, a target edited in the tree is read only), or null. */
export function editLock(core: Core, phone: boolean): string | null {
  const p = usePlansSnapshot()
  if (!core.planned) return null
  if (core.target.detached) return t('plan.why.detached')
  return lockWhy(phone, true) ?? runLockedWhy(core.target, p) ?? (p.conflict ? t('plan.conflict') : null)
}
function usePlansSnapshot() { return usePlans() }

/** The blocks' frames and seconds of the whole run (rounds included). */
export function totals(core: Core, cameraSeconds: number): { frames: number; seconds: number } {
  const bs = activeBlocks(core.target), rounds = core.target.rounds ?? 1
  return { frames: bs.reduce((a, b) => a + b.count, 0) * rounds, seconds: bs.reduce((a, b) => a + b.count * (b.exposure_s || cameraSeconds), 0) * rounds }
}

/** Why a run cannot start now, as text for the person; null when it can. */
function blocked(status: Status | null, still: boolean, blocks: number, locked: boolean): string | null {
  if (!status?.camera) return t('deepsky.why_no_camera')
  if (status.capture.state !== 'idle' || status.filter_plan?.phase === 'running') return t('deepsky.why_recording')
  if (status.capture.paused) return t('deepsky.why_paused')
  if (status.guiding.state === 'calibrating') return t('deepsky.why_calibrating')
  if (!still) return t('deepsky.why_not_still')
  if (blocks === 0) return t('deepsky.why_no_blocks')
  void locked
  return null
}

/** Whether the mount can time a flip now (the reason otherwise): the flip goes to the target again, so it needs a target of the plan. */
export function flipWhy(status: Status | null, planned: boolean): string | null {
  const m = status?.mount
  return !m ? t('deepsky.flip_no_mount') : m.pointing?.minutes_to_meridian == null ? t('deepsky.flip_no_position') : !planned ? t('deepsky.flip_no_target') : null
}

/** Start of the run (today's night runner, one target), with the reason when it cannot start. Start from a plan is S6/U5 (`POST /api/run`): not here. */
export function useStart(status: Status | null) {
  const core = useCore()
  const { target: tg, form, planned, name } = core
  const [mode] = useExposureMode()
  const { err, busy, run } = useAction()
  const still = mode === 'long' && !!status?.camera?.manual_exposure
  const blocks = activeBlocks(tg)
  const nm = name.trim() || undefined
  const flip = !flipWhy(status, planned)
  const sunLimit = form.end?.when_sun_above_deg ?? -12
  // the night's Sun limit applies once the night has begun (the Sun is below it now); in daylight a run by hand is not cut short before it starts
  const dawn = planned && status?.sky_sun != null && status.sky_sun.altitude_deg < sunLimit
  const b0 = blocks[0]
  // one filter, the camera's own exposure and gain and none of the night's limits: the sequence as it always was
  const simple = !planned && blocks.length === 1 && !b0.exposure_s && b0.gain == null && (tg.rounds ?? 1) === 1 && tg.end?.below_alt_deg == null && !tg.dither && !tg.autofocus?.every_frames && !form.end?.at_local && (form.end?.then ?? 'none') === 'none' && !form.end?.cooler_off
  const start = () => run(() => simple
    ? api('POST', '/capture/sequence', { name: nm, frames: b0.count, format: form.defaults?.format ?? 'fits', filter: b0.filter || undefined })
    : api('POST', '/night/plan', {
        name: nm, format: form.defaults?.format ?? 'fits', rounds: tg.rounds ?? 1,
        steps: blocks.map((b) => ({ filter: b.filter || undefined, frames: b.count, exposure_s: b.exposure_s || undefined, gain: b.gain ?? undefined })),
        end_when_sun_above_deg: dawn ? sunLimit : undefined, end_when_below_deg: tg.end?.below_alt_deg ?? undefined,
        then: form.end?.then && form.end.then !== 'none' ? form.end.then : undefined, end_at_unix: form.end?.at_local ? nextClockTime(form.end.at_local) : undefined, cooler_off: form.end?.cooler_off || undefined,
        object_id: flip ? tg.object.id : undefined, flip_after_min: flip ? form.flip?.after_min ?? 5 : undefined, allow_unsynced_clock: flip ? true : undefined,
        dither: tg.dither ? { every_frames: tg.dither.every_frames, arcsec: tg.dither.arcsec, settle_s: tg.dither.settle_s } : undefined,
        autofocus: tg.autofocus?.every_frames ? { every_frames: tg.autofocus.every_frames } : undefined,
      }))
  const frames = totals(core, exposureOf(status) ? exposureOf(status)!.value / 1e6 : 0).frames
  return { why: blocked(status, still, blocks.length, false), still, start, err, busy, frames }
}

export { selectTarget }
