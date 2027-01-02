import { useEffect, useSyncExternalStore } from 'react'
import { requestSignIn } from '../../access/auth'
import { api, type Status } from '../../api'
import { t, tr } from '../../i18n'
import { moonOf, withMoonRule } from '../limits/moon'
import { foldCheck } from '../mosaic/model'
import { managed } from '../../fleet/managed'
import { getDeviceSetting, loadDeviceSettings, setDeviceSetting } from '../../shell/device'

/**
 * The plan client (U1 of docs/project/deep-sky/plan-workspace.md): the box's plans (`/api/plans*`) and ONE store per page, so the Target form, Run state and
 * the object cards read the same target. The target is explicit: *Use as target* writes it, looking at an object never does (ADR 0070 R5: nothing here
 * moves the mount, a plan is a document). The first plan, *Plan 1*, is made once, from the page's old device setting `capture-plan` when it has one
 * (and with NO target), under a fixed id: a second tab or device that makes it at the same time gets `409 error.plan.exists` and uses the one that is there.
 */
export interface PlanObject { id: string; name: string; ra_deg?: number; dec_deg?: number }
export interface PlanBlock { id: string; enabled: boolean; filter: string; exposure_s: number; count: number; gain?: number | null; offset?: number | null; bin?: number; [k: string]: unknown }
export interface OnError { then?: string; attempts?: number; retry_delay_s?: number; [k: string]: unknown }
export interface Constraints { min_alt_deg?: number | null; max_alt_deg?: number | null; moon_min_sep_deg?: number | null; moon_max_illumination_pct?: number | null; moon_down_only?: boolean | null; [k: string]: unknown }
export interface MosaicPanel { id: string; col: number; row: number; enabled?: boolean; seq?: number; again?: boolean; [k: string]: unknown }
/** `framing.mosaic` (ADR 0092): the grid; the server makes the panels' ids and order. */
export interface MosaicDoc { columns: number; rows: number; overlap_pct?: number; order?: string; visit?: string; panels?: MosaicPanel[]; layout?: string; sensor_angle_deg?: number | null; [k: string]: unknown }
/** What Frame chooses of a mosaic: the grid and the cells left out (`col,row`). */
export interface MosaicChoice { columns: number; rows: number; overlap: number; order: string; off: string[] }
export interface PlanTargetDoc {
  id: string; object: PlanObject; enabled?: boolean; note?: string
  /** Hours of light wanted across nights, per filter (`""`: no filter); absent: no goal. */
  goal_h?: Record<string, number>
  order?: string; on_error?: OnError
  start?: { rule: 'asap' | 'at_time' | 'when_up'; at_local: string | null; above_deg?: number | null }
  framing?: { angle_deg: number | null; offset_east_arcmin?: number; offset_north_arcmin?: number; mosaic?: MosaicDoc | null; [k: string]: unknown }
  constraints?: Constraints
  end?: { when_done?: boolean; at_next_start?: boolean; at_local?: string | null; below_alt_deg?: number | null; [k: string]: unknown }
  centre_on_start?: boolean
  autofocus?: { at_start?: boolean; every_frames?: number | null; [k: string]: unknown }
  dither?: { every_frames: number; arcsec: number; settle_s: number; /** absent: the walk */ mode?: 'walk' | 'random' | 'spiral'; ra_only?: boolean; [k: string]: unknown } | null
  /** The tree editor's mark (plan-workspace.md, (e)): a target edited in the tree is read only in the form. */
  detached?: boolean
  blocks?: PlanBlock[]; rounds?: number
  [k: string]: unknown
}
/** What holds for the whole night (`form.rules`, edited under All night, Start and End). Left out is off (`af_after_flip`: on). */
export interface PlanRules {
  guiding?: boolean; cover_open?: boolean; cover_close?: boolean; cloud_hold?: boolean; cloud_check_s?: number | null
  recentre_every_min?: number | null; recentre_over_arcmin?: number | null; af_every_min?: number | null; af_on_filter_change?: boolean; af_on_temp_c?: number | null
  af_after_flip?: boolean; unguided_after_min?: number | null; unguided_then?: string; hfr_alert?: boolean; hfr_rise_pct?: number | null; hfr_rise_frames?: number | null; [k: string]: unknown
}
/** The plan's own settings, shared by all targets (plan-workspace.md, the form). */
export interface PlanSettings {
  defaults?: { format?: string; on_error?: OnError; dither?: PlanTargetDoc['dither']; [k: string]: unknown }
  start?: { when_sun_below_deg?: number; at_local?: string | null; cool?: { target_c?: number | null; off?: boolean }; [k: string]: unknown }
  end?: { when_sun_above_deg?: number; at_local?: string | null; then?: string; cooler_off?: boolean; warm_min?: number | null; panel_flats?: boolean; sky_flats?: boolean; flats_frames?: number | null; sky_flats_wait_min?: number | null; power_off?: boolean; [k: string]: unknown }
  flip?: { after_min?: number; recentre?: boolean; settle_s?: number; [k: string]: unknown }
  rules?: PlanRules
}
export type PlanForm = PlanSettings & { targets: PlanTargetDoc[]; [k: string]: unknown }
export interface PlanDoc { id: string; rev: number; name: string; night?: string | null; form: PlanForm; [k: string]: unknown }
export interface PlanSummary { id: string; name: string; rev: number; targets: number; running_run_id?: string | null }

/** What `GET /api/plans/{id}/check` answers (PL3): the structural checks always, the model night when the box knows its place and no recording runs. Texts are the server's own keys with parameters. */
export interface When { t: number; t_utc: string; t_local: string }
export interface CheckIssue { blocking?: boolean; target_id: string | null; key: string; params: Record<string, string>; text: string }
export interface CheckTarget { id: string; number: number; status: 'off' | 'imaged' | 'skipped'; reason: string | null; start: When | null; end: When | null; frames_done: number; frames_total: number; /** a mosaic's panels, each visit (`foldCheck`) */ panels?: (CheckTarget & { panel: string })[] }
/** One line of the model night: when, what kind of step, the reason as a key and its parameters; `guess` is true when the time rests on an estimate that no Pi has measured. */
export interface DryLine extends When { kind: string; target_id: string | null; node_id?: string | null; key: string; params: Record<string, string>; text: string; guess: boolean }
export interface CheckDoc {
  plan_id: string; rev: number; night: string | null; blocking: CheckIssue[]; warnings: CheckIssue[]; targets: CheckTarget[]
  dark: { start: When; end: When } | null; sky_checked: boolean; sky_note: { key: string; params?: Record<string, string>; text: string } | null
  totals: { targets: number; frames: number; exposure_s: number; imaged?: number; skipped?: number; short?: number; frames_planned?: number; frames_done?: number }
  timeline?: DryLine[]; estimates?: { guess: boolean; centre_s: number; autofocus_s: number; flip_s: number }
}
export interface Problem { kind: 'read_only' | 'full' | 'busy' | 'stale' | 'running' | 'failed'; text: string }

/** The one id of the plan the page makes by itself (a UUID, shaped as a random one). */
export const FIRST_PLAN_ID = '5c1f7a52-0e9d-4a6b-9a4d-5b0b6f1c2e01'
const MIGRATED = 'plan-migrated'
const OLD_PLAN = 'capture-plan'

interface Wire { status: number; json: Record<string, unknown>; rev: number | null }
/** One request; a write the box turned away for coming too fast (it keeps 10 writes a second for all plans) is asked again once, after a second. */
async function call(method: string, path: string, body?: unknown, ifMatch?: number): Promise<Wire> {
  const w = await callOnce(method, path, body, ifMatch)
  if (w.status !== 429 || method === 'GET') return w
  await new Promise((ok) => window.setTimeout(ok, 1100))
  return callOnce(method, path, body, ifMatch)
}
async function callOnce(method: string, path: string, body?: unknown, ifMatch?: number): Promise<Wire> {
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
  if (key === 'error.plan.running') return { kind: 'running', text }
  return { kind: 'failed', text }
}

// ------------------------------------------------------------------ the store
/** What the box says of the run that holds the plan (`status.plan_run`): the target in hand. `edit`: the run's newest edit that Undo can take back. `refused`: targets the box refused to change (they have frames), with the box's reason. */
export interface RunInfo { target_id: string | null; target_index: number; run_id?: string | null; revision?: number; locked?: string[]; undo?: number | null }
interface State { loaded: boolean; plans: PlanSummary[]; active: string | null; doc: PlanDoc | null; selected: string | null; check: CheckDoc | null; conflict: boolean; runInfo: RunInfo | null; edit: { run: string; revision: number } | null; refused: Record<string, string> }
let state: State = { loaded: false, plans: [], active: null, doc: null, selected: null, check: null, conflict: false, runInfo: null, edit: null, refused: {} }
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
  set({ loaded: true, plans, active, doc, conflict: false })
  if (!liveRun()) clearRunMemory()
}

let reading: Promise<void> | null = null
/** [`refreshPlans`] for a reader that only wants the page to be current (a panel that was drawn): several panels drawn together share one read. */
export function readPlans(): Promise<void> {
  reading ??= refreshPlans().finally(() => { reading = null })
  return reading
}

/** The migration, once: no plan on the box and the old device setting exists. A lock keeps two tabs of one browser from both asking; the fixed id keeps two devices from both making it. */
async function migrate(): Promise<void> {
  // never on another box: what this browser once kept is this box's
  if (managed || state.plans.length > 0 || getDeviceSetting(MIGRATED) === true) return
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

/**
 * What a plan made from the web starts with (the owner, 2026-12-23): hold for clouds always; guiding only when a guide camera is present; re-centre every
 * 30 minutes beyond 1' only when the plate solver is ready for the field (its index files cover it). Plans that exist are never changed.
 */
async function newPlanRules(): Promise<PlanRules> {
  let s: Status | null = null
  try { s = await api<Status>('GET', '/status') } catch { /* nothing known: only what needs no device */ }
  return { cloud_hold: true, hfr_alert: true, hfr_rise_pct: 40, hfr_rise_frames: 5, ...(s?.guide_camera?.connected ? { guiding: true } : {}), ...(s?.solver?.ready ? { recentre_every_min: 30, recentre_over_arcmin: 1 } : {}) }
}

async function makeFirst(fromDevice?: unknown): Promise<boolean> {
  const w = await call('POST', '', { id: FIRST_PLAN_ID, name: t('plan.first_name'), ...(fromDevice !== undefined ? { from_device_plan: fromDevice } : { form: { rules: await newPlanRules() } }) })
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
  // the first read is the shared one: panels drawn while it is on its way wait for it
  const first = reading = loadDeviceSettings([OLD_PLAN, MIGRATED]).then(refreshPlans).finally(() => { reading = null })
  void first.then(migrate).catch(() => { started = false })
}

/** A Plan panel was drawn: the plans are read again (another device or page may have changed them since the page first read them). */
export function showPlans(): void {
  if (!started) startPlans()
  else void readPlans()
}

export function usePlans(): State & { target: { id: string; object: PlanObject } | null; running: string | null } {
  const s = useSyncExternalStore(subscribe, () => state)
  return { ...s, edit: effectiveEdit(s), target: targetOf(s), running: runOf(s) }
}
/** The edit Undo takes back: the box's own word (`status.plan_run.undo_revision`, which survives a reload and a restart), else the one this page just made. */
function effectiveEdit(s: State): State['edit'] {
  const run = runOf(s)
  if (run && s.runInfo?.undo != null) return { run, revision: s.runInfo.undo }
  return s.edit
}
const runOf = (s: State): string | null => s.plans.find((p) => p.id === s.active)?.running_run_id ?? null
/** The id of the live run that holds the active plan, or null. While it lives the plan is edited through the run, never by `PUT`. */
export const liveRun = (): string | null => runOf(state)
// runInfo is not cleared here: it follows status.plan_run alone (`useRunSync`). A plan list read that was begun before the run and ends after the status
// said so would otherwise wipe it, and nothing would write it again (the target in hand would stay unlocked).
function clearRunMemory(): void {
  if (state.edit || Object.keys(state.refused).length) set({ edit: null, refused: {} })
}
/** The target in hand, from the box's status (`useRunSync`): what a live run protects is read from it. */
export function setRunInfo(r: RunInfo | null): void {
  const a = state.runInfo
  // the box has caught up with the edit this page made and says there is nothing to undo: the page's own memory of it goes
  const clear = !!r && r.revision != null && r.undo == null && !!state.edit && state.edit.revision <= r.revision ? { edit: null } : {}
  if (a?.target_id === r?.target_id && a?.target_index === r?.target_index && a?.revision === r?.revision && a?.undo === r?.undo && (a?.locked ?? []).join('|') === (r?.locked ?? []).join('|')) { if (Object.keys(clear).length) set(clear); return }
  set({ runInfo: r, ...clear })
}
/** Why a target of the live run cannot be changed, moved or removed (the box's rule: the one in hand and every one before it, and any the box has frames for), or null. */
export function runLockedWhy(x: PlanTargetDoc, s: State = state): string | null {
  if (!runOf(s)) return null
  const reason = () => t('plan.run.target_locked', { target: x.object.name })
  if (s.refused[x.id]) return reason()
  // the box says which targets an edit cannot touch (`locked_targets`): the page no longer learns it from a refusal (the refusal is still read, above)
  if (s.runInfo?.locked) return s.runInfo.locked.includes(x.id) ? reason() : null
  const list = (s.doc?.form.targets ?? []).filter((y) => y.enabled !== false && (y.blocks ?? []).some((b) => b.enabled !== false))
  const at = list.findIndex((y) => y.id === x.id)
  if (at < 0 || !s.runInfo) return null
  const byId = s.runInfo.target_id ? list.findIndex((y) => y.id === s.runInfo!.target_id) : -1
  const cur = byId >= 0 ? byId : s.runInfo.target_index - 1
  return cur >= 0 && at <= cur ? reason() : null
}
/** Chooses a target of the plan (the Target form's, the Plan list's, the card's): the one selected stays until another is chosen. */
export function selectTarget(id: string | null): void { set({ selected: id }) }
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
    if (runOf(state)) return useObjectLive(doc, objectId, name, how, mode === 'replace' ? cur : null)
    const w = await call('POST', `/${encodeURIComponent(doc.id)}/targets`, { object_id: objectId, mode, ...(mode === 'replace' ? { target_id: cur!.id } : {}) }, doc.rev)
    if (ok(w)) {
      const fresh = { ...(w.json as unknown as PlanDoc), rev: w.rev ?? Number(w.json.rev ?? 0) }
      const targetId = String(w.json.target_id ?? '')
      // Add to plan keeps the selected target; Use as target (or the first target of an empty plan) selects the one it made
      set({ doc: fresh, selected: how === 'use' || !cur ? targetId || state.selected : state.selected })
      if (mode === 'add') await moonRuleOnAdd(targetId)
      void refreshPlans()
      return { ok: true, targetId, name, undo: doc, how, planName: fresh.name }
    }
    const p = problem(w)
    if (p.kind !== 'stale') return { ok: false, problem: p }
    await refreshPlans()
  }
  return { ok: false, problem: { kind: 'stale', text: t('plan.failed') } }
}

/** A new target takes its Moon rule from its filters (owner, 2026-12-23): changed afterwards in the target's Advanced. Sent as the same add: no Undo step of its own. */
async function moonRuleOnAdd(targetId: string): Promise<void> {
  const doc = state.doc
  const target = doc?.form.targets.find((x) => x.id === targetId)
  if (!doc || !target || moonOf(target.constraints) !== 'none') return
  const form = structuredClone(doc.form)
  const x = form.targets.find((y) => y.id === targetId)!
  x.constraints = withMoonRule(x.constraints, x.blocks ?? [])
  const w = await call('PUT', `/${encodeURIComponent(doc.id)}`, { ...bodyOf(doc), form }, doc.rev)
  if (ok(w)) set({ doc: freshDoc(w) })
}

/** The same two actions while a run holds the plan: one edit of the run (a new target from the plan's defaults, or the object of a target that has not begun). */
async function useObjectLive(doc: PlanDoc, objectId: string, name: string, how: 'use' | 'add', replace: PlanTargetDoc | null): Promise<Result> {
  if (replace && runLockedWhy(replace)) return { ok: false, problem: { kind: 'failed', text: runLockedWhy(replace)! } }
  if (!replace && doc.form.targets.length >= 50) return { ok: false, problem: { kind: 'full', text: t('plan.why.full') } }
  const d = (doc.form.defaults ?? {}) as { blocks?: PlanBlock[]; constraints?: object; centre_on_start?: boolean; autofocus?: object; dither?: object | null }
  const had = new Set(doc.form.targets.map((x) => x.id))
  const r = await editPlan((f) => {
    if (replace) { const x = f.targets.find((y) => y.id === replace.id); if (x) { x.object = { id: objectId, name }; x.framing = { ...(x.framing ?? {}), angle_deg: null }; delete x.framing.mosaic } }
    else f.targets.push({ id: '', object: { id: objectId, name }, enabled: true, blocks: (d.blocks ?? []).map((b) => ({ ...b, id: '' })), constraints: withMoonRule(d.constraints as Constraints | undefined, d.blocks ?? []), ...(d.centre_on_start !== undefined ? { centre_on_start: d.centre_on_start } : {}), ...(d.autofocus ? { autofocus: d.autofocus } : {}), ...(d.dither !== undefined ? { dither: d.dither } : {}) } as PlanTargetDoc)
  })
  if (!r.ok) return r
  const targetId = replace ? replace.id : r.doc.form.targets.find((x) => !had.has(x.id))?.id ?? ''
  if (replace || !targetOf()) set({ selected: targetId || state.selected })
  return { ok: true, targetId, name, undo: doc, how, planName: r.doc.name }
}

/** Puts the plan back as it was before the action (Undo, 10 s). The revision it answers to is the one the action made. */
export async function undoUse(done: Done): Promise<Problem | null> {
  if (runOf(state)) return undoRunEdit()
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

// ------------------------------------------------------------------ the edits of the Plan workspace (U2)
// Every edit is one `PUT /api/plans/{id}` of the whole form with the revision the page read (`If-Match`). A stale revision changes nothing: the page says so and
// offers to read the plan again (`conflict`); it never writes over the other device's change by itself. While a run of the plan is active the box refuses (`running`).
export type Edit = { ok: true; before: PlanDoc; doc: PlanDoc } | { ok: false; problem: Problem }
const bodyOf = (d: PlanDoc) => { const { rev: _r, tree: _t, ...b } = d as PlanDoc & { tree?: unknown }; void _r; void _t; return b }
const freshDoc = (w: Wire): PlanDoc => ({ ...(w.json as unknown as PlanDoc), rev: w.rev ?? Number(w.json.rev ?? 0) })

/** The plan list of the box without reading the active plan again (after an edit, whose answer is the plan). */
async function refreshSummaries(): Promise<void> {
  const w = await call('GET', '')
  if (!ok(w)) return
  set({ plans: (w.json.plans as PlanSummary[] | undefined) ?? [], active: typeof w.json.active === 'string' ? w.json.active : null })
}

/** Observers of the edits this page makes to a plan that no run holds (the Sequence toolbar's Undo and Redo keep what to put back): the plan before and the plan after. */
const editObservers = new Set<(before: PlanDoc, after: PlanDoc) => void>()
export function onPlanEdited(f: (before: PlanDoc, after: PlanDoc) => void): () => void { editObservers.add(f); return () => { editObservers.delete(f) } }
/** The active plan as the page has it now (null: none). */
export const currentPlan = (): PlanDoc | null => state.doc

/** Changes the active plan's form (and its name) in one request. Edits go one after the other: each reads the revision the one before it made (a second edit made while the first is still on its way is not a conflict). */
let editing: Promise<unknown> = Promise.resolve()
export function editPlan(mutate: (form: PlanForm) => void, patch: { name?: string; night?: string | null } = {}): Promise<Edit> {
  const next = editing.then(() => editNow(mutate, patch))
  editing = next.catch(() => undefined)
  return next
}
async function editNow(mutate: (form: PlanForm) => void, patch: { name?: string; night?: string | null }): Promise<Edit> {
  const before = state.doc
  if (!before) return { ok: false, problem: { kind: 'failed', text: t('plan.failed') } }
  const form = structuredClone(before.form)
  mutate(form)
  const run = runOf(state)
  if (run) return editLive(run, before, form)
  const w = await call('PUT', `/${encodeURIComponent(before.id)}`, { ...bodyOf(before), ...patch, form }, before.rev)
  if (ok(w)) { const doc = freshDoc(w); set({ doc, conflict: false }); void refreshSummaries(); editObservers.forEach((f) => f(before, doc)); return { ok: true, before, doc } }
  const p = problem(w)
  if (p.kind === 'stale') set({ conflict: true })
  return { ok: false, problem: p }
}

// ------------------------------------------------------------------ the edits of a live run (U7)
// While a run holds the plan every change is one `POST /api/run/{id}/edit` with the revision the page read (`base_revision`): the run applies it at once and writes the
// plan file, and answers the revision Undo needs. The change is sent as the new list of targets (`set` of `targets`); the box refuses what touches the target in hand,
// a visited one or one with frames, and a stale revision. Nothing here ever uses the plan's `PUT`.
async function runCall(path: string, body: unknown): Promise<Wire> {
  let r: Response
  try { r = await fetch('/api/run/' + path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }) } catch { return { status: 0, json: {}, rev: null } }
  const json = (await r.json().catch(() => ({}))) as Record<string, unknown>
  if (r.status === 401) requestSignIn()
  return { status: r.status, json, rev: null }
}
function runProblem(w: Wire): Problem {
  const key = typeof w.json.key === 'string' ? w.json.key : ''
  const text = tr(key, (w.json.params as Record<string, string> | undefined) ?? null, typeof w.json.error === 'string' ? w.json.error : t('plan.failed'))
  return { kind: w.status === 409 && typeof w.json.revision === 'number' ? 'stale' : 'failed', text }
}
/** The plan as the run left it (its own write has a new revision); the page's copy is read again. */
async function readDoc(id: string): Promise<void> {
  const d = await call('GET', `/${encodeURIComponent(id)}`)
  if (ok(d)) set({ doc: freshDoc(d), conflict: false })
}
async function editLive(run: string, before: PlanDoc, form: PlanForm): Promise<Edit> {
  if (JSON.stringify(form.targets) === JSON.stringify(before.form.targets)) return { ok: true, before, doc: before }
  const w = await runCall(`${encodeURIComponent(run)}/edit`, { base_revision: state.runInfo?.revision ?? before.rev, ops: [{ op: 'set', path: 'targets', value: form.targets }] })
  if (ok(w)) {
    set({ edit: { run, revision: Number(w.json.revision ?? before.rev + 1) } })
    await readDoc(before.id)
    void refreshSummaries()
    return { ok: true, before, doc: state.doc ?? before }
  }
  const p = runProblem(w)
  if (p.kind === 'stale') set({ conflict: true })
  const named = (w.json.params as { target?: string } | undefined)?.target
  if (w.status === 409 && named) {
    const hit = before.form.targets.filter((x) => x.object.name === named || x.object.id === named).map((x) => x.id)
    if (hit.length) set({ refused: { ...state.refused, ...Object.fromEntries(hit.map((id) => [id, named])) } })
  }
  return { ok: false, problem: p }
}
/** Takes back the run's newest edit (the box takes back only that one). */
export async function undoRunEdit(): Promise<Problem | null> {
  const e = effectiveEdit(state), d = state.doc
  if (!e || !d) return { kind: 'failed', text: t('plan.failed') }
  const w = await runCall(`${encodeURIComponent(e.run)}/undo`, { revision: e.revision })
  if (!ok(w)) {
    const p = runProblem(w)
    set({ edit: null })
    if (p.kind === 'stale') set({ conflict: true })
    return p
  }
  set({ edit: null })
  await readDoc(d.id)
  void refreshSummaries()
  return null
}

/** Reads the plans again after a conflict: what the box has now replaces what the page showed. */
export async function reloadPlans(): Promise<void> { await refreshPlans() }

/** Puts the plan back as it was before an edit (Undo). */
export async function restore(before: PlanDoc): Promise<Problem | null> {
  if (runOf(state)) return undoRunEdit()
  const now = state.doc
  if (!now || now.id !== before.id) return { kind: 'failed', text: t('plan.failed') }
  const w = await call('PUT', `/${encodeURIComponent(before.id)}`, bodyOf(before), now.rev)
  if (!ok(w)) { const p = problem(w); if (p.kind === 'stale') set({ conflict: true }); return p }
  set({ doc: freshDoc(w), conflict: false })
  void refreshSummaries()
  return null
}

const clock = /^(\d{1,2})[:.h]?(\d{2})$/
/** A time as the person typed it to `HH:MM`, or null when it is not a time of day. */
export function parseClock(text: string): string | null {
  const m = clock.exec(text.trim())
  if (!m) return null
  const h = Number(m[1]), mi = Number(m[2])
  return h < 24 && mi < 60 ? `${String(h).padStart(2, '0')}:${String(mi).padStart(2, '0')}` : null
}
/** Where a clock time falls on the plan's night, which begins at noon: 01:30 belongs to the evening before (plan-workspace.md, (e)). */
export const nightMinute = (hhmm: string): number => { const [h, m] = hhmm.split(':').map(Number); return h * 60 + m + (h < 12 ? 1440 : 0) }

/** The stored grid with the choice: the same grid keeps its panels' ids; a new one sends only the cells left out, and the box makes the panels. */
function mosaicDoc(had: MosaicDoc | null, c: MosaicChoice): MosaicDoc {
  const layout = `${c.columns}x${c.rows}`
  const same = !!had && had.columns === c.columns && had.rows === c.rows
  const panels = same
    ? (had!.panels ?? []).map((p) => ({ ...p, enabled: !c.off.includes(`${p.col},${p.row}`) }))
    : c.off.map((k) => { const [col, row] = k.split(',').map(Number); return { id: '', col, row, enabled: false, seq: 0 } })
  return { ...(had ?? {}), columns: c.columns, rows: c.rows, overlap_pct: c.overlap, order: c.order, panels, layout }
}
const find = (f: PlanForm, id: string) => f.targets.findIndex((x) => x.id === id)
export const edits = {
  move: (id: string, by: number) => (f: PlanForm) => { const i = find(f, id), j = i + by; if (i < 0 || j < 0 || j >= f.targets.length) return; const [x] = f.targets.splice(i, 1); f.targets.splice(j, 0, x) },
  moveTo: (id: string, at: number) => (f: PlanForm) => { const i = find(f, id); if (i < 0 || at < 0 || at >= f.targets.length || at === i) return; const [x] = f.targets.splice(i, 1); f.targets.splice(at, 0, x) },
  remove: (id: string) => (f: PlanForm) => { f.targets = f.targets.filter((x) => x.id !== id) },
  enable: (id: string, on: boolean) => (f: PlanForm) => { const x = f.targets[find(f, id)]; if (x) x.enabled = on },
  /** `null` takes the time away: the target starts when the one before it ends. */
  start: (id: string, hhmm: string | null) => (f: PlanForm) => { const x = f.targets[find(f, id)]; if (x) x.start = hhmm ? { rule: 'at_time', at_local: hhmm } : { rule: 'asap', at_local: null } },
  note: (id: string, note: string) => (f: PlanForm) => { const x = f.targets[find(f, id)]; if (x) x.note = note },
  angle: (id: string, deg: number | null) => (f: PlanForm) => { const x = f.targets[find(f, id)]; if (x) x.framing = { ...(x.framing ?? {}), angle_deg: deg } },
  /** The framing's sky angle and centre offset together (the Frame screen): an offset of zero is not kept. */
  framing: (id: string, deg: number | null, east: number, north: number, mosaic?: MosaicChoice | null) => (f: PlanForm) => {
    const x = f.targets[find(f, id)]
    if (!x) return
    const { offset_east_arcmin: _e, offset_north_arcmin: _n, ...rest } = x.framing ?? { angle_deg: null }
    void _e; void _n
    x.framing = { ...rest, angle_deg: deg, ...(east ? { offset_east_arcmin: east } : {}), ...(north ? { offset_north_arcmin: north } : {}) }
    if (mosaic !== undefined) { if (mosaic) x.framing.mosaic = mosaicDoc(x.framing.mosaic ?? null, mosaic); else delete x.framing.mosaic }
  },
  /** What a mosaic's card sets that is not framing: the visit order, and whether a panel is taken. */
  mosaic: (id: string, change: (m: MosaicDoc) => void) => (f: PlanForm) => { const m = f.targets[find(f, id)]?.framing?.mosaic; if (m) change(m) },
  /** The targets that have a time take the places of those that have one, in time order; the others stay where they are. */
  sortByStart: () => (f: PlanForm) => {
    const slots = f.targets.map((x, i) => (x.start?.rule === 'at_time' && x.start.at_local ? i : -1)).filter((i) => i >= 0)
    const timed = slots.map((i) => f.targets[i]).sort((a, b) => nightMinute(a.start!.at_local!) - nightMinute(b.start!.at_local!))
    slots.forEach((i, k) => { f.targets[i] = timed[k] })
  },
}
/** Whether the start times go down along the plan's order (what *Sort by start time* fixes). */
export function startsOutOfOrder(targets: PlanTargetDoc[]): boolean {
  let last = -1
  for (const x of targets) {
    if (x.enabled === false || x.start?.rule !== 'at_time' || !x.start.at_local) continue
    const m = nightMinute(x.start.at_local)
    if (m < last) return true
    last = m
  }
  return false
}

// ------------------------------------------------------------------ the plans themselves: switch, new, copy, rename, delete, import
export async function switchPlan(id: string): Promise<Problem | null> {
  const w = await call('PUT', '/active', { id })
  if (!ok(w)) return problem(w)
  set({ selected: null })
  await refreshPlans()
  return null
}
/** A new plan (empty, or a copy of the active one) becomes the active plan. */
export async function createPlan(name: string, copyOf?: string): Promise<Problem | null> {
  const w = await call('POST', '', { name, ...(copyOf ? { from_plan: copyOf } : { form: { rules: await newPlanRules() } }) })
  if (!ok(w)) return problem(w)
  return switchPlan(String(w.json.id ?? ''))
}
export async function renamePlan(name: string): Promise<Problem | null> {
  const r = await editPlan(() => undefined, { name })
  return r.ok ? null : r.problem
}
/** Deletes the active plan (the box refuses while it runs); the answer is the plan, so *Undo* can post it back with its id. */
export async function deletePlan(): Promise<{ doc: PlanDoc } | { problem: Problem }> {
  const d = state.doc
  if (!d) return { problem: { kind: 'failed', text: t('plan.failed') } }
  const w = await call('DELETE', `/${encodeURIComponent(d.id)}`, undefined, d.rev)
  if (!ok(w)) { const p = problem(w); if (p.kind === 'stale') set({ conflict: true }); return { problem: p } }
  set({ selected: null })
  await refreshPlans()
  const next = state.plans[0]
  if (next) await switchPlan(next.id)
  return { doc: d }
}
export async function undoDelete(doc: PlanDoc): Promise<Problem | null> {
  const w = await call('POST', '', { id: doc.id, name: doc.name, ...(doc.night !== undefined ? { night: doc.night } : {}), form: doc.form })
  if (!ok(w) && w.status !== 409) return problem(w)
  return switchPlan(doc.id)
}
/** A plan's own JSON (an export) becomes a new plan; `dry` only asks whether the box would take it. */
export async function importPlan(text: string, dry = false): Promise<Problem | null> {
  let body: unknown
  try { body = JSON.parse(text) } catch { return { kind: 'failed', text: t('plan.import_bad') } }
  const w = await call('POST', `/import${dry ? '?dry_run=true' : ''}`, body)
  if (!ok(w)) return problem(w)
  if (dry) return null
  return typeof w.json.id === 'string' ? switchPlan(w.json.id) : null
}

// ------------------------------------------------------------------ the check
let checkKey = ''
let checking = 0
/** The connected wheel's filter names: the check says which blocks name a filter the wheel lacks, so it is read again when the names change. */
let wheelSig = ''
export function noteWheel(filters: string[] | null | undefined, recording: boolean): void {
  const sig = filters ? filters.join('|') : ''
  if (sig === wheelSig) return
  wheelSig = sig
  ensureCheck(recording)
}
/** Reads the plan's check when the plan (or whether a recording runs) is not the one it was read for: the structural checks always, the sky's while no recording runs. */
export function ensureCheck(recording: boolean, force = false): void {
  const d = state.doc
  if (!d) { if (state.check) set({ check: null }); checkKey = ''; return }
  const key = `${d.id}|${d.rev}|${recording}|${wheelSig}`
  if (key === checkKey && !force) return
  checkKey = key
  const mine = ++checking
  void call('GET', `/${encodeURIComponent(d.id)}/check`).then((w) => {
    if (checkKey !== key || checking !== mine || !ok(w)) return
    const j = w.json as Partial<CheckDoc>
    set({ check: foldCheck({ ...(j as CheckDoc), blocking: j.blocking ?? [], warnings: j.warnings ?? [], targets: j.targets ?? [] }) })
  })
}
/** The Dry run's *Work out again*: the same read, asked for even when the plan is the one it was read for (the sky, the Moon and the clock move on). */
export function refreshCheck(recording: boolean): void { ensureCheck(recording, true) }
export const checkIssues = (c: CheckDoc | null, targetId: string | null): CheckIssue[] => (c ? [...c.blocking.map((i) => ({ ...i, blocking: true })), ...c.warnings] : []).filter((i) => i.target_id === targetId)
export const checkTarget = (c: CheckDoc | null, id: string): CheckTarget | null => c?.targets.find((x) => x.id === id) ?? null

/** The check of the active plan, read again when the plan changes (or a recording starts or ends: the sky's part waits for it). */
export function useCheck(recording: boolean): CheckDoc | null {
  const s = useSyncExternalStore(subscribe, () => state)
  const id = s.doc?.id, rev = s.doc?.rev
  useEffect(() => { ensureCheck(recording) }, [id, rev, recording])
  return s.check
}

/** The plan that was just deleted, for *Undo* (10 seconds). */
let deleted: PlanDoc | null = null
let deletedTimer = 0
const deletedListeners = new Set<() => void>()
export function rememberDeleted(doc: PlanDoc | null): void {
  deleted = doc
  window.clearTimeout(deletedTimer)
  if (doc) deletedTimer = window.setTimeout(() => rememberDeleted(null), 10_000)
  deletedListeners.forEach((f) => f())
}
export function useDeleted(): PlanDoc | null {
  return useSyncExternalStore((f) => { deletedListeners.add(f); return () => { deletedListeners.delete(f) } }, () => deleted)
}
