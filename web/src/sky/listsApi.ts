import { requestSignIn } from '../access/auth'

/**
 * The store routes of the sky (`/api/sky/lists`, `/api/sky/user-objects`; ADR 0070, milestone I7): a person's own lists and own objects. Every write names
 * the revision it read (`If-Match`); a stale one is a 409 that carries the list as it is now, and the page asks the person what to do. Nothing here moves
 * the mount (R5): a row only names an object, and the Go to is the card's.
 */
export interface ListItem { ref: string; note?: string }
export interface ListDoc { id: string; name: string; rev: number; items: ListItem[]; next?: number | null; created_utc?: string; changed_utc?: string }
export interface ListSummary { id: string; name: string; rev: number; count: number; next?: number | null }
export interface UserObject { id: string; name: string; ra_deg: number; dec_deg: number; kind?: string; note?: string | null; origin?: string }
export interface Damaged { file: string; reason: string }

export type StoreProblem =
  | { kind: 'conflict'; current: ListDoc | null }
  | { kind: 'busy'; retryS: number }
  | { kind: 'needs_rev' }
  | { kind: 'too_many'; what: 'lists' | 'items' | 'objects'; max: number }
  | { kind: 'read_only' }
  | { kind: 'duplicate' }
  | { kind: 'missing' }
  | { kind: 'failed'; message: string }

export type Done<T> = { ok: true; value: T; rev: number | null } | { ok: false; problem: StoreProblem }

interface Wire { status: number; json: Record<string, unknown>; etag: string | null; retry: number }

async function call(method: string, path: string, opts: { body?: unknown; ifMatch?: number | null } = {}): Promise<Wire> {
  const headers: Record<string, string> = {}
  if (opts.body !== undefined) headers['Content-Type'] = 'application/json'
  if (opts.ifMatch != null) headers['If-Match'] = `"${opts.ifMatch}"`
  let r: Response
  try {
    r = await fetch('/api/sky' + path, { method, headers, body: opts.body === undefined ? undefined : JSON.stringify(opts.body) })
  } catch {
    return { status: 0, json: {}, etag: null, retry: 0 }
  }
  const json = (await r.json().catch(() => ({}))) as Record<string, unknown>
  if (r.status === 401) requestSignIn()
  return { status: r.status, json, etag: r.headers.get('ETag'), retry: Number(r.headers.get('Retry-After')) || 1 }
}

const revOf = (w: Wire): number | null => {
  const m = /(\d+)/.exec(w.etag ?? '')
  if (m) return Number(m[1])
  return typeof w.json.rev === 'number' ? w.json.rev : null
}

function problem(w: Wire): StoreProblem {
  const key = typeof w.json.key === 'string' ? w.json.key : ''
  const text = typeof w.json.error === 'string' ? w.json.error : ''
  if (w.status === 409 && key === 'error.sky.stale') return { kind: 'conflict', current: (w.json.current as ListDoc | undefined) ?? null }
  if (w.status === 428) return { kind: 'needs_rev' }
  if (w.status === 429 || key === 'error.sky.writes_busy') return { kind: 'busy', retryS: Math.min(10, Math.max(1, w.retry)) }
  if (key === 'error.sky.read_only') return { kind: 'read_only' }
  if (key === 'error.sky.duplicate_item') return { kind: 'duplicate' }
  if (w.status === 404) return { kind: 'missing' }
  const max = Number((w.json.params as Record<string, unknown> | undefined)?.max ?? 0)
  if (key === 'error.sky.too_many_lists') return { kind: 'too_many', what: 'lists', max }
  if (key === 'error.sky.too_many_items') return { kind: 'too_many', what: 'items', max }
  if (key === 'error.sky.too_many_objects') return { kind: 'too_many', what: 'objects', max }
  return { kind: 'failed', message: text }
}

function done<T>(w: Wire, pick: (j: Record<string, unknown>) => T): Done<T> {
  if (w.status >= 200 && w.status < 300) return { ok: true, value: pick(w.json), rev: revOf(w) }
  return { ok: false, problem: problem(w) }
}

export const listLists = async () => done(await call('GET', '/lists'), (j) => ({
  lists: (j.lists as ListSummary[] | undefined) ?? [],
  max: Number((j.limits as { max_lists?: number } | undefined)?.max_lists ?? 200),
  damaged: (j.damaged as Damaged[] | undefined) ?? [],
}))
export const getList = async (id: string) => done(await call('GET', `/lists/${encodeURIComponent(id)}`), (j) => j as unknown as ListDoc)
export const createList = async (body: { name: string; items?: ListItem[]; next?: number | null; id?: string }) =>
  done(await call('POST', '/lists', { body }), (j) => j as unknown as ListDoc)
export const saveList = async (doc: ListDoc, rev: number, force = false) =>
  done(await call('PUT', `/lists/${encodeURIComponent(doc.id)}`, { body: { name: doc.name, items: doc.items, next: doc.next ?? null, ...(force ? { force: true } : {}) }, ifMatch: force ? null : rev }), (j) => j as unknown as ListDoc)
export const deleteList = async (id: string, rev: number) =>
  done(await call('DELETE', `/lists/${encodeURIComponent(id)}`, { ifMatch: rev }), (j) => j as unknown as ListDoc)

export const listObjects = async () => done(await call('GET', '/user-objects'), (j) => ({
  rev: Number(j.rev ?? 0),
  objects: (j.objects as UserObject[] | undefined) ?? [],
  max: Number((j.limits as { max_objects?: number } | undefined)?.max_objects ?? 5000),
  damaged: (j.damaged as Damaged[] | undefined) ?? [],
}))
export const createObject = async (body: Omit<UserObject, 'id'> & { id?: string }, rev: number) =>
  done(await call('POST', '/user-objects', { body, ifMatch: rev }), (j) => ({ object: j.object as UserObject, dropped: Number(j.dropped ?? 0) }))
export const deleteObject = async (id: string, rev: number) =>
  done(await call('DELETE', `/user-objects/${encodeURIComponent(id.replace(/^user:/, ''))}`, { ifMatch: rev }), (j) => j.object as UserObject)

/** An object is created against the revision of the whole set: a stale one is read again once, because adding one more object clashes with nothing. */
export async function addObject(body: Omit<UserObject, 'id'> & { id?: string }): Promise<Done<{ object: UserObject; dropped: number }>> {
  for (let i = 0; i < 2; i++) {
    const cur = await listObjects()
    if (!cur.ok) return cur
    const r = await createObject(body, cur.value.rev)
    if (r.ok || r.problem.kind !== 'conflict') return r
  }
  return { ok: false, problem: { kind: 'failed', message: '' } }
}
export async function removeObject(id: string): Promise<Done<UserObject>> {
  for (let i = 0; i < 2; i++) {
    const cur = await listObjects()
    if (!cur.ok) return cur
    const r = await deleteObject(id, cur.value.rev)
    if (r.ok || r.problem.kind !== 'conflict') return r
  }
  return { ok: false, problem: { kind: 'failed', message: '' } }
}

/** Puts one object in a list: read the list, add the reference, save against the revision just read. A clash is read again once (an add commutes). */
export async function addToList(listId: string, ref: string): Promise<Done<ListDoc>> {
  for (let i = 0; i < 2; i++) {
    const cur = await getList(listId)
    if (!cur.ok) return cur
    if (cur.value.items.some((x) => x.ref === ref)) return { ok: false, problem: { kind: 'duplicate' } }
    const r = await saveList({ ...cur.value, items: [...cur.value.items, { ref }] }, cur.value.rev)
    if (r.ok || r.problem.kind !== 'conflict') return r
  }
  return { ok: false, problem: { kind: 'failed', message: '' } }
}
export async function removeFromList(listId: string, ref: string): Promise<Done<ListDoc>> {
  for (let i = 0; i < 2; i++) {
    const cur = await getList(listId)
    if (!cur.ok) return cur
    const at = cur.value.items.findIndex((x) => x.ref === ref)
    if (at < 0) return cur
    const items = cur.value.items.filter((x) => x.ref !== ref)
    const next = cur.value.next == null ? null : cur.value.next > at ? cur.value.next - 1 : cur.value.next === at ? null : cur.value.next
    const r = await saveList({ ...cur.value, items, next }, cur.value.rev)
    if (r.ok || r.problem.kind !== 'conflict') return r
  }
  return { ok: false, problem: { kind: 'failed', message: '' } }
}
