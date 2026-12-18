import { useSyncExternalStore } from 'react'
import type { Destination, WorkspaceId } from './types'

export const WORKSPACES: WorkspaceId[] = ['plan', 'frame', 'sequence', 'monitor', 'review', 'equipment', 'logs']
export const DESTINATIONS: Destination[] = ['glance', 'live', 'run', 'alerts', 'scopes', 'more']
export type Route =
  | { at: 'workspace'; ws: WorkspaceId }
  | { at: 'fleet' }
  | { at: 'kit'; panel: string | null }

/** `#/<workspace>`, `#fleet`, `#kit[/panel/<id>]` (B.4). `#settings` and `#sky` are overlays over whatever is underneath: they keep the last route. */
export function parseRoute(hash: string): Route | null {
  if (hash === '#fleet') return { at: 'fleet' }
  const kit = /^#kit(?:\/panel\/(.+))?$/.exec(hash)
  if (kit) return { at: 'kit', panel: kit[1] ? decodeURIComponent(kit[1]) : null }
  const ws = WORKSPACES.find((w) => hash === `#/${w}`)
  return ws ? { at: 'workspace', ws } : null
}
const sub = (f: () => void) => { window.addEventListener('hashchange', f); window.addEventListener('popstate', f); return () => { window.removeEventListener('hashchange', f); window.removeEventListener('popstate', f) } }
export const useHash = () => useSyncExternalStore(sub, () => window.location.hash)
export const goTo = (hash: string) => { window.location.hash = hash }
