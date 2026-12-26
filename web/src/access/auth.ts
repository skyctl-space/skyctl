import { useSyncExternalStore } from 'react'

/**
 * Who is using this page: the one place that knows (docs/reference/api.md, ADRs 0064 to 0066).
 *
 * Two roles. `admin` signs in with the password (and is everyone while the box has no password); `device` is a paired phone or a token: it
 * does everything except change security. A request the box refuses with 401 opens the sign-in sheet over the page and leaves the page where it
 * is; a 403 says what is needed (`api.ts`). Nothing here reads a secret out of the page's address after the pairing page took it.
 */
export type Role = 'admin' | 'device'
export interface Hello { box_id: string; name: string; version?: string; auth: 'open' | 'password'; /** only said by the Windows and macOS apps */ platform?: string }
export interface Me { role: Role; kind: 'session' | 'token' | 'basic' | 'open' | 'local-read'; label: string }

export interface AuthState {
  /** the first answer of /api/hello and /api/auth/me has arrived */
  loaded: boolean
  hello: Hello | null
  /** null: a password is set and this page has no session (signed out) */
  me: Me | null
  /** the sign-in sheet is open; `why` says what opened it */
  sheet: null | { why: 'needed' | 'forgot' | 'code' | 'reset' }
  /** the pairing page is open (a QR code was scanned): the sign-in sheet waits behind it */
  claiming: boolean
  /** the box says it is locked (status.access.locked, or a sign-in answered 503 / error.access.locked) */
  boxLocked: boolean
}

let state: AuthState = { loaded: false, hello: null, me: null, sheet: null, claiming: false, boxLocked: false }
const listeners = new Set<() => void>()
const set = (next: Partial<AuthState>) => { state = { ...state, ...next }; listeners.forEach((l) => l()) }
export const authState = (): AuthState => state

export function useAuth(): AuthState & { role: Role | null; open: boolean; hasPassword: boolean } {
  const s = useSyncExternalStore((l) => { listeners.add(l); return () => { listeners.delete(l) } }, () => state)
  return { ...s, role: s.me?.role ?? (s.hello?.auth === 'open' ? 'admin' : null), open: s.hello?.auth === 'open', hasPassword: s.hello?.auth === 'password' }
}

/** The result of one call to the auth routes: the status, the body and the wait the box asked for (a 429). */
export interface AuthReply<T = Record<string, unknown>> { ok: boolean; status: number; data: T; retryAfterS: number | null; error?: string; key?: string; params?: Record<string, string | number> }

/** A call that never opens the sign-in sheet by itself (sign-in, pairing and the reset are what the sheet is made of). */
export async function authCall<T = Record<string, unknown>>(method: 'GET' | 'POST' | 'PUT' | 'DELETE', path: string, body?: unknown): Promise<AuthReply<T>> {
  const ctl = new AbortController()
  const timer = window.setTimeout(() => ctl.abort(), 20_000)
  try {
    const headers: Record<string, string> = {}
    if (body !== undefined) headers['content-type'] = 'application/json'
    const r = await fetch('/api' + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body), signal: ctl.signal, credentials: 'same-origin' })
    const data = (await r.json().catch(() => ({}))) as Record<string, unknown>
    const header = Number(r.headers.get('retry-after'))
    const fromBody = typeof data.retry_after_s === 'number' ? data.retry_after_s : null
    return { ok: r.ok, status: r.status, data: data as T, retryAfterS: fromBody ?? (Number.isFinite(header) && header > 0 ? header : null), error: typeof data.error === 'string' ? data.error : undefined, key: typeof data.key === 'string' ? data.key : undefined, params: data.params as AuthReply['params'] }
  } finally {
    window.clearTimeout(timer)
  }
}

/** Asks the box who it is and who this page is. Called at the start, when the box's access mode changes and after a sign-in or sign-out. */
export async function refreshAuth(): Promise<void> {
  try {
    const h = await authCall<Hello>('GET', '/hello')
    if (!h.ok) return // an older box: nothing to sign in to
    const hello = h.data
    if (hello.auth === 'open') { set({ loaded: true, hello, me: { role: 'admin', kind: 'open', label: '' }, sheet: state.sheet ? null : state.sheet }); return }
    const m = await authCall<Me>('GET', '/auth/me')
    if (m.ok) set({ loaded: true, hello, me: m.data, sheet: state.sheet?.why === 'needed' ? null : state.sheet })
    else set({ loaded: true, hello, me: null, boxLocked: state.boxLocked || m.key === 'error.access.locked', sheet: state.sheet ?? { why: 'needed' } })
  } catch {
    // the box did not answer: the connection state in the header says so, and nothing here changes
  }
}

/** A request came back 401: show the sign-in sheet over the page (the page keeps its place). */
export function requestSignIn(): void {
  if (!state.sheet) set({ sheet: { why: 'needed' }, me: null })
}
export function showSheet(why: 'needed' | 'forgot' | 'code' | 'reset'): void { set({ sheet: { why } }) }
export function closeSheet(): void { set({ sheet: null }) }
export function setBoxLocked(boxLocked: boolean): void { if (state.boxLocked !== boxLocked) set({ boxLocked }) }
export function setClaiming(claiming: boolean): void { if (state.claiming !== claiming) set({ claiming }) }

export type SignInResult = { ok: true } | { ok: false; kind: 'wrong'; triesLeft: number | null } | { ok: false; kind: 'locked'; waitS: number; throttled: boolean } | { ok: false; kind: 'boxlocked' } | { ok: false; kind: 'error'; message: string }

export async function signIn(password: string, remember: boolean): Promise<SignInResult> {
  try {
    const r = await authCall<{ tries_left?: number }>('POST', '/auth/login', { password, remember, label: guessDeviceName() })
    if (r.ok) { await refreshAuth(); set({ sheet: null }); window.dispatchEvent(new Event('skyctl:signed-in')); return { ok: true } }
    if (r.status === 503 || r.key === 'error.access.locked') { set({ boxLocked: true }); return { ok: false, kind: 'boxlocked' } }
    if (r.status === 409) { await refreshAuth(); set({ sheet: null }); return { ok: true } } // the box has no password (it was removed meanwhile): nothing to sign in to
    if (r.status === 429) return { ok: false, kind: 'locked', waitS: r.retryAfterS ?? 60, throttled: r.key === 'error.access.throttled' }
    if (r.status === 401 || r.status === 403) return { ok: false, kind: 'wrong', triesLeft: typeof r.data.tries_left === 'number' ? r.data.tries_left : null }
    return { ok: false, kind: 'error', message: r.error ?? String(r.status) }
  } catch (e) {
    return { ok: false, kind: 'error', message: (e as Error).name === 'AbortError' ? 'timed out' : 'no answer' }
  }
}

export async function signOut(): Promise<void> {
  await authCall('POST', '/auth/logout')
  await refreshAuth()
}

/** A name for this phone, from the browser: what the pairing page offers and the devices list shows. */
export function guessDeviceName(): string {
  const ua = navigator.userAgent
  if (/iPhone/.test(ua)) return 'iPhone'
  if (/iPad/.test(ua)) return 'iPad'
  if (/Android/.test(ua)) return 'Android phone'
  if (/Macintosh/.test(ua)) return 'Mac'
  if (/Windows/.test(ua)) return 'Windows computer'
  if (/Linux/.test(ua)) return 'Linux computer'
  return 'Browser'
}
export const isIphone = (): boolean => /iPhone|iPad/.test(navigator.userAgent)
/** The page is on a phone or a tablet (a touch screen as the main pointer). */
export const onPhone = (): boolean => typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches

/** The page can copy to the clipboard (a secure page only: plain http://<name>.local cannot, the text is then selected for the person). */
export const canCopy = (): boolean => window.isSecureContext && !!navigator.clipboard?.writeText
export const onPlainHttp = (): boolean => window.location.protocol === 'http:'
