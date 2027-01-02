// Managing another scope from this page (ADR 0093, Manage). With `?scope=<box_id>` in the address, and a key with Manage for that box in this
// browser, the deep-sky screens talk to THAT box. Switching scope loads the page again, so nothing read from one box can be shown, saved or sent
// as another's.
//
// It FAILS CLOSED. Every call of this page under `/api` goes one of three ways: to this box (sign-in, the fleet's own list, this browser's screen
// settings), to the managed box (only what its key may do), or nowhere: it is refused here, without a request. So a button that was forgotten
// can never move THIS box's mount while the screen shows another one.
import { useSyncExternalStore } from 'react'
import { loadPeers, type Peer } from './client'
import { t } from '../i18n'
import { proveBox } from './proof'

const PARAM = 'scope'

const asked = typeof window === 'undefined' ? null : new URLSearchParams(window.location.search).get(PARAM)

/** The box this page is managing, or null: this box. */
export const managed: Peer | null = asked ? loadPeers().find((p) => p.box_id === asked && p.rights === 'manage' && !!p.token) ?? null : null

/** Panels that act by hand or show this box's own camera and files: not drawn while another box is managed (the server refuses them anyway). */
export const HOME_ONLY_PANELS = ['ds.live_view', 'ds.mount', 'ds.rotator', 'ds.last_solve', 'ds.review_files']

/** The address of this page on the same screen, for a box (null: this box). */
export function scopeHref(boxId: string | null, hash: string = window.location.hash): string {
  return `${window.location.pathname}${boxId ? `?${PARAM}=${encodeURIComponent(boxId)}` : ''}${hash}`
}

/** What stays this box's while another is managed: who is signed in here, the list of boxes, and this screen's own settings. */
const HOME: RegExp[] = [/^\/api\/auth\//, /^\/api\/fleet\//, /^\/api\/boxes\/nearby$/, /^\/api\/glance$/, /^\/api\/hello$/, /^\/api\/ui$/]

/** What a Manage key may call, as the server lists it (`api-routes.json`, `"remote"`). The server is the judge; this only routes. */
const PEER: [string, RegExp][] = [
  ['GET|POST', /^\/api\/plans$/], ['GET|PUT|DELETE', /^\/api\/plans\/[^/]+$/], ['POST', /^\/api\/plans\/[^/]+\/targets$/],
  ['GET', /^\/api\/plans\/[^/]+\/(check|progress|export)$/], ['POST', /^\/api\/plans\/import$/],
  ['GET', /^\/api\/horizon$/],
  ['GET', /^\/api\/sky\/(objects(\/[^/]+)?|visibility|setup|framing|month|night|tonight|lists(\/[^/]+)?)$/],
  ['POST', /^\/api\/run$/], ['POST', /^\/api\/run\/[^/]+\/(resume|wait|pause|skip|end|edit|undo|frames\/keep)$/],
  ['GET', /^\/api\/run\/[^/]+\/frames(\/[^/]+\/thumb\.jpg)?$/], ['POST', /^\/api\/mount\/stop$/], ['POST', /^\/api\/night\/plan\/stop$/], ['GET', /^\/snapshot\.jpg$/],
]

export type Way = 'home' | 'peer' | 'refused'

/** Which way a same-origin path goes while another box is managed. */
export function wayOf(method: string, path: string): Way {
  // the app's own files and the sky's packs are this box's
  if (!path.startsWith('/api/') && path !== '/snapshot.jpg' && path !== '/guide.jpg' && path !== '/stream.mjpg' && !path.startsWith('/files/')) return 'home'
  if (HOME.some((r) => r.test(path))) return 'home'
  return PEER.some(([m, r]) => m.split('|').includes(method) && r.test(path)) ? 'peer' : 'refused'
}

const refusal = (text: string): Response => new Response(JSON.stringify({ error: text, key: 'refused' }), { status: 403, headers: { 'content-type': 'application/json' } })

/** This box's own `fetch`, also while another is managed. */
export const homeFetch: typeof fetch = typeof window === 'undefined' ? fetch : window.fetch.bind(window)

// which box answers at the address is checked before the key is sent: it must be the box, and it must prove that it holds the key (an HMAC of a
// fresh challenge, ADR 0093 addendum of 2026-12-31). Nothing is sent to one that does not.
let right: Promise<boolean> | null = null
const isItsBox = (p: Peer): Promise<boolean> => {
  right ??= homeFetch(`${p.origin}/api/hello`, { credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store' })
    .then((r) => r.json()).then((h: { box_id?: string }) => h.box_id === p.box_id)
  return right.then((ok) => { if (!ok) right = null; return ok }, (e) => { right = null; throw e })
}
const askProof = (p: Peer) => proveBox(p, (path) => homeFetch(p.origin + path, { credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store' }))

// The managed box stopped taking this page's key: it was ended there (`key`), or the box has the fleet switched off (`off`). A refused key gets no
// answer a page can read (CORS), so it is told from a box that does not answer at all by asking `hello`, which needs no key.
export type KeyProblem = 'key' | 'off' | null
let keyProblem: KeyProblem = null
const keyListeners = new Set<() => void>()
function setKeyProblem(v: KeyProblem) {
  if (v === keyProblem) return
  keyProblem = v
  keyListeners.forEach((f) => f())
}
export const useKeyProblem = (): KeyProblem => useSyncExternalStore((f) => { keyListeners.add(f); return () => { keyListeners.delete(f) } }, () => keyProblem)

/** The sentence for it, naming the box; null while the key works. */
export function keyProblemText(problem: KeyProblem): string | null {
  return problem && managed ? t(problem === 'off' ? 'fleet.key_off' : 'fleet.key_ended', { name: managed.name }) : null
}

const peerCall = (p: Peer, path: string, init: RequestInit): Promise<Response> => {
  const headers = new Headers(init.headers)
  headers.set('authorization', `Bearer ${p.token}`)
  return homeFetch(p.origin + path, { ...init, headers, credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store' })
}

async function lookAtKey(p: Peer): Promise<void> {
  try {
    const h = (await (await homeFetch(`${p.origin}/api/hello`, { credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer', cache: 'no-store' })).json()) as { box_id?: string; fleet?: boolean }
    if (h.box_id !== p.box_id || (await askProof(p)) !== 'ok') return
    const ok = await peerCall(p, '/api/glance', {}).then((r) => r.status !== 401 && r.status !== 403, () => false)
    setKeyProblem(ok ? null : h.fleet ? 'key' : 'off')
  } catch { /* the box does not answer: the link is lost, which the page says already */ }
}

async function toPeer(p: Peer, path: string, init: RequestInit): Promise<Response> {
  if (!(await isItsBox(p))) return refusal(t('fleet.problem_wrong_box', { name: p.name }))
  const proof = await askProof(p)
  if (proof !== 'ok') return refusal(t(proof === 'wrong' ? 'fleet.problem_wrong_box' : proof === 'no_key' ? 'fleet.problem_key' : 'fleet.key_off', { name: p.name }))
  let r: Response
  try {
    r = await peerCall(p, path, init)
  } catch (e) {
    await lookAtKey(p)
    const why = keyProblemText(keyProblem)
    if (why) return refusal(why)
    throw e
  }
  if (r.ok) setKeyProblem(null)
  // the other box's "who are you" must not open this box's sign-in sheet
  if (r.status !== 401) return r
  await lookAtKey(p)
  return refusal(keyProblemText(keyProblem) ?? t('fleet.problem_key', { name: p.name }))
}

/** Set when an address that named another box was sent back to this one, so that the page says so (it never switches without a word). */
export const DROPPED = 'skyctl.fleet.dropped'

if (asked && !managed) {
  // no such key in this browser: the address goes back to this box, rather than showing this box under another's name
  window.sessionStorage.setItem(DROPPED, '1')
  window.location.replace(scopeHref(null))
} else if (managed) {
  const peer = managed
  window.fetch = (input: RequestInfo | URL, init: RequestInit = {}) => {
    const request = typeof input === 'string' || input instanceof URL ? null : input
    const url = new URL(request ? request.url : String(input), window.location.href)
    if (url.origin !== window.location.origin) return homeFetch(input, init)
    const method = (init.method ?? request?.method ?? 'GET').toUpperCase()
    const way = wayOf(method, url.pathname)
    if (way === 'home') return homeFetch(input, init)
    if (way === 'refused') return Promise.resolve(refusal(t('fleet.own_page', { name: peer.name })))
    return toPeer(peer, url.pathname + url.search, { ...init, method })
  }
}

/** The address of the managed box's status socket, with a ticket of its own (a socket takes no header). */
export async function peerSocketUrl(p: Peer): Promise<string> {
  const r = await toPeer(p, '/api/auth/ws-ticket', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' })
  if (!r.ok) throw new Error('no ticket')
  const { ticket } = (await r.json()) as { ticket: string }
  return `${p.origin.replace(/^http/, 'ws')}/api/ws?ticket=${encodeURIComponent(ticket)}`
}
