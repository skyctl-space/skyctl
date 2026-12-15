import { useCallback, useState, useSyncExternalStore } from 'react'
import { api, reportError } from './api'
import { t } from './i18n'

/**
 * UI preferences (slew speed, form fields, display options, ...) stored on the Pi, not in the browser:
 * they survive reboots and follow you between phone and laptop.
 *
 * `loadSettings()` runs once before the app renders (main.tsx), so components start with the saved value
 * instead of flashing the default. `useSetting` behaves like `useState` and saves changes (debounced).
 */
let cache: Record<string, unknown> = {}

let loaded = false

export async function loadSettings(): Promise<void> {
  try {
    cache = await api<Record<string, unknown>>('GET', '/ui')
    loaded = true
  } catch {
    cache = {} // server unreachable, or a password and no session yet: fall back to defaults
  }
}

// the page started signed out, so it started with the defaults (the first-run guide would ask again, the profile would be wrong): once the person is
// signed in the page is loaded again, in the same place (the address keeps its hash)
if (typeof window !== 'undefined') window.addEventListener('skyctl:signed-in', () => { if (!loaded) window.location.reload() })

const timers: Record<string, number> = {}
function save(key: string, value: unknown) {
  window.clearTimeout(timers[key])
  timers[key] = window.setTimeout(() => { api('PUT', '/ui', { key, value }).catch((e) => reportError(e, t('settings.saving_a_display_setting'))) }, 400)
}

/** Reads a saved setting outside a component (the quick Rec button reuses the Record tab's last recipe). */
export function getSetting<T>(key: string, def: T): T {
  const v = cache[key]
  return v === undefined || v === null ? def : (v as T)
}

export function useSetting<T>(key: string, def: T): [T, (v: T) => void] {
  const [value, setValue] = useState<T>(() => {
    const stored = cache[key]
    if (stored === undefined || stored === null) return def
    // objects are merged over the defaults so newly added fields get their default
    return typeof def === 'object' && def !== null && !Array.isArray(def) ? ({ ...def, ...(stored as object) } as T) : (stored as T)
  })
  const set = useCallback((v: T) => { setValue(v); cache[key] = v; save(key, v) }, [key])
  return [value, set]
}

/** A setting that several parts of the page read at once (the Record row, the sheet, the status bar): one value, and every reader hears of a change. */
const watchers = new Map<string, Set<() => void>>()
export function setSetting<T>(key: string, value: T) {
  cache[key] = value
  save(key, value)
  watchers.get(key)?.forEach((f) => f())
}
export function useSharedSetting<T>(key: string, def: T): [T, (v: T) => void] {
  const subscribe = useCallback((f: () => void) => {
    if (!watchers.has(key)) watchers.set(key, new Set())
    watchers.get(key)!.add(f)
    return () => { watchers.get(key)?.delete(f) }
  }, [key])
  const value = useSyncExternalStore(subscribe, () => (cache[key] === undefined || cache[key] === null ? def : (cache[key] as T)))
  return [value, useCallback((v: T) => setSetting(key, v), [key])]
}
