// Undo and Redo of the Sequence toolbar. The box keeps no history of a plan that no run holds, so the page keeps what it needs to put back: the plan as it was before each edit made from
// this page (`editPlan`), and what an Undo took away. An entry applies only while the plan is at the revision that edit made: a change from another device, or one the page did not track
// (an acknowledgement's own Undo), ends it, and the button says why. Undo puts the earlier plan back with one PUT (`If-Match` the revision, so a change elsewhere is never written over).
// While a run holds the plan, Undo is the run's own (`undoRunEdit`: the newest change only) and there is no Redo.
import { useSyncExternalStore } from 'react'
import { t } from '../../i18n'
import { currentPlan, liveRun, onPlanEdited, restore, undoRunEdit, usePlans, type PlanDoc, type Problem } from '../plan/api'

interface Entry { doc: PlanDoc; at: number }
const CAP = 50
let undoStack: Entry[] = []
let redoStack: Entry[] = []
let busy = false
let version = 0
const listeners = new Set<() => void>()
const bump = () => { version++; listeners.forEach((f) => f()) }
const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f) } }

let hooked = false
function hook(): void {
  if (hooked) return
  hooked = true
  onPlanEdited((before, after) => {
    if (busy) return
    undoStack = [...undoStack, { doc: before, at: after.rev }].slice(-CAP)
    redoStack = []
    bump()
  })
}
hook()

const valid = (e: Entry | undefined, d: PlanDoc | null): e is Entry => !!e && !!d && e.doc.id === d.id && e.at === d.rev

export interface Control { enabled: boolean; why: string | null }
export interface HistoryState { undo: Control; redo: Control; saved: { rev: number } | null; busy: boolean }

/** What the three buttons can do now, with the reason for each that cannot. */
export function useHistory(phone: boolean): HistoryState {
  const p = usePlans()
  useSyncExternalStore(subscribe, () => version)
  const d = p.doc
  const noPlan = t('plan.why.no_plan')
  if (!d) return { undo: { enabled: false, why: noPlan }, redo: { enabled: false, why: noPlan }, saved: null, busy }
  if (phone) { const w = t('plan.why.phone_read_only'); return { undo: { enabled: false, why: w }, redo: { enabled: false, why: w }, saved: { rev: d.rev }, busy } }
  if (p.running) {
    return {
      undo: p.edit ? { enabled: true, why: null } : { enabled: false, why: t('seq.bar.why_run_undo') },
      redo: { enabled: false, why: t('seq.bar.why_run_redo') },
      saved: { rev: d.rev }, busy,
    }
  }
  const u = undoStack[undoStack.length - 1], r = redoStack[redoStack.length - 1]
  const why = (e: Entry | undefined, nothing: string) => (valid(e, d) ? null : e ? t('seq.bar.why_changed') : nothing)
  return {
    undo: { enabled: valid(u, d), why: why(u, t('seq.bar.why_undo_nothing')) },
    redo: { enabled: valid(r, d), why: why(r, t('seq.bar.why_redo_nothing')) },
    saved: { rev: d.rev }, busy,
  }
}

/** Puts the plan back as it was before the page's last change. null: done; else the box's reason. */
export async function undoEdit(): Promise<Problem | null> {
  if (liveRun()) return undoRunEdit()
  const d = currentPlan(), e = undoStack[undoStack.length - 1]
  if (!valid(e, d)) return { kind: 'failed', text: t('seq.bar.why_changed') }
  busy = true; bump()
  const problem = await restore(e.doc)
  const now = currentPlan()
  if (!problem && now) { undoStack = undoStack.slice(0, -1); redoStack = [...redoStack, { doc: d as PlanDoc, at: now.rev }].slice(-CAP) }
  busy = false; bump()
  return problem
}

/** Does again what the last Undo took away. */
export async function redoEdit(): Promise<Problem | null> {
  const d = currentPlan(), e = redoStack[redoStack.length - 1]
  if (!valid(e, d)) return { kind: 'failed', text: t('seq.bar.why_changed') }
  busy = true; bump()
  const problem = await restore(e.doc)
  const now = currentPlan()
  if (!problem && now) { redoStack = redoStack.slice(0, -1); undoStack = [...undoStack, { doc: d as PlanDoc, at: now.rev }].slice(-CAP) }
  busy = false; bump()
  return problem
}
