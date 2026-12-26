import { useSyncExternalStore } from 'react'

/** The stats on the picture: shown or not, folded or open. Kept in this browser, apart for a phone-sized screen and a wide one. */
export interface StatsPref { on: boolean; open: boolean }

const PHONE = '(max-width: 699px), (max-height: 520px)'
const phoneNow = () => typeof matchMedia === 'function' && matchMedia(PHONE).matches
const key = (phone: boolean) => `skyctl.stats.${phone ? 'phone' : 'wide'}`
const listeners = new Set<() => void>()
const cache: Record<string, { raw: string | null; value: StatsPref }> = {}

function read(k: string): StatsPref {
  let raw: string | null = null
  try { raw = localStorage.getItem(k) } catch { /* no storage: the default */ }
  if (!cache[k] || cache[k].raw !== raw) {
    let saved: Partial<StatsPref> = {}
    try { saved = raw ? JSON.parse(raw) : {} } catch { /* a broken value: the default */ }
    cache[k] = { raw, value: { on: saved.on ?? true, open: saved.open ?? false } }
  }
  return cache[k].value
}

function subscribe(l: () => void) {
  listeners.add(l)
  const q = typeof matchMedia === 'function' ? matchMedia(PHONE) : null
  q?.addEventListener('change', l)
  return () => { listeners.delete(l); q?.removeEventListener('change', l) }
}

export function useStatsPref(): [StatsPref & { phone: boolean }, (p: Partial<StatsPref>) => void] {
  const phone = useSyncExternalStore(subscribe, phoneNow)
  const pref = useSyncExternalStore(subscribe, () => read(key(phone)))
  const set = (p: Partial<StatsPref>) => {
    const next = { ...read(key(phone)), ...p }
    try { localStorage.setItem(key(phone), JSON.stringify(next)) } catch { /* kept for this visit only */ }
    cache[key(phone)] = { raw: JSON.stringify(next), value: next }
    listeners.forEach((l) => l())
  }
  return [{ ...pref, phone }, set]
}
