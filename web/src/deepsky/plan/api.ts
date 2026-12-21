import { useSyncExternalStore } from 'react'
import { requestSignIn } from '../../access/auth'
import { t, tr } from '../../i18n'
import { getDeviceSetting, loadDeviceSettings, setDeviceSetting } from '../../shell/device'

/**
 * The plan client (U1 of docs/project/deep-sky/plan-workspace.md): the box's plans (`/api/plans*`) and ONE store per page, so the Target form, Run state and
 * the object cards read the same target. The target is explicit: *Use as target* writes it, looking at an object never does (ADR 0070 R5: nothing here
 * moves the mount, a plan is a document). The first plan, *Plan 1*, is made once, from the page's old device setting `capture-plan` when it has one
 * (and with NO target), under a fixed id: a second tab or device that makes it at the same time gets `409 error.plan.exists` and uses the one that is there.
 */
export interface PlanObject { id: string; name: string }
export interface PlanTargetDoc { id: string; object: PlanObject }
export interface PlanDoc { id: string; rev: number; name: string; night?: string | null; form: { targets: PlanTargetDoc[]; [k: string]: unknown }; [k: string]: unknown }
export interface PlanSummary { id: string; name: string; rev: number; targets: number }
export interface Problem { kind: 'read_only' | 'full' | 'busy' | 'stale' | 'failed'; text: string }

/** The one id of the plan the page makes by itself (a UUID, shaped as a random one). */
export const FIRST_PLAN_ID = '5c1f7a52-0e9d-4a6b-9a4d-5b0b6f1c2e01'
const MIGRATED = 'plan-migrated'
const OLD_PLAN = 'capture-plan'

interface Wire { status: number; json: Record<string, unknown>; rev: number | null }
async function call(method: string, path: string, body?: unknown, ifMatch?: number): Promise<Wire> {
  const headers: Record<string, string> = {}
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  if (ifMatch != null) headers['If-Match'] = `"${ifMatch}"`
  let r: Response
  try { r = await fetch('/api/plans' + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) }) } catch { return { status: 0, json: {}, rev: null } }
  const json = (await r.json().catch(() => ({}))) as Record<string, unknown>
  if (r.status === 401) requestSignIn()
  const m = /(\d+)/.exec(r.headers.get('ETag') ?? '')
  return { status: r.status, json, rev: m ? Number(m[1]) : typeof json.rev === 'number' ? json.rev : null }
}
const ok = (w: Wire) => w.status >= 200 && w.status < 300
function problem(w: Wire): Problem {
  const key = typeof w.json.key === 'string' ? w.json.key : ''
  const text = tr(key, (w.json.params as Record<string, string> | undefined) ?? null, typeof w.json.error === 'string' ? w.json.error : t('plan.failed'))
  if (key === 'error.sky.read_only') return { kind: 'read_only', text }
  if (key === 'error.plan.too_many_targets') return { kind: 'full', text }
  if (w.status === 429) return { kind: 'busy', text }
  if (key === 'error.sky.stale') return { kind: 'stale', text }
  return { kind: 'failed', text }
}

// ------------------------------------------------------------------ the store
interface State { loaded: boolean; plans: PlanSummary[]; active: string | null; doc: PlanDoc | null; selected: string | null }
let state: State = { loaded: false, plans: [], active: null, doc: null, selected: null }
const listeners = new Set<() => void>()
const set = (p: Partial<State>) => { state = { ...state, ...p }; listeners.forEach((f) => f()) }
const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f) } }

/** Reads the box's plans and the active one again (a GET never moves anything). */
export async function refreshPlans(): Promise<void> {
  const w = await call('GET', '')
  if (!ok(w)) { set({ loaded: true }); return }
  const plans = (w.json.plans as PlanSummary[] | undefined) ?? []
  const active = typeof w.json.active === 'string' ? w.json.active : null
  let doc: PlanDoc | null = null
  if (active) {
    const d = await call('GET', `/${encodeURIComponent(active)}`)
    if (ok(d)) doc = { ...(d.json as unknown as PlanDoc), rev: d.rev ?? Number(d.json.rev ?? 0) }
  }
  set({ loaded: true, plans, active, doc })
}

/** The migration, once: no plan on the box and the old device setting exists. A lock keeps two tabs of one browser from both asking; the fixed id keeps two devices from both making it. */
async function migrate(): Promise<void> {
  if (state.plans.length > 0 || getDeviceSetting(MIGRATED) === true) return
  const old = getDeviceSetting<unknown>(OLD_PLAN)
  if (old === undefined) return
  const work = async () => {
    await refreshPlans()
    if (state.plans.length > 0) return
    await makeFirst(old)
  }
  if (typeof navigator !== 'undefined' && navigator.locks) await navigator.locks.request('skyctl-plan-migration', work)
  else await work()
  setDeviceSetting(MIGRATED, true)
}

async function makeFirst(fromDevice?: unknown): Promise<boolean> {
  const w = await call('POST', '', { id: FIRST_PLAN_ID, name: t('plan.first_name'), ...(fromDevice !== undefined ? { from_device_plan: fromDevice } : {}) })
  if (!ok(w) && w.status !== 409) return false
  await call('PUT', '/active', { id: FIRST_PLAN_ID })
  await refreshPlans()
  return true
}

let started = false
/** Loads the plans and runs the migration; called by every consumer, does its work once per page. */
export function startPlans(): void {
  if (started) return
  started = true
  void loadDeviceSettings([OLD_PLAN, MIGRATED]).then(refreshPlans).then(migrate).catch(() => { started = false })
}

export function usePlans(): State & { target: { id: string; object: PlanObject } | null } {
  const s = useSyncExternalStore(subscribe, () => state)
  return { ...s, target: targetOf(s) }
}
/** The Target form's selected target: the one chosen (a chooser comes with U3), else the plan's first. null: the plan has none, or there is no plan. */
export function targetOf(s: State = state): PlanTargetDoc | null {
  const ts = s.doc?.form.targets ?? []
  return ts.find((x) => x.id === s.selected) ?? ts[0] ?? null
}
/** The current target as the actions that need the object itself (the flip, Centre on) read it. */
export function currentTarget(): { id: string; name: string } | null {
  const x = targetOf()
  return x ? { id: x.object.id, name: x.object.name } : null
}

// ------------------------------------------------------------------ the actions
export interface Done { ok: true; targetId: string; name: string; undo: PlanDoc | null; how: 'use' | 'add'; planName: string }
export type Result = Done | { ok: false; problem: Problem }

/** *Use as target* (replaces the selected target, or makes target 1 in an empty plan) and *Add to plan* (appends). One request each; the plan is made on first use. */
export async function useObject(objectId: string, name: string, how: 'use' | 'add'): Promise<Result> {
  await refreshPlans()
  if (!state.doc) {
    if (state.plans.length > 0) await call('PUT', '/active', { id: state.plans[0].id })
    else if (!(await makeFirst(getDeviceSetting(MIGRATED) === true ? undefined : getDeviceSetting<unknown>(OLD_PLAN)))) return { ok: false, problem: { kind: 'failed', text: t('plan.failed') } }
    await refreshPlans()
  }
  for (let tries = 0; tries < 2; tries++) {
    const doc = state.doc
    if (!doc) return { ok: false, problem: { kind: 'failed', text: t('plan.failed') } }
    const cur = targetOf()
    const mode = how === 'use' && cur ? 'replace' : 'add'
    const w = await call('POST', `/${encodeURIComponent(doc.id)}/targets`, { object_id: objectId, mode, ...(mode === 'replace' ? { target_id: cur!.id } : {}) }, doc.rev)
    if (ok(w)) {
      const fresh = { ...(w.json as unknown as PlanDoc), rev: w.rev ?? Number(w.json.rev ?? 0) }
      const targetId = String(w.json.target_id ?? '')
      // Add to plan keeps the selected target; Use as target (or the first target of an empty plan) selects the one it made
      set({ doc: fresh, selected: how === 'use' || !cur ? targetId || state.selected : state.selected })
      void refreshPlans()
      return { ok: true, targetId, name, undo: doc, how, planName: fresh.name }
    }
    const p = problem(w)
    if (p.kind !== 'stale') return { ok: false, problem: p }
    await refreshPlans()
  }
  return { ok: false, problem: { kind: 'stale', text: t('plan.failed') } }
}

/** Puts the plan back as it was before the action (Undo, 10 s). The revision it answers to is the one the action made. */
export async function undoUse(done: Done): Promise<Problem | null> {
  const before = done.undo, now = state.doc
  if (!before || !now || now.id !== before.id) return { kind: 'failed', text: t('plan.failed') }
  const { rev: _r, tree: _t, ...body } = before as PlanDoc & { tree?: unknown }
  void _r; void _t
  const w = await call('PUT', `/${encodeURIComponent(before.id)}`, body, now.rev)
  if (!ok(w)) return problem(w)
  set({ doc: { ...(w.json as unknown as PlanDoc), rev: w.rev ?? Number(w.json.rev ?? 0) }, selected: state.selected })
  void refreshPlans()
  return null
}
