import { useEffect, useSyncExternalStore } from 'react'
import type { Status } from './api'
import { managed } from './fleet/managed'

/**
 * Which screen the box opens: its mode (Settings, Box; the first-run setup). The server reports `deepsky` only while it offers it, and the screen follows
 * once the setup is done and the wizard is closed. The last answer is remembered, so a deep-sky box does not paint the solar screen first.
 */
export type Entry = 'solar' | 'deepsky'
const KEY = 'skyctl-entry'
let entry: Entry = (() => { try { return localStorage.getItem(KEY) === 'deepsky' ? 'deepsky' : 'solar' } catch { return 'solar' } })()
const listeners = new Set<() => void>()
const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f) } }

// another box is managed from the deep-sky screens only
export const useEntry = () => useSyncExternalStore(subscribe, () => (managed ? 'deepsky' : entry))

export function useFollowBoxMode(status: Status | null, wizardOpen: boolean) {
  // a box still being set up is on the first screen; once set up, nothing changes under an open wizard (its last screen, or "Run setup again")
  const settingUp = (status?.setup?.step ?? 'done') !== 'done'
  const want: Entry | null = managed || !status?.box ? null : settingUp ? 'solar' : wizardOpen ? null : status.box.mode === 'deepsky' ? 'deepsky' : 'solar'
  useEffect(() => {
    if (!want || want === entry) return
    entry = want
    try { localStorage.setItem(KEY, want) } catch { /* private mode */ }
    listeners.forEach((f) => f())
  }, [want])
}
