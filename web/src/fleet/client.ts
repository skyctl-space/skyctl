// The home page talking to another box (ADR 0093). Only reads, and the end of its own key: nothing on another box is moved from here. No cookie
// ever goes (`credentials: 'omit'`), the key is a header and never part of an address, and a redirect is not followed.
import { api } from '../api'

/** Another box, as this browser remembers it. The key is kept here and nowhere else. */
export interface Peer { box_id: string; name: string; origin: string; token: string }

export interface Glance {
  box_id: string; name: string; version: string; epoch: string; head: number
  state: 'need' | 'running' | 'waiting' | 'paused' | 'recording' | 'idle'
  alerts: { level: string; text: string; key?: string | null; params?: Record<string, string> | null }[]
  run: { plan: string; state: string; target: string | null; target_index: number; targets_total: number; waiting_for: string | null; waiting_until_unix: number | null; started_unix: number; ended_unix: number | null } | null
  capture: { state: string; done: number; total: number | null; paused: boolean }
  guide: { state: string; rms_arcsec: number | null; rms_px: number | null } | null
  camera: { name: string; temperature_c: number | null } | null
  mount: boolean
  rig: { setup: string | null; camera: string | null; mount: string | null } | null
  focal_mm: number | null
  drive: { free: number | null; total: number | null; available: boolean } | null
  last_frame_unix: number | null
  server_time_unix_ms: number
}

export type Problem = 'offline' | 'key' | 'wrong_box' | 'mixed' | 'code' | 'closed' | 'wait' | 'reload'
export class FleetError extends Error { constructor(readonly problem: Problem) { super(problem) } }

const KEY = 'skyctl.fleet'

export function loadPeers(): Peer[] {
  try {
    const v = JSON.parse(window.localStorage.getItem(KEY) ?? '[]') as unknown
    return Array.isArray(v) ? v.filter((p): p is Peer => !!p && typeof p.box_id === 'string' && typeof p.origin === 'string' && typeof p.token === 'string') : []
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
    return await fetch(origin + path, { ...init, signal: ctl.signal, credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store' })
  } catch {
    throw new FleetError(blocked.has(origin) ? 'reload' : 'offline')
  } finally {
    window.clearTimeout(timer)
  }
}

export async function hello(origin: string): Promise<{ box_id: string; name: string; auth: string }> {
  const r = await call(origin, '/api/hello')
  if (!r.ok) throw new FleetError('offline')
  return r.json()
}

/** The 6 digits shown by the other box (Settings, Security, Add a device) give a key for this page. */
export async function pair(origin: string, code: string, label: string): Promise<{ token: string; box_id: string }> {
  const r = await call(origin, '/api/auth/pair', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code, label, token: true }) })
  if (r.ok) return r.json()
  // 403 or an unreadable preflight: the other box has the fleet off; 409: it has no password yet; 429: too many tries
  throw new FleetError(r.status === 429 ? 'wait' : r.status === 409 || r.status === 403 ? 'closed' : 'code')
}

// which box answers at an address was checked once (an honest-mistake guard, not proof): the key goes only to the box it was made by
const checked = new Map<string, string>()
export const forgetChecked = (origin: string): void => { checked.delete(origin) }

async function keyed(peer: Peer, path: string, method = 'GET'): Promise<Response> {
  if (checked.get(peer.origin) !== peer.box_id) {
    const h = await hello(peer.origin)
    if (h.box_id !== peer.box_id) throw new FleetError('wrong_box')
    checked.set(peer.origin, peer.box_id)
  }
  let r: Response
  try {
    r = await call(peer.origin, path, { method, headers: { authorization: `Bearer ${peer.token}` } })
  } catch (e) {
    checked.delete(peer.origin)
    // the box answers `hello` but not the call with the key: the key is gone (the preflight of a revoked key's page is refused)
    if ((e as FleetError).problem === 'offline' && (await hello(peer.origin).then((h) => h.box_id === peer.box_id, () => false))) throw new FleetError('key')
    throw e
  }
  if (r.status === 401 || r.status === 403) throw new FleetError('key')
  if (!r.ok) throw new FleetError('offline')
  return r
}

export const glanceOf = async (peer: Peer): Promise<Glance> => (await keyed(peer, '/api/glance')).json()
export const pictureOf = async (peer: Peer): Promise<Blob> => (await keyed(peer, '/snapshot.jpg')).blob()
export const endKey = async (peer: Peer): Promise<void> => { await keyed(peer, '/api/fleet/key', 'DELETE') }

export const homeGlance = (): Promise<Glance> => api<Glance>('GET', '/glance')
export async function homePicture(): Promise<Blob> {
  const r = await fetch('/snapshot.jpg', { cache: 'no-store' })
  if (!r.ok) throw new FleetError('offline')
  return r.blob()
}
export const homePeers = async (): Promise<string[]> => (await api<{ peers: string[] }>('GET', '/fleet/peers')).peers
export const addHomePeer = async (origin: string): Promise<string[]> => (await api<{ peers: string[] }>('POST', '/fleet/peers', { origin })).peers
export const dropHomePeer = (origin: string): Promise<unknown> => api('DELETE', '/fleet/peers', { origin })
export const nearby = (): Promise<{ available: boolean; boxes: { box_id: string; name: string; origin: string }[] }> => api('GET', '/boxes/nearby')
