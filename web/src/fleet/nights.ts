// Every scope's night, for the views that put them together (ADR 0093, mockups 12 to 14): the active plan and its check of each box this page can
// run, read with the key's own routes (`GET /api/plans`, `/plans/:id`, `/plans/:id/check`), and the one write of *Add to the other scope's night*.
import { useEffect, useState } from 'react'
import { boxClient, FleetError, type BoxClient, type Peer } from './client'
import { api as pageApi } from '../api'
import { useFleet, type Box } from './store'
import { managed } from './managed'
import { problemText, scopeOf } from './Card'
import { t } from '../i18n'
import { serverTime } from '../timeofday'
import { foldCheck } from '../deepsky/mosaic/model'
import { moonOf, withMoonRule } from '../deepsky/limits/moon'
import type { CheckDoc, PlanDoc } from '../deepsky/plan/api'
import type { TargetProgress } from '../deepsky/review/data'

export const idOf = (b: Box): string => b.peer?.box_id ?? 'home'
/** The box whose night the page's own screens show. */
export const isHere = (b: Box): boolean => (b.peer?.box_id ?? null) === (managed?.box_id ?? null)
/** The scopes this page can run: this box, and every box whose key has Manage. */
export const manageable = (boxes: Box[]): Box[] => boxes.filter((b) => !b.peer || (b.peer.rights === 'manage' && !!b.peer.token))

export interface ScopeNight { plan: PlanDoc | null; check: CheckDoc | null; /** light kept so far on each target, for the progress bars of Night side by side */ progress?: TargetProgress[] }

const READ_MS = 10_000
// the check is the other box's sky work: asked again when the plan changes, else only now and then
const CHECK_MS = 120_000
const nights = new Map<string, ScopeNight & { rev: string; checked: number }>()

async function read(peer: Peer | null, key: string): Promise<void> {
  const { api } = boxClient(peer)
  const list = await api<{ active: string | null }>('GET', '/plans')
  if (!list.active) { nights.set(key, { plan: null, check: null, rev: '', checked: Date.now() }); return }
  const path = `/plans/${encodeURIComponent(list.active)}`
  const plan = await api<PlanDoc>('GET', path)
  const had = nights.get(key)
  const rev = `${plan.id}|${plan.rev}`
  if (had && had.rev === rev && had.check && Date.now() - had.checked < CHECK_MS) { nights.set(key, { ...had, plan }); return }
  const check = await api<CheckDoc>('GET', `${path}/check`).then((c) => foldCheck({ ...c, blocking: c.blocking ?? [], warnings: c.warnings ?? [], targets: c.targets ?? [] }), () => null)
  const progress = await api<{ targets: TargetProgress[] }>('GET', `${path}/progress`).then((r) => r.targets ?? [], () => undefined)
  nights.set(key, { plan, check, progress, rev, checked: Date.now() })
}

/** The nights of these boxes (by [`idOf`]), read while the caller is drawn. A box that does not answer keeps what was last read. */
export function useNights(boxes: Box[]): Map<string, ScopeNight> {
  const [, setN] = useState(0)
  const keys = boxes.map(idOf).join('|')
  useEffect(() => {
    let gone = false
    const busy = new Set<string>()
    const tick = () => {
      if (document.visibilityState !== 'visible') return
      for (const b of boxes) {
        const key = idOf(b)
        if (busy.has(key)) continue
        busy.add(key)
        read(b.peer, key).then(() => { if (!gone) setN((n) => n + 1) }, () => { /* said by the box's glance */ }).finally(() => busy.delete(key))
      }
    }
    tick()
    const h = window.setInterval(tick, READ_MS)
    return () => { gone = true; window.clearInterval(h) }
  }, [keys]) // eslint-disable-line react-hooks/exhaustive-deps
  return nights
}

/** The other scopes this page can run (never the one its screens show). Empty with the fleet off: nothing is asked and nothing is drawn. */
export function useOtherScopes(fleet: boolean): Box[] {
  const boxes = useFleet(fleet)
  return fleet ? manageable(boxes).filter((b) => !isHere(b) && (b.peer || b.glance)) : []
}

export interface Bar { n: number; name: string; a: number; b: number }
export const barsOf = (n: ScopeNight | undefined): Bar[] => (n?.check?.targets ?? []).filter((x) => x.start && x.end)
  .map((x) => ({ n: x.number, name: n?.plan?.form.targets.find((y) => y.id === x.id)?.object.name ?? '', a: x.start!.t, b: x.end!.t }))
export const darkOf = (n: ScopeNight | undefined) => (n?.check?.dark ? { a: n.check.dark.start.t, b: n.check.dark.end.t } : null)

// ------------------------------------------------------------------ Add to the other scope's night

export interface Added { plan: string; undo: () => Promise<void> }

const bodyOf = (d: PlanDoc) => { const { rev: _r, tree: _t, target_id: _i, ...b } = d as PlanDoc & { tree?: unknown; target_id?: unknown }; void _r; void _t; void _i; return b }

interface SkyObjectDoc { object: { id: string; name: string; ra_hours: number; dec_deg: number; kind?: string; mag?: number | null; size_arcmin?: number | null } }

/** Makes this page's custom object on the other computer and answers the id it has there. The page's own box answers where the object is; a note is taken
 *  only from this box's own list (a computer you manage does not hand its list to a page). */
async function copyAlong(to: BoxClient['api'], id: string): Promise<string> {
  const from = await pageApi<SkyObjectDoc>('GET', `/sky/objects/${encodeURIComponent(id)}`)
  const o = from.object
  const note = await pageApi<{ objects: { id: string; note?: string }[] }>('GET', '/sky/user-objects').then((l) => l.objects.find((x) => x.id === id)?.note, () => undefined)
  const made = await to<{ object: { id: string } }>('POST', '/sky/user-objects/copy', {
    id, name: o.name, ra_deg: o.ra_hours * 15, dec_deg: o.dec_deg, epoch: 'j2000', kind: o.kind, mag: o.mag ?? undefined, size_arcmin: o.size_arcmin ?? undefined, note,
  })
  return made.object.id
}

/** One more target in that box's active plan (made when it has none). Nothing moves: a plan is a document. Refusals come back as that box's own sentence. */
export async function addToScope(box: Box, objectId: string): Promise<Added> {
  const { api } = boxClient(box.peer)
  try {
    // an object of your own is first made on that computer (a new Manage route, its text cleaned there like any import); asking twice makes one
    if (objectId.startsWith('user:')) objectId = await copyAlong(api, objectId)
    const list = await api<{ active: string | null; plans: { id: string }[] }>('GET', '/plans')
    let id = list.active ?? list.plans[0]?.id
    if (!id) id = (await api<{ id: string }>('POST', '/plans', { name: t('plan.first_name'), form: { rules: { cloud_hold: true, hfr_alert: true, hfr_rise_pct: 40, hfr_rise_frames: 5 } } })).id
    if (id !== list.active) await api('PUT', '/plans/active', { id })
    const path = `/plans/${encodeURIComponent(id)}`
    const before = await api<PlanDoc>('GET', path)
    const made = await api<PlanDoc & { target_id?: string }>('POST', `${path}/targets`, { object_id: objectId, mode: 'add' }, before.rev)
    let rev = made.rev
    // a new target takes its Moon rule from its filters, as on this page's own plan
    const form = structuredClone(made.form)
    const x = form.targets.find((y) => y.id === made.target_id)
    if (x && moonOf(x.constraints) === 'none') {
      x.constraints = withMoonRule(x.constraints, x.blocks ?? [])
      rev = (await api<PlanDoc>('PUT', path, { ...bodyOf(made), form }, rev)).rev
    }
    nights.delete(idOf(box))
    return { plan: made.name, undo: async () => { await api('PUT', path, bodyOf(before), rev); nights.delete(idOf(box)) } }
  } catch (e) {
    throw e instanceof FleetError ? new Error(problemText(e.problem, scopeOf(box))) : e
  }
}

// ------------------------------------------------------------------ marks on a strip (mockup 14)

export interface StripMark { t: number; kind: 'flip' | 'af' | 'warn' | 'filt'; text: string }

/** What happens when on a scope's night, for its lane on Monitor's strip: flips and autofocus runs as the check placed them, a warning at the start of the
 *  target it is about, and each change of filter inside a target (the target's hours cut in proportion to its blocks' exposure: the plan says the order, not the times). */
export function marksOf(n: ScopeNight | undefined): StripMark[] {
  const check = n?.check, plan = n?.plan
  if (!check) return []
  const out: StripMark[] = []
  for (const l of check.timeline ?? []) {
    if (l.kind === 'flip') out.push({ t: l.t, kind: 'flip', text: t('fleet.mark_flip', { time: serverTime(l.t_local) }) })
    else if (l.kind === 'autofocus') out.push({ t: l.t, kind: 'af', text: l.text })
  }
  const placed = new Map(check.targets.filter((x) => x.start && x.end).map((x) => [x.id, x]))
  for (const w of check.warnings) {
    const at = w.target_id ? placed.get(w.target_id)?.start : null
    if (at) out.push({ t: at.t, kind: 'warn', text: w.text })
  }
  for (const x of plan?.form.targets ?? []) {
    const p = placed.get(x.id)
    const blocks = (x.blocks ?? []).filter((b) => b.enabled !== false && b.count > 0 && b.exposure_s > 0)
    if (!p?.start || !p.end || blocks.length < 2) continue
    const rounds = Math.max(1, x.rounds ?? 1)
    const seq = Array.from({ length: rounds }, () => blocks).flat()
    const total = seq.reduce((a, b) => a + b.count * b.exposure_s, 0)
    let used = 0
    seq.forEach((b, i) => {
      if (i > 0 && b.filter !== seq[i - 1].filter) out.push({ t: p.start!.t + (used / total) * (p.end!.t - p.start!.t), kind: 'filt', text: t('fleet.mark_filter', { filter: b.filter || t('fleet.no_filter') }) })
      used += b.count * b.exposure_s
    })
  }
  return out.sort((a, b) => a.t - b.t)
}
