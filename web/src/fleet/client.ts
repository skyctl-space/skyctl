// The home page talking to another box (ADR 0093): reads, the end of its own key and, with a Manage key, that box's night (`managed.ts`). No cookie
// ever goes (`credentials: 'omit'`), the key is a header and never part of an address, and a redirect is not followed.
import { api } from '../api'
import { tr } from '../i18n'
import { homeFetch } from './managed'
import { forgetProof, proveBox } from './proof'

/** Another box, as this browser remembers it. The key is kept here and nowhere else. */
export interface Peer { box_id: string; name: string; origin: string; token: string; rights: Rights; scope_id: string
  /** keep trying to reach it for ever (until Stop retrying); off by default, an added box is tried six times */
  keep?: boolean }
/** What the key may do there, as the box said when it made it (ADR 0093): that box's admin chose it with the code. */
export type Rights = 'watch' | 'manage'
/** One mount and everything on it; a box by itself is a scope of one head. */
export interface Scope { id: string; name: string; role: 'standalone' | 'master' | 'head' }
export interface Head { id: string; role: string; camera: string | null; filter: string | null; temperature_c: number | null; capture: { state: string; done: number; total: number | null; paused: boolean }; last_frame_unix: number | null }

export interface Glance {
  box_id: string; name: string; version: string
  scope: Scope
  heads: Head[]
  events: { epoch: string; seq: number }
  state: 'need' | 'running' | 'waiting' | 'paused' | 'recording' | 'idle'
  /** `at_unix`: when the computer raised it */
  alerts: { level: string; text: string; key?: string | null; params?: Record<string, string> | null; at_unix?: number }[]
  /** what the computer is for: a solar one has no night to draw */
  mode?: string
  parked?: boolean
  run: { plan: string; state: string; target: string | null; target_index: number; targets_total: number; waiting_for: string | null; waiting_until_unix: number | null; started_unix: number; ended_unix: number | null } | null
  guide: { state: string; rms_arcsec: number | null; rms_px: number | null } | null
  mount: boolean
  rig: { setup: string | null; camera: string | null; mount: string | null } | null
  focal_mm: number | null
  drive: { free: number | null; total: number | null; available: boolean } | null
  server_time_unix_ms: number
}

export type Problem = 'offline' | 'key' | 'unpaired' | 'fleet_off' | 'wrong_box' | 'mixed' | 'code' | 'closed' | 'wait' | 'reload'
export class FleetError extends Error { constructor(readonly problem: Problem) { super(problem) } }

const KEY = 'skyctl.fleet'

export function loadPeers(): Peer[] {
  try {
    const v = JSON.parse(window.localStorage.getItem(KEY) ?? '[]') as unknown
    return Array.isArray(v) ? v.filter((p): p is Peer => !!p && typeof p.box_id === 'string' && typeof p.origin === 'string' && typeof p.token === 'string').map((p) => ({ ...p, rights: p.rights === 'manage' ? 'manage' : 'watch', scope_id: p.scope_id ?? '', keep: p.keep === true })) : []
  } catch { return [] }
}
export function storePeers(list: Peer[]): void { window.localStorage.setItem(KEY, JSON.stringify(list)) }

/** A page on https cannot call a box on plain http: say so instead of failing. */
export const mixedContent = (origin: string): boolean => window.location.protocol === 'https:' && origin.startsWith('http:')

/** `host:port` or an address typed with or without its scheme, as an origin; the box decides whether it may be one. */
export function asOrigin(typed: string): string {
  const s = typed.trim().replace(/\/+$/, '')
  return (/^https?:\/\//i.test(s) ? s : `http://${s}`).toLowerCase()
}

// an origin the page's own policy refused: the peer was added after the page was loaded (or before sign-in)
const blocked = new Set<string>()
if (typeof document !== 'undefined') document.addEventListener('securitypolicyviolation', (e) => { try { blocked.add(new URL(e.blockedURI).origin) } catch { /* not an address */ } })

async function call(origin: string, path: string, init: RequestInit = {}): Promise<Response> {
  if (mixedContent(origin)) throw new FleetError('mixed')
  const ctl = new AbortController()
  const timer = window.setTimeout(() => ctl.abort(), 10_000)
  try {
    return await homeFetch(origin + path, { ...init, signal: ctl.signal, credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store' })
  } catch {
    throw new FleetError(blocked.has(origin) ? 'reload' : 'offline')
  } finally {
    window.clearTimeout(timer)
  }
}

export async function hello(origin: string): Promise<{ box_id: string; name: string; auth: string; fleet?: boolean; scope?: Scope }> {
  const r = await call(origin, '/api/hello')
  if (!r.ok) throw new FleetError('offline')
  return r.json()
}

/** The 6 digits shown by the other box (Settings, Security, Add a device) give a key for this page. */
export async function pair(origin: string, code: string, label: string): Promise<{ token: string; box_id: string; rights?: Rights }> {
  const r = await call(origin, '/api/auth/pair', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code, label, token: true }) })
  if (r.ok) return r.json()
  // 403 or an unreadable preflight: the other box has the fleet off; 409: it has no password yet; 429: too many tries
  throw new FleetError(r.status === 429 ? 'wait' : r.status === 409 || r.status === 403 ? 'closed' : 'code')
}

// which box answers at an address was checked once (an honest-mistake guard, not proof): the key goes only to the box it was made by
const checked = new Map<string, string>()
export const forgetChecked = (origin: string): void => { checked.delete(origin); forgetProof() }

const matching = (rev: number | undefined): Record<string, string> => (rev === undefined ? {} : { 'if-match': `"${rev}"` })

async function keyed(peer: Peer, path: string, method = 'GET', body?: unknown, ifMatch?: number): Promise<Response> {
  if (checked.get(peer.origin) !== peer.box_id) {
    const h = await hello(peer.origin)
    if (h.box_id !== peer.box_id) throw new FleetError('wrong_box')
    checked.set(peer.origin, peer.box_id)
  }
  // the computer proves it holds this key before the key is sent (ADR 0093, addendum of 2026-12-31); nothing is sent to one that does not
  // (an older computer answers `hello` but not this route in a way the browser may read: that is "older", not "does not answer")
  const proof = await proveBox(peer, (p) => call(peer.origin, p)).catch(async (e) => {
    if ((e as FleetError).problem !== 'offline') throw e
    const h = await hello(peer.origin).catch(() => null)
    if (h && h.box_id === peer.box_id && !h.fleet) return 'older' as const
    throw e
  })
  if (proof !== 'ok') {
    checked.delete(peer.origin)
    throw new FleetError(proof === 'wrong' ? 'wrong_box' : proof === 'no_key' ? 'key' : 'fleet_off')
  }
  let r: Response
  try {
    r = await call(peer.origin, path, { method, headers: { authorization: `Bearer ${peer.token}`, ...(body === undefined ? {} : { 'content-type': 'application/json' }), ...matching(ifMatch) }, body: body === undefined ? undefined : JSON.stringify(body) })
  } catch (e) {
    checked.delete(peer.origin)
    // the box answers `hello` but not the call with the key (the preflight of its page is refused): its switch is off, or the key is gone
    if ((e as FleetError).problem === 'offline') {
      const h = await hello(peer.origin).catch(() => null)
      if (h && h.box_id === peer.box_id) throw new FleetError(h.fleet ? 'key' : 'fleet_off')
    }
    throw e
  }
  if (r.status === 401 || r.status === 403) throw new FleetError('key')
  if (!r.ok && method !== 'GET') {
    // an action's refusal is the box's own sentence ("no mount is connected"), not "the box does not answer"
    const e = (await r.json().catch(() => ({}))) as { error?: string; key?: string; params?: Record<string, string> }
    throw new Error(tr(e.key, e.params, e.error ?? r.statusText))
  }
  if (!r.ok) throw new FleetError('offline')
  return r
}

/**
 * One way to talk to a box, this one or another (ADR 0093): `path` is under `/api`, and what another box answers depends on the key's rights. The
 * ticket and the status stream join it when the main screens use it for another box (slice M2a of the design).
 */
export interface BoxClient {
  peer: Peer | null
  api<T>(method: string, path: string, body?: unknown, ifMatch?: number): Promise<T>
  picture(): Promise<Blob>
}

export function boxClient(peer: Peer | null): BoxClient {
  if (peer) {
    return {
      peer,
      api: async <T,>(method: string, path: string, body?: unknown, ifMatch?: number): Promise<T> => {
        const r = await keyed(peer, `/api${path}`, method, body, ifMatch)
        return (r.status === 204 ? undefined : await r.json()) as T
      },
      picture: async () => (await keyed(peer, '/snapshot.jpg')).blob(),
    }
  }
  return {
    peer,
    // never through `api`: while another box is managed that goes to it, and a button on THIS box's pane must act on this box
    api: async <T,>(method: string, path: string, body?: unknown, ifMatch?: number): Promise<T> => {
      const headers: Record<string, string> = { ...(body === undefined ? {} : { 'content-type': 'application/json' }), ...matching(ifMatch) }
      if (method !== 'GET') headers['Idempotency-Key'] = Math.random().toString(36).slice(2) + Date.now().toString(36)
      const r = await homeFetch(`/api${path}`, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) })
      const j = r.status === 204 ? undefined : await r.json().catch(() => ({}))
      if (!r.ok) {
        const e = j as { error?: string; key?: string; params?: Record<string, string> } | undefined
        throw new Error(tr(e?.key, e?.params, e?.error ?? r.statusText))
      }
      return j as T
    },
    picture: async () => {
      // this box's picture, also while the page manages another
      const r = await homeFetch('/snapshot.jpg', { cache: 'no-store' })
      if (!r.ok) throw new FleetError('offline')
      return r.blob()
    },
  }
}

export const glanceOf = (peer: Peer | null): Promise<Glance> => boxClient(peer).api<Glance>('GET', '/glance')
export const endKey = (peer: Peer): Promise<void> => boxClient(peer).api<void>('DELETE', '/fleet/key')

/** A box in the home box's list: where it is and what it is called, never a key. */
export interface HomePeer { origin: string; box_id: string; name: string; scope_id: string
  /** the page address (of the home computer) that added or paired it last: where that browser keeps its key */
  added_from?: string }
export const homePeers = async (): Promise<HomePeer[]> => (await api<{ peers: HomePeer[] }>('GET', '/fleet/peers')).peers
export const addHomePeer = async (origin: string, box?: { box_id: string; name: string; scope_id: string }): Promise<HomePeer[]> => (await api<{ peers: HomePeer[] }>('POST', '/fleet/peers', { origin, ...box })).peers
export const dropHomePeer = (origin: string): Promise<unknown> => api('DELETE', '/fleet/peers', { origin })
export const nearby = (): Promise<{ available: boolean; boxes: { box_id: string; name: string; origin: string }[] }> => api('GET', '/boxes/nearby')
