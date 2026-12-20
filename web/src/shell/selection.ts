import { useCallback, useSyncExternalStore } from 'react'
import type { WorkspaceId } from './types'

/**
 * What is selected in a workspace (docs/project/deep-sky/sky-map.md, "Selection across panels"): one small store per workspace, so panels never import each
 * other; the one that picks writes, the ones that show read. Kept for this visit only (a selection is not a setting).
 */
const values = new Map<WorkspaceId, string | null>()
const listeners = new Set<() => void>()

export function setSelection(ws: WorkspaceId, id: string | null): void {
  if ((values.get(ws) ?? null) === id) return
  values.set(ws, id)
  listeners.forEach((f) => f())
}
export const getSelection = (ws: WorkspaceId): string | null => values.get(ws) ?? null

export function useSelection(ws: WorkspaceId): [string | null, (id: string | null) => void] {
  const id = useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => getSelection(ws))
  const set = useCallback((v: string | null) => setSelection(ws, v), [ws])
  return [id, set]
}
