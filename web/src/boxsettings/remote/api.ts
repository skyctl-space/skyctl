import { tr } from '../../i18n'

/** `GET /api/remote` (ADR 0069): what Tailscale says, the login table and the remote listener. */
export type TsState = 'not_installed' | 'needs_login' | 'needs_machine_auth' | 'stopped' | 'starting' | 'running' | 'no_state' | 'unknown'
export type IdentityRole = 'device' | 'admin'
export interface TailscaleInfo {
  state: TsState
  dns_name: string | null
  ips: string[]
  https: boolean
  cert_domains: string[]
  key_expiry: string | null
  login: string | null
  auth_url: string | null
  /** null: `tailscale serve status` could not be read (never a false "off") */
  serving: boolean | null
  funnel: boolean | null
  error?: string | null
}
export interface RemoteInfo {
  tailscale: TailscaleInfo
  identities: Record<string, IdentityRole>
  listener: { bind: string | null; bound: boolean }
  password_set: boolean
  /** Settings, Box may rename this computer (a stock host name or a conflict only); absent on an older server: assume it may */
  host_rename?: boolean
}

export type Action = 'install' | 'login' | 'serve' | 'unserve' | 'logout'
/** What an action answered: the body of a success, or the message and the commands to copy of a failure (`status` 0: no answer in time). */
export interface ActionResult { ok: boolean; status: number; message?: string; commands: string[]; data: Record<string, unknown> }

/** An install waits for the package manager: the box gives it a quarter of an hour, the page a little more. */
const LONG_MS = 16 * 60_000
const SHORT_MS = 60_000

const requestKey = (): string => {
  const b = new Uint8Array(16)
  crypto.getRandomValues(b)
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('')
}

/** `GET /api/remote`: the status code (404 or 405 when this server has no such route, 401 or 403 for a device: it exists, Admin only) and the body when there is one. */
export async function getRemote(): Promise<{ status: number; info: RemoteInfo | null }> {
  const r = await fetch('/api/remote', { credentials: 'same-origin', headers: { accept: 'application/json' } })
  if (!r.ok) return { status: r.status, info: null }
  const j = (await r.json().catch(() => null)) as RemoteInfo | null
  return { status: r.status, info: j && typeof j === 'object' && j.tailscale ? j : null }
}

/** One of the actions of `POST /api/remote/tailscale/:action`. Never throws: the box's answer, or no answer, comes back in the result. */
export async function tailscaleAction(action: Action): Promise<ActionResult> {
  const ctl = new AbortController()
  const timer = window.setTimeout(() => ctl.abort(), action === 'install' ? LONG_MS : SHORT_MS)
  try {
    const r = await fetch(`/api/remote/tailscale/${action}`, { method: 'POST', credentials: 'same-origin', headers: { 'Idempotency-Key': requestKey() }, signal: ctl.signal })
    const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
    if (r.ok) return { ok: true, status: r.status, commands: [], data: j }
    const message = tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText)
    return { ok: false, status: r.status, message, commands: Array.isArray(j.commands) ? (j.commands as unknown[]).filter((c): c is string => typeof c === 'string') : [], data: j }
  } catch {
    // the page gave up waiting or lost the network: the box may still be at work, the page reads it again
    return { ok: false, status: 0, commands: [], data: {} }
  } finally {
    window.clearTimeout(timer)
  }
}

/** `PUT /api/remote/identities`: the whole table. */
export async function putIdentities(identities: Record<string, IdentityRole>): Promise<{ ok: boolean; message?: string }> {
  const r = await fetch('/api/remote/identities', { method: 'PUT', credentials: 'same-origin', headers: { 'content-type': 'application/json', 'Idempotency-Key': requestKey() }, body: JSON.stringify({ identities }) })
  if (r.ok) return { ok: true }
  const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
  return { ok: false, message: tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText) }
}
