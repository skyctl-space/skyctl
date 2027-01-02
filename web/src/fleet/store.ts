// What the page knows of every box, polled while somebody looks at it (ADR 0093). The home box is asked like any other, only without a key.
// A box that does not answer is retried after 1, 2, 5, 15, 30 and 60 s, then every 60 s (issue 480). The home box and a box with "keep trying" on go on
// until the person presses Stop retrying; any other box is tried those six times and then left alone until the person presses Reconnect.
import { useEffect, useSyncExternalStore } from 'react'
import { FleetError, HomePeer, Peer, Problem, endKey, dropHomePeer, forgetChecked, glanceOf, Glance, homePeers, boxClient, loadPeers, storePeers } from './client'

export interface Box {
  /** null: the box that serves this page */
  peer: Peer | null
  glance: Glance | null
  problem: Problem | null
  /** when the last answer came, this browser's clock (ms) */
  seen: number | null
  /** how long the last glance took to come back (ms): the link, as this page sees it */
  rtt: number | null
  rms: number[]
  picture: string | null
  /** when the next try is (this browser's clock, ms); null when the box answers or nothing more is tried */
  retryAt: number | null
  /** nothing more is tried until the person presses Reconnect */
  stopped: boolean
}

const EVERY_MS = 5000
const PICTURE_EVERY_MS = 15_000
/** The pause, in seconds, after the first, second, ... failed try; the last one repeats. */
export const RETRY_STEPS_S = [1, 2, 5, 15, 30, 60]
export const retryAfterMs = (fails: number): number => RETRY_STEPS_S[Math.min(Math.max(fails, 1), RETRY_STEPS_S.length) - 1] * 1000
// a box that is not kept (see Peer.keep) is tried once through the steps
const GIVE_UP_AFTER = RETRY_STEPS_S.length

interface Poll { fails: number; next: number; busy: boolean; pictureAt: number; stopped?: boolean }
let peers = loadPeers()
let boxes: Box[] = []
// what the home box remembers: a box in it that this browser has no key for is drawn as "pair this browser" (an empty token)
let remembered: HomePeer[] = []
const polls = new Map<string, Poll>()
const listeners = new Set<() => void>()
let watchers = 0
let pictures = 0
let timer: number | undefined

const idOf = (p: Peer | null) => p?.box_id ?? ''
const blank = (peer: Peer | null): Box => ({ peer, glance: null, problem: null, seen: null, rtt: null, rms: [], picture: null, retryAt: null, stopped: false })
function rebuild() {
  const by = new Map(boxes.map((b) => [idOf(b.peer), b]))
  const unpaired: Peer[] = remembered.filter((r) => r.box_id && !peers.some((p) => p.box_id === r.box_id)).map((r) => ({ box_id: r.box_id, name: r.name, origin: r.origin, token: '', rights: 'watch', scope_id: r.scope_id }))
  boxes = [null, ...peers, ...unpaired].map((p) => {
    const box = { ...(by.get(idOf(p)) ?? blank(p)), peer: p }
    return p && !p.token ? { ...box, glance: null, picture: null, problem: 'unpaired' as const } : box
  })
  listeners.forEach((f) => f())
}
rebuild()

const readRemembered = () => { void homePeers().then((list) => { remembered = list; rebuild() }, () => { /* the next look asks again */ }) }

function put(id: string, change: (b: Box) => Partial<Box>) {
  boxes = boxes.map((b) => (idOf(b.peer) === id ? { ...b, ...change(b) } : b))
  listeners.forEach((f) => f())
}

async function ask(b: Box) {
  const id = idOf(b.peer)
  const p = polls.get(id) ?? { fails: 0, next: 0, busy: false, pictureAt: 0 }
  polls.set(id, p)
  const now = Date.now()
  if (p.busy || p.stopped || now < p.next || (b.peer && !b.peer.token)) return
  p.busy = true
  try {
    const asked = performance.now()
    const glance = await glanceOf(b.peer)
    const rtt = Math.max(1, Math.round(performance.now() - asked))
    // a box that joined another scope since it was paired says so here
    if (b.peer && glance.scope && b.peer.scope_id !== glance.scope.id) {
      peers = peers.map((q) => (q.box_id === b.peer?.box_id ? { ...q, scope_id: glance.scope.id } : q))
      storePeers(peers)
    }
    p.fails = 0
    p.next = now + EVERY_MS - 500
    const rms = glance.guide?.rms_arcsec ?? null
    // a drive snapshot that timed out under load is not "no drive": the last number stays
    put(id, (x) => ({ glance: glance.drive?.free == null && x.glance?.drive?.free != null ? { ...glance, drive: x.glance.drive } : glance, problem: null, retryAt: null, stopped: false, seen: Date.now(), rtt, rms: rms == null ? x.rms : [...x.rms, rms].slice(-40) }))
    if (pictures > 0 && now - p.pictureAt >= PICTURE_EVERY_MS && glance.heads[0]?.camera) {
      p.pictureAt = now
      const blob = await boxClient(b.peer).picture().catch(() => null)
      if (blob) put(id, (x) => { if (x.picture) URL.revokeObjectURL(x.picture); return { picture: URL.createObjectURL(blob) } })
    }
  } catch (e) {
    p.fails += 1
    p.next = now + retryAfterMs(p.fails)
    p.stopped = !!b.peer && !b.peer.keep && p.fails >= GIVE_UP_AFTER
    const retryAt = p.stopped ? null : p.next
    const problem = e instanceof FleetError ? e.problem : 'offline'
    // an ended key takes its last picture with it
    put(id, (x) => {
      if (problem !== 'key') return { problem, retryAt, stopped: !!p.stopped }
      if (x.picture) URL.revokeObjectURL(x.picture)
      return { problem, picture: null, retryAt, stopped: !!p.stopped }
    })
  } finally {
    p.busy = false
  }
}

const tick = () => { if (document.visibilityState === 'visible') boxes.forEach((b) => void ask(b)) }

export function reconnect(peer: Peer | null) {
  if (peer) forgetChecked(peer.origin)
  polls.delete(idOf(peer))
  tick()
}
/** The person ended the tries of this box: nothing is asked of it until Reconnect (or the keep-trying switch) says so. */
export function stopRetrying(peer: Peer | null) {
  const id = idOf(peer)
  const p = polls.get(id)
  if (!p) return
  p.stopped = true
  put(id, () => ({ retryAt: null, stopped: true }))
}

/** The keep-trying switch of an added box: on, its tries go on through the 60 s step until Stop retrying; off, they end after the six steps. */
export function setKeepTrying(peer: Peer, on: boolean) {
  peers = peers.map((p) => (p.box_id === peer.box_id ? { ...p, keep: on } : p))
  storePeers(peers)
  rebuild()
  if (on) reconnect(peers.find((p) => p.box_id === peer.box_id) ?? peer)
}
// a page that is looked at again asks every box again, except those the person told to stop
const seenAgain = () => {
  if (document.visibilityState !== 'visible') return
  polls.forEach((p, id) => { if (!p.stopped) polls.delete(id) })
  readRemembered()
  tick()
}

export function addPeer(peer: Peer) {
  peers = [...peers.filter((p) => p.box_id !== peer.box_id), peer]
  storePeers(peers)
  polls.delete(peer.box_id)
  boxes = boxes.filter((b) => idOf(b.peer) !== peer.box_id)
  rebuild()
  readRemembered()
  tick()
}

/** Forgets a box: its key is ended on it when it answers, and it leaves this box's list. False when it stays because the list is an admin's to change. */
export async function removePeer(peer: Peer): Promise<boolean> {
  if (peer.token) await endKey(peer).catch(() => { /* an absent box keeps the key until it ends unused or is revoked there */ })
  const shared = peers.some((p) => p.box_id !== peer.box_id && p.origin === peer.origin)
  const dropped = shared || (await dropHomePeer(peer.origin).then(() => true, () => false))
  if (dropped && !shared) remembered = remembered.filter((r) => r.origin !== peer.origin)
  const gone = boxes.find((b) => b.peer?.box_id === peer.box_id)?.picture
  if (gone) URL.revokeObjectURL(gone)
  peers = peers.filter((p) => p.box_id !== peer.box_id)
  storePeers(peers)
  rebuild()
  return dropped || !!peer.token
}

/** Every box, the home box first; polled while at least one component uses this. `withPictures` also fetches the last picture of each. */
const ADDRESS = /^https?:\/\/[a-z0-9.-]+(:\d{1,5})?$/

/**
 * Computers this browser has no key for, that the home computer says were added from a page at ANOTHER address of itself (`:8080`, its IP, its
 * hotspot's): the keys live per page address, so the scopes are there, not here. The address most of them were added from, and which they are.
 */
export function scopesElsewhere(list: Box[]): { address: string; ids: Set<string> } | null {
  const here = window.location.origin
  const by = new Map<string, Set<string>>()
  for (const b of list) {
    if (b.problem !== 'unpaired' || !b.peer) continue
    const from = remembered.find((r) => r.box_id === b.peer?.box_id)?.added_from ?? ''
    if (!ADDRESS.test(from) || from === here) continue
    by.set(from, (by.get(from) ?? new Set()).add(b.peer.box_id))
  }
  const best = [...by.entries()].sort((a, c) => c[1].size - a[1].size)[0]
  return best ? { address: best[0], ids: best[1] } : null
}

export function useFleet(on: boolean, withPictures = false): Box[] {
  const list = useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => boxes)
  useEffect(() => {
    if (!on) return
    if (watchers++ === 0) { readRemembered(); timer = window.setInterval(tick, 1000); document.addEventListener('visibilitychange', seenAgain) }
    if (withPictures) { pictures++; polls.forEach((p) => { p.next = 0 }) }
    tick()
    return () => {
      if (withPictures) pictures--
      if (--watchers === 0) { window.clearInterval(timer); document.removeEventListener('visibilitychange', seenAgain) }
    }
  }, [on, withPictures])
  return list
}

/** The order of every list of scopes: what needs a person first, then what runs, a silent box before an idle one. */
export function byNeed(boxes: Box[]): Box[] {
  const rank = (b: Box) => (b.problem ? 2 : b.glance?.state === 'need' ? 0 : b.glance && b.glance.state !== 'idle' ? 1 : 3)
  return [...boxes].sort((a, b) => rank(a) - rank(b))
}

/** A scope as the lists show it: the box that speaks for it (its master) and every box in it. */
export interface ScopeBoxes { id: string; box: Box; boxes: Box[] }

/** Boxes grouped by scope, in the order given. Today every box is a scope of its own; a head box is folded into its master's (ADR 0093). */
export function byScope(boxes: Box[]): ScopeBoxes[] {
  const found = new Map<string, Box[]>()
  for (const b of boxes) {
    const id = b.glance?.scope?.id || b.peer?.scope_id || b.peer?.box_id || 'home'
    found.set(id, [...(found.get(id) ?? []), b])
  }
  return [...found].map(([id, all]) => ({ id, box: all.find((b) => b.glance && b.glance.scope.role !== 'head') ?? all[0], boxes: all }))
}

/** The boxes that stand for a scope each: what the cards, the switcher and the lanes list. */
export const scopesOf = (boxes: Box[]): Box[] => byScope(boxes).map((s) => s.box)
