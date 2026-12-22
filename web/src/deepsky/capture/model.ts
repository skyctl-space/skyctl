// The pieces of a plan's target that the Inspector's table and rules share: its enabled blocks, and the small editor interface (`Core`) that `Blocks` and `StartEnd`
// read and write the SELECTED TARGET through (a write is one `PUT /api/plans/{id}` with `If-Match`, `plan/api.ts`).
import type { PlanBlock, PlanForm, PlanTargetDoc, Problem } from '../plan/api'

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
