import { useSyncExternalStore } from 'react'
import { inPhoneApp } from './platform'

/**
 * The size of the interface (docs/project/proposal-interface-size.md): one setting of THIS DEVICE (a gloved phone and a laptop look at the same box), kept in
 * `localStorage` so that it is known before the first paint (the device store is IndexedDB, read after it). `data-size` on <html> carries the size the choice
 * comes to; `size.css` holds what each size changes. Gloves is the size the solar screen always had (and deep sky's `gloves` density).
 */
export type Size = 'gloves' | 'standard' | 'compact'
export type SizeChoice = 'auto' | Size

export const SIZE_KEY = 'rf-ui-size'
export const SIZE_CHOICES: SizeChoice[] = ['auto', 'gloves', 'standard', 'compact']
const EVENT = 'skyctl-ui-size'

export function readSizeChoice(): SizeChoice {
  try {
    const v = localStorage.getItem(SIZE_KEY)
    return v === 'gloves' || v === 'standard' || v === 'compact' ? v : 'auto'
  } catch { return 'auto' }
}

/** Automatic: Standard on a touch screen (a phone, an iPad, a touch laptop, the phone apps), Compact with a mouse and in the desktop app. Gloves is never picked by itself. */
export function autoSize(): Size {
  if (inPhoneApp()) return 'standard'
  if ('__TAURI_INTERNALS__' in window || '__TAURI__' in window) return 'compact'
  return window.matchMedia('(any-pointer: coarse)').matches ? 'standard' : 'compact'
}
export const resolveSize = (c: SizeChoice): Size => (c === 'auto' ? autoSize() : c)

/** Puts the size on <html>. Called before the first paint and whenever the choice changes. */
export function applySize(choice: SizeChoice = readSizeChoice()): Size {
  const s = resolveSize(choice)
  document.documentElement.dataset.size = s
  return s
}

export function setSizeChoice(c: SizeChoice): void {
  try { if (c === 'auto') localStorage.removeItem(SIZE_KEY); else localStorage.setItem(SIZE_KEY, c) } catch { /* private mode: lasts the page */ memory = c }
  applySize(c)
  window.dispatchEvent(new Event(EVENT))
}
let memory: SizeChoice | null = null

const subscribe = (f: () => void) => { window.addEventListener(EVENT, f); window.addEventListener('storage', f); return () => { window.removeEventListener(EVENT, f); window.removeEventListener('storage', f) } }
export function useSizeChoice(): [SizeChoice, (c: SizeChoice) => void] {
  const c = useSyncExternalStore(subscribe, () => memory ?? readSizeChoice())
  return [c, setSizeChoice]
}
/** The size now in force. */
export function useSize(): Size {
  const [c] = useSizeChoice()
  return resolveSize(c)
}
