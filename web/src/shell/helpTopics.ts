// The help of the current panel (the "?" in the header): one topic per panel, a short text by key and the manual page it belongs to. The shell names no panel: an app registers its topics.
// A topic is found from where the person last touched the screen (`match`, a selector, or the panel's own `data-panel`), so "the current panel" is the one they were working in.
import { useSyncExternalStore } from 'react'

export interface HelpTopic {
  id: string
  /** key of the heading */
  title: string
  /** key of the short text (what it is for, what its main control does, what to do when it is greyed) */
  key: string
  /** the manual page, `page` or `page#anchor`, under docs/guide */
  manual: string
  /** a selector that tells a touch is inside it (a panel is found by its `data-panel`, so it needs none) */
  match?: string
}

/** Where the manual is (the same place the other "read more" links go). */
export const MANUAL_BASE = 'https://github.com/skyctl-space/skyctl/blob/main/docs/guide/'
export const manualUrl = (page: string): string => `${MANUAL_BASE}${page.replace(/(\.md)?(#|$)/, '.md$2')}`

const topics = new Map<string, HelpTopic>()
const listeners = new Set<() => void>()
let version = 0
export function registerHelp(tp: HelpTopic): void { topics.set(tp.id, tp); version++; listeners.forEach((f) => f()) }
export const helpTopic = (id: string | null | undefined): HelpTopic | null => (id ? topics.get(id) ?? null : null)
export const helpTopics = (): HelpTopic[] => [...topics.values()]
export const useHelpTopics = (): number => useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => version)

/** The topic a touch landed in, or null. */
function topicAt(el: Element | null): string | null {
  if (!el) return null
  for (const tp of topics.values()) if (tp.match && el.closest(tp.match)) return tp.id
  return el.closest('[data-panel]')?.getAttribute('data-panel') ?? null
}

let last: string | null = null
export const lastTouchedTopic = (): string | null => last
let started = false
/** Follows the last panel the person touched (a tap or the keyboard focus). The "?" itself is in no panel, so pressing it leaves the answer alone. */
export function trackHelpTopic(): void {
  if (started || typeof document === 'undefined') return
  started = true
  const see = (e: Event) => { const id = topicAt(e.target instanceof Element ? e.target : null); if (id) last = id }
  document.addEventListener('pointerdown', see, true)
  document.addEventListener('focusin', see, true)
}
