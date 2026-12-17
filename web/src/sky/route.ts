import { useSyncExternalStore } from 'react'

/**
 * The route of the Sky sheet is the hash: `#sky` and `#sky/<host id>` (the id URL-encoded: `dso:M 33`). One hash at a time (the plan's C3): while Settings is
 * in front of the sheet (opened from a link in it) the sheet stays where it is, and closing Settings brings the `#sky` hash back by history.
 */
const KEY = 'rfSkyDepth'
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((f) => f())
let wired = false
let held = false // the sheet is open behind Settings
const settle = () => {
  const h = window.location.hash
  if (/^#sky(\/|$)/.test(h)) held = true
  else if (!/^#settings/.test(h)) held = false
}
function wire() {
  if (wired || typeof window === 'undefined') return
  wired = true
  settle()
  const on = () => { settle(); emit() }
  window.addEventListener('hashchange', on)
  window.addEventListener('popstate', on)
}

export interface SkyRoute { open: boolean; id: string | null; behindSettings: boolean }

export function parseSkyHash(hash: string): { id: string | null } | null {
  const m = /^#sky(?:\/([^?]*))?$/.exec(hash)
  if (!m) return null
  let id: string | null = null
  if (m[1]) { try { id = decodeURIComponent(m[1]) } catch { id = null } }
  return { id }
}

const snap = () => window.location.hash
export function useSkyRoute(): SkyRoute {
  wire()
  const hash = useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, snap)
  const p = parseSkyHash(hash)
  if (p) return { open: true, id: p.id, behindSettings: false }
  return { open: held && /^#settings/.test(hash), id: null, behindSettings: true }
}

const depth = (): number => {
  const d = (window.history.state as Record<string, unknown> | null)?.[KEY]
  return typeof d === 'number' ? d : 0
}
const base = () => window.location.pathname + window.location.search
const hashFor = (id?: string | null) => (id ? `#sky/${encodeURIComponent(id)}` : '#sky')

/** Opens the sheet (one history entry), optionally on one object. */
export function openSky(id?: string | null): void {
  wire()
  if (parseSkyHash(window.location.hash)) { selectSky(id ?? null); return }
  window.history.pushState({ ...((window.history.state as object | null) ?? {}), [KEY]: 1 }, '', base() + hashFor(id))
  settle(); emit()
}

/** A choice inside the sheet replaces the hash, it never piles up history. */
export function selectSky(id: string | null): void {
  wire()
  const to = hashFor(id)
  if (to === window.location.hash) return
  window.history.replaceState({ ...((window.history.state as object | null) ?? {}), [KEY]: depth() || 1 }, '', base() + to)
  emit()
}

/** Closes the sheet: back by what this visit pushed, or (a link opened cold) the hash is removed. */
export function closeSky(): void {
  wire()
  if (!parseSkyHash(window.location.hash)) return
  if (depth() > 0) window.history.back()
  else { window.history.replaceState(null, '', base()); held = false; emit() }
}
