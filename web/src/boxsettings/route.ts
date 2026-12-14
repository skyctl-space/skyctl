import { useSyncExternalStore } from 'react'

/**
 * The route of Settings is the hash: `#settings`, `#settings/<section>`, `#settings/<section>/<task>` (ADR 0056). Anything that does not start with
 * `#settings` is not ours (the first-run links `#pair=` and `#site=` are consumed elsewhere).
 *
 * History: opening pushes one entry; on a phone the step from the list to a page pushes a second; the number of entries this visit pushed is kept in
 * `history.state` (`rfSettingsDepth`), so closing can go back exactly that far (a link opened cold has none: the hash is just removed).
 */
export interface SettingsRoute { id: string | null; task: string | null }

const KEY = 'rfSettingsDepth'
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((f) => f())
let wired = false
function wire() {
  if (wired || typeof window === 'undefined') return
  wired = true
  window.addEventListener('hashchange', emit)
  window.addEventListener('popstate', emit)
}

export function parseHash(hash: string): SettingsRoute | null {
  const m = /^#settings(?:\/([^/?]+))?(?:\/([^/?]+))?/.exec(hash)
  if (!m) return null
  if (hash.length > 9 && !/^#settings(\/|$|\?)/.test(hash)) return null // `#settingsfoo` is not ours
  return { id: m[1] ? decodeURIComponent(m[1]) : null, task: m[2] ? decodeURIComponent(m[2]) : null }
}

export const hashFor = (id?: string | null, task?: string | null) => `#settings${id ? `/${encodeURIComponent(id)}` : ''}${id && task ? `/${encodeURIComponent(task)}` : ''}`

/** The route now (a hash string is the snapshot, so a component renders again when it changes). */
export function useSettingsHash(): string {
  wire()
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => window.location.hash)
}

const depth = (): number => {
  const d = (window.history.state as Record<string, unknown> | null)?.[KEY]
  return typeof d === 'number' ? d : 0
}
const withDepth = (n: number) => ({ ...((window.history.state as object | null) ?? {}), [KEY]: n })
const base = () => window.location.pathname + window.location.search

/** A phone (or a phone on its side) gets a sheet of two levels; a wider screen gets a dialog with the list at its left. */
export const isSheet = (): boolean => typeof window !== 'undefined' && window.matchMedia('(max-width: 699px), (max-height: 520px) and (max-width: 950px)').matches

/**
 * Opens Settings (at a section, at a task of it), or moves inside it. The one function every deep link calls.
 * `replace` is for a change of section on a wide screen (a list is not a history).
 */
export function openSettings(id?: string | null, task?: string | null, opts: { replace?: boolean } = {}): void {
  wire()
  const to = hashFor(id, task)
  const open = parseHash(window.location.hash) !== null
  if (to === window.location.hash) return
  if (open && !opts.replace) window.history.pushState(withDepth(depth() + 1), '', base() + to)
  else if (open) window.history.replaceState(withDepth(depth()), '', base() + to)
  else window.history.pushState(withDepth(1), '', base() + to)
  emit()
}

/** Closes Settings: back by what this visit pushed, or (a link opened cold) the hash is removed. */
export function closeSettings(): void {
  wire()
  if (parseHash(window.location.hash) === null) return
  const n = depth()
  if (n > 0) window.history.go(-n) // popstate follows and the route changes
  else { window.history.replaceState(null, '', base()); emit() }
}

/** The back arrow: one level up (a task to its section, a page to the list). Back by history when this visit came down that way, else the hash is replaced. */
export function upInSettings(id: string | null, task: string | null = null): void {
  wire()
  if (depth() > 1) window.history.back()
  else openSettings(id, task, { replace: true })
}
