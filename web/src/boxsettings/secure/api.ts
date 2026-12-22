import { api } from '../../api'

/** `GET /api/secure-address` (ADR 0085, Admin only): never a key, a token or a challenge. */
export type SecureState = 'off' | 'registering' | 'waiting_for_clock' | 'ordering' | 'issued' | 'renewing' | 'error' | 'rate_limited'
export interface SecureInfo {
  available: boolean
  enabled: boolean
  production: boolean
  state: SecureState
  name: string | null
  expires: string | null
  renew_before_days: number | null
  https: { listening: boolean; port: number | null }
  last_error: { key: string; text: string } | null
  /** While `state` is `rate_limited`: when the box tries again by itself (RFC 3339). */
  retry_at?: string | null
}

export const getSecure = (): Promise<SecureInfo> => api<SecureInfo>('GET', '/secure-address')
export const putSecure = (body: { enabled?: boolean; production?: boolean }): Promise<SecureInfo> => api<SecureInfo>('PUT', '/secure-address', body)
export const issueSecure = (): Promise<SecureInfo> => api<SecureInfo>('POST', '/secure-address/issue')
export const forgetSecure = (): Promise<SecureInfo> => api<SecureInfo>('POST', '/secure-address/forget')

/** The address to open: `https://<name>`, with the port unless it is 443. Null while the box does not serve it. */
export function secureAddress(i: { name: string | null; https?: { listening: boolean; port: number | null } | null; https_port?: number | null }): string | null {
  const port = i.https?.port ?? i.https_port ?? null
  if (!i.name || port == null) return null
  return `https://${i.name}${port === 443 ? '' : `:${port}`}`
}

/** Safari and every browser on an iPhone or iPad (an iPad may say it is a Mac: it has a touch screen). */
export function isIos(): boolean {
  const ua = navigator.userAgent
  return /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)
}

export type Reach = 'checking' | 'ok' | 'no'

/**
 * Can THIS device open the secure address? The plain http page asks `https://<name>[:port]/api/hello` (it answers any origin and holds no secret; the
 * policy of the page names only this box's own secure address, by name, while it has one). A failure says nothing about why (a router that blocks the name, a certificate, no network): the page lists the usual causes.
 */
export async function checkReach(address: string, signal?: AbortSignal): Promise<Reach> {
  const ctl = new AbortController()
  const timer = window.setTimeout(() => ctl.abort(), 7000)
  signal?.addEventListener('abort', () => ctl.abort())
  try {
    const r = await fetch(`${address}/api/hello`, { signal: ctl.signal, cache: 'no-store', credentials: 'omit' })
    return r.ok ? 'ok' : 'no'
  } catch {
    return 'no'
  } finally {
    window.clearTimeout(timer)
  }
}
