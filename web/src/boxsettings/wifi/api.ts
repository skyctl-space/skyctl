import type { PhoneBlockedInfo } from '../../platform'
import { tr } from '../../i18n'

/** `GET /api/wifi` and `POST /api/wifi/<what>` (ADR 0081): the box's Wi-Fi, asked of the root helper. Admin only; no answer ever carries a network's password. */
export type WifiMode = 'client' | 'hotspot' | 'both' | 'off'
export type StartRule = 'manual' | 'boot' | 'no_known'

export interface WifiTrial { id: string; seconds_left: number; summary?: string }
export interface WifiHotspotRun { on?: boolean; rescue: boolean; seconds_left: number | null }
export interface WifiConfig {
  mode: WifiMode
  lock_24?: boolean
  client?: { ssid: string; autoconnect?: boolean } | null
  hotspot?: { ssid: string; band?: string; start_rule?: StartRule } | null
  rescue?: boolean
  confirm_minutes?: number
}
export interface WifiInfo {
  available: boolean
  reason?: { key: string; text: string }
  backend?: string
  recording?: boolean
  radio?: { iface: string; builtin?: boolean } | null
  other_radios?: { iface: string }[]
  dual?: { available: boolean; why_not?: string | null } | null
  country?: string | null
  client_channel?: number | null
  config?: WifiConfig
  trial?: WifiTrial | null
  hotspot?: WifiHotspotRun | null
  hotspot_waiting?: import('../../api').HotspotWaiting | null
  last?: { kind: string; by: string } | null
  /** Why the box did not join its network at this start (the helper's words), while it still is not joined. */
  client_join?: { reason: 'password' | 'not_found' | 'no_dhcp' | 'never_tried' | 'other' } | null
}
export interface ScanNet { ssid: string; signal: number; security: string; channel: number; freq: string }
/**
 * One row per network name: a mesh (or one router on two bands) answers the scan once per access point, with the same name. The row keeps the STRONGEST
 * signal, lists the distinct security modes of its entries (an open entry is dropped when a secured one exists), counts the access points, and the rows
 * go strongest first. A hidden network (an empty name) is not listed.
 */
export interface ScanRow { ssid: string; signal: number; security: string; aps: number }
export function oneRowPerNetwork(nets: ScanNet[]): ScanRow[] {
  const by = new Map<string, ScanRow>()
  for (const n of nets) {
    if (!n.ssid) continue
    const sec = n.security ?? ''
    const r = by.get(n.ssid)
    if (!r) { by.set(n.ssid, { ssid: n.ssid, signal: n.signal, security: sec, aps: 1 }); continue }
    r.aps += 1
    r.signal = Math.max(r.signal, n.signal)
    if (sec && !r.security.split(' / ').includes(sec)) r.security = r.security ? `${r.security} / ${sec}` : sec
  }
  return [...by.values()].sort((a, b) => b.signal - a.signal || a.ssid.localeCompare(b.ssid))
}
export interface FindMe { kind: 'network' | 'hotspot'; ssid: string; address: string | null }

/** What the page sends to `plan` and `apply` (the helper's closed schema: unknown keys are refused). */
export interface WifiPlan {
  mode: WifiMode
  lock_24: boolean
  network?: { ssid: string; password?: string; address?: { address: string; gateway: string; dns: string[] }; autoconnect: boolean }
  hotspot?: { ssid: string; password?: string; start_rule: StartRule }
  confirm_minutes: number
  hotspot_minutes?: number
  rescue?: boolean
}

export interface WifiResult { ok: boolean; status: number; message?: string; data: Record<string, unknown> }

const requestKey = (): string => {
  const b = new Uint8Array(16)
  crypto.getRandomValues(b)
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('')
}

/** The status code (401 or 403: not an Admin) and the body when there is one. */
export async function getWifi(): Promise<{ status: number; info: WifiInfo | null }> {
  const r = await fetch('/api/wifi', { credentials: 'same-origin', headers: { accept: 'application/json' } })
  if (!r.ok) return { status: r.status, info: null }
  const j = (await r.json().catch(() => null)) as WifiInfo | null
  return { status: r.status, info: j && typeof j === 'object' && typeof j.available === 'boolean' ? j : null }
}

/** One `POST /api/wifi/<what>`. Never throws: the box's answer, or no answer, comes back in the result. */
export async function wifiPost(what: string, body?: unknown): Promise<WifiResult> {
  const ctl = new AbortController()
  const timer = window.setTimeout(() => ctl.abort(), 90_000)
  try {
    const r = await fetch(`/api/wifi/${what}`, { method: 'POST', credentials: 'same-origin', headers: { 'content-type': 'application/json', 'Idempotency-Key': requestKey() }, body: JSON.stringify(body ?? {}), signal: ctl.signal })
    const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
    if (r.ok) return { ok: true, status: r.status, data: j }
    return { ok: false, status: r.status, message: tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText), data: j }
  } catch {
    return { ok: false, status: 0, data: {} }
  } finally {
    window.clearTimeout(timer)
  }
}

/** `GET /api/network` (Admin only): the box's network interfaces, routes and DNS servers. No MAC address, no key; documentation addresses in the simulator. */
export type NetKind = 'ethernet' | 'wifi' | 'hotspot' | 'usb_gadget' | 'bridge' | 'virtual' | 'other'
export interface NetAddress { family: string; address: string; prefix: number; scope?: string }
export interface NetWifi { phy?: string; mode?: string; role?: string; connected?: boolean; ssid?: string | null; frequency_mhz?: number | null; channel?: number | null; band?: string | null; signal_dbm?: number | null; rx_mbps?: number | null; tx_mbps?: number | null }
export interface NetInterface { name: string; kind: NetKind; up: boolean; state?: string; carrier?: boolean | null; speed_mbps?: number | null; mtu?: number | null; addressing?: string | null; addresses: NetAddress[]; wifi?: NetWifi; /** Windows only: how Windows marks this network */ category?: 'public' | 'private' | 'domain' | null }
export interface NetRoute { family: string; destination: string; gateway: string | null; interface: string; metric?: number | null; source?: string | null }
export interface NetworkInfo {
  available: boolean
  backend?: string
  reason?: { key: string; text: string }
  interfaces?: NetInterface[]
  default_route?: NetRoute | null
  default_route_v6?: NetRoute | null
  routes?: NetRoute[]
  dns?: string[]
  /** Windows only: what to type on a phone or tablet, and why it would not get in */
  phone_urls?: string[]
  phone_blocked?: PhoneBlockedInfo | null
}

/** `null` when the box did not answer or is not an Admin's to read (the page keeps what it showed). */
export async function getNetwork(): Promise<NetworkInfo | null> {
  try {
    const r = await fetch('/api/network', { credentials: 'same-origin', headers: { accept: 'application/json' } })
    if (!r.ok) return null
    const j = (await r.json().catch(() => null)) as NetworkInfo | null
    return j && typeof j === 'object' && typeof j.available === 'boolean' ? j : null
  } catch { return null }
}
