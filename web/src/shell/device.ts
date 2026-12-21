import { useCallback, useSyncExternalStore } from 'react'

/** Device-scope settings (rule 6): one IndexedDB per page origin, read once, kept in memory. Without IndexedDB (a private window) it lasts the page. */
const DB = 'skyctl', STORE = 'device'
const cache = new Map<string, unknown>()
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((f) => f())

// one connection for the page: a write is then queued at once, so a reload right after a change does not lose it
let db: Promise<IDBDatabase> | null = null
const open = (): Promise<IDBDatabase> => db ??= new Promise((ok, no) => {
  const r = indexedDB.open(DB, 1)
  r.onupgradeneeded = () => r.result.createObjectStore(STORE)
  r.onsuccess = () => ok(r.result)
  r.onerror = () => no(r.error)
})

export async function loadDeviceSettings(keys: string[]): Promise<void> {
  try {
    const s = (await open()).transaction(STORE).objectStore(STORE)
    await Promise.all(keys.map((k) => new Promise<void>((ok) => { const r = s.get(k); r.onsuccess = () => { if (r.result !== undefined && !cache.has(k)) cache.set(k, r.result); ok() }; r.onerror = () => ok() })))
  } catch { /* private mode: defaults */ }
  emit()
}
export function setDeviceSetting(key: string, value: unknown): void {
  cache.set(key, value); emit()
  open().then((db) => { const tx = db.transaction(STORE, 'readwrite'); tx.objectStore(STORE).put(value, key); tx.commit() }).catch(() => { /* kept in memory */ })
}
/** The stored value as it is (undefined when this device never saved one), for what must tell "never saved" from "saved the default". Call after `loadDeviceSettings`. */
export const getDeviceSetting = <T,>(key: string): T | undefined => cache.get(key) as T | undefined
export function useDeviceSetting<T>(key: string, fallback: T): [T, (v: T) => void] {
  const value = useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => (cache.get(key) as T | undefined) ?? fallback)
  const set = useCallback((v: T) => setDeviceSetting(key, v), [key])
  return [value, set]
}
