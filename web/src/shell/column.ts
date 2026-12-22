import { useSyncExternalStore } from 'react'
import type { PlaceId } from './types'

/**
 * The workspace's column beside the main area: `auto` follows the width rule (hidden when the main panel could not dock its rail, ADR 0084), `open` and `shut` are the
 * person's choice with the *Column* button. Kept for this visit only, per workspace: the next visit starts from the width again.
 */
export type ColumnChoice = 'auto' | 'open' | 'shut'
const choice: Partial<Record<PlaceId, ColumnChoice>> = {}
const subs = new Set<() => void>()
export const setColumn = (place: PlaceId, v: ColumnChoice) => { choice[place] = v; subs.forEach((f) => f()) }
export const useColumnChoice = (place: PlaceId): ColumnChoice => useSyncExternalStore((f) => { subs.add(f); return () => { subs.delete(f) } }, () => choice[place] ?? 'auto')
