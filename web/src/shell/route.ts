import { useSyncExternalStore } from 'react'
import type { Destination, WorkspaceId } from './types'

export const WORKSPACES: WorkspaceId[] = ['plan', 'frame', 'sequence', 'monitor', 'review', 'equipment', 'logs']
export const DESTINATIONS: Destination[] = ['glance', 'live', 'run', 'alerts', 'scopes', 'more']
/** The destinations of a phone's bar: one scope has no Scopes page (a dead end on the device you carry), so it is not drawn until there are several. */
export const PHONE_DESTINATIONS: Destination[] = DESTINATIONS.filter((d) => d !== 'scopes')
export type Route =
  | { at: 'workspace'; ws: WorkspaceId }
  | { at: 'fleet' }
  | { at: 'kit'; panel: string | null }

/** `#/<workspace>`, `#fleet`, `#kit[/panel/<id>]` (B.4). `#settings` and `#sky` are overlays over whatever is underneath: they keep the last route. */
export function parseRoute(hash: string): Route | null {
  // `&home=` is the way back to another box's All scopes (ADR 0093, `fleet/home.ts`), not part of the route
  hash = hash.replace(/&home=.*$/, '')
  if (hash === '#fleet') return { at: 'fleet' }
  const kit = /^#kit(?:\/panel\/(.+))?$/.exec(hash)
  if (kit) return { at: 'kit', panel: kit[1] ? decodeURIComponent(kit[1]) : null }
  const ws = WORKSPACES.find((w) => hash === `#/${w}`)
  return ws ? { at: 'workspace', ws } : null
}
const sub = (f: () => void) => { window.addEventListener('hashchange', f); window.addEventListener('popstate', f); return () => { window.removeEventListener('hashchange', f); window.removeEventListener('popstate', f) } }
export const useHash = () => useSyncExternalStore(sub, () => window.location.hash)
export const goTo = (hash: string) => { window.location.hash = hash }
