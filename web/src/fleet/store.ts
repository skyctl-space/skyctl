// What the page knows of every box, polled while somebody looks at it (ADR 0093). The home box is asked like any other, only without a key.
// A box that does not answer is retried with a growing pause and, after a few tries, left alone until the page is looked at again or the person
// presses Reconnect.
import { useEffect, useSyncExternalStore } from 'react'
import { FleetError, Peer, Problem, endKey, dropHomePeer, forgetChecked, glanceOf, Glance, homeGlance, homePicture, loadPeers, pictureOf, storePeers } from './client'

export interface Box {
  /** null: the box that serves this page */
  peer: Peer | null
  glance: Glance | null
  problem: Problem | null
  /** when the last answer came, this browser's clock (ms) */
  seen: number | null
  rms: number[]
  picture: string | null
}

const EVERY_MS = 5000
const PICTURE_EVERY_MS = 15_000
const GIVE_UP_AFTER = 6

interface Poll { fails: number; next: number; busy: boolean; pictureAt: number }
let peers = loadPeers()
let boxes: Box[] = []
const polls = new Map<string, Poll>()
const listeners = new Set<() => void>()
let watchers = 0
let pictures = 0
let timer: number | undefined

const idOf = (p: Peer | null) => p?.box_id ?? ''
const blank = (peer: Peer | null): Box => ({ peer, glance: null, problem: null, seen: null, rms: [], picture: null })
function rebuild() {
  const by = new Map(boxes.map((b) => [idOf(b.peer), b]))
  boxes = [null, ...peers].map((p) => ({ ...(by.get(idOf(p)) ?? blank(p)), peer: p }))
  listeners.forEach((f) => f())
}
rebuild()

function put(id: string, change: (b: Box) => Partial<Box>) {
  boxes = boxes.map((b) => (idOf(b.peer) === id ? { ...b, ...change(b) } : b))
  listeners.forEach((f) => f())
}

async function ask(b: Box) {
  const id = idOf(b.peer)
  const p = polls.get(id) ?? { fails: 0, next: 0, busy: false, pictureAt: 0 }
  polls.set(id, p)
  const now = Date.now()
  if (p.busy || now < p.next || (b.peer && p.fails >= GIVE_UP_AFTER)) return
  p.busy = true
  try {
    const glance = b.peer ? await glanceOf(b.peer) : await homeGlance()
    p.fails = 0
    p.next = now + EVERY_MS - 500
    const rms = glance.guide?.rms_arcsec ?? null
    put(id, (x) => ({ glance, problem: null, seen: Date.now(), rms: rms == null ? x.rms : [...x.rms, rms].slice(-40) }))
    if (pictures > 0 && now - p.pictureAt >= PICTURE_EVERY_MS && glance.camera) {
      p.pictureAt = now
      const blob = await (b.peer ? pictureOf(b.peer) : homePicture()).catch(() => null)
      if (blob) put(id, (x) => { if (x.picture) URL.revokeObjectURL(x.picture); return { picture: URL.createObjectURL(blob) } })
    }
  } catch (e) {
    p.fails += 1
    p.next = now + Math.min(60_000, EVERY_MS * 2 ** p.fails)
    put(id, () => ({ problem: e instanceof FleetError ? e.problem : 'offline' }))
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
const seenAgain = () => { if (document.visibilityState === 'visible') { polls.clear(); tick() } }

export function addPeer(peer: Peer) {
  peers = [...peers.filter((p) => p.box_id !== peer.box_id), peer]
  storePeers(peers)
  polls.delete(peer.box_id)
  rebuild()
  tick()
}

/** Forgets a box: its key is ended on it when it answers, and its address leaves this box's list. */
export async function removePeer(peer: Peer): Promise<void> {
  await endKey(peer).catch(() => { /* an absent box keeps the key until it expires or is revoked there */ })
  if (!peers.some((p) => p.box_id !== peer.box_id && p.origin === peer.origin)) await dropHomePeer(peer.origin).catch(() => { /* only an admin changes the box's list; the box is forgotten here anyway */ })
  if (boxes.length) { const gone = boxes.find((b) => b.peer?.box_id === peer.box_id)?.picture; if (gone) URL.revokeObjectURL(gone) }
  peers = peers.filter((p) => p.box_id !== peer.box_id)
  storePeers(peers)
  rebuild()
}

/** Every box, the home box first; polled while at least one component uses this. `withPictures` also fetches the last picture of each. */
export function useFleet(on: boolean, withPictures = false): Box[] {
  const list = useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => boxes)
  useEffect(() => {
    if (!on) return
    if (watchers++ === 0) { timer = window.setInterval(tick, 1000); document.addEventListener('visibilitychange', seenAgain) }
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
