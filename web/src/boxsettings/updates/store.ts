import { useSyncExternalStore } from 'react'
import { getUpdates, type UpdatesInfo } from './api'

/**
 * What the page and the status bar's version button share (ADR 0098): the last `GET /api/updates`. The button asks once a minute (every few seconds while a
 * look runs), so "1.0.2 available" shows on every screen without a field in the status; the page puts what it read here too.
 */
let last: UpdatesInfo | null = null
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((f) => f())

export const lastUpdates = (): UpdatesInfo | null => last

export function rememberUpdates(info: UpdatesInfo): void {
  last = info
  emit()
}

let lost = false
let seenVersion: string | null = null

/** True while the box does not answer (it is restarting after an install). */
export const updatesLost = (): boolean => lost

export async function refreshUpdates(): Promise<UpdatesInfo | null> {
  const i = await getUpdates()
  const was = lost
  lost = !i
  if (i) {
    // the box came back as another version: load the new page (the old one belongs to the old version)
    if (seenVersion && i.version !== seenVersion && typeof window !== 'undefined') { window.location.reload(); return i }
    seenVersion = i.version
    rememberUpdates(i)
  } else if (!was) emit()
  return i
}

let timer: number | null = null
let users = 0
function tick() {
  if (!document.hidden) void refreshUpdates()
  timer = window.setTimeout(tick, last?.check.state === 'checking' || (last?.install && last.install.phase !== 'ended') ? 3000 : 60_000)
}

function subscribeWith(poll: boolean) {
  // one function for the life of the module: a new one on every render would unsubscribe and subscribe again each time, and each subscribe looks once more
  return (f: () => void) => {
    listeners.add(f)
    if (poll) {
      users++
      if (users === 1 && typeof window !== 'undefined') { void refreshUpdates(); timer = window.setTimeout(tick, 60_000) }
    }
    return () => {
      listeners.delete(f)
      if (poll) { users--; if (users === 0 && timer != null) { window.clearTimeout(timer); timer = null } }
    }
  }
}
const subscribePlain = subscribeWith(false)
const subscribePolling = subscribeWith(true)

/** The shared state, and the polling while a component uses it. */
export function useUpdates(poll = false): UpdatesInfo | null {
  return useSyncExternalStore(poll ? subscribePolling : subscribePlain, () => last)
}

/** Whether the box is not answering right now. */
export function useUpdatesLost(): boolean {
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => lost)
}
