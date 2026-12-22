import { useSyncExternalStore, type ComponentType } from 'react'
import type { PanelCtx, PanelSpec, PlaceId } from './types'

/** The panel registry: the only way a panel gets into the shell. A second registration with the same id replaces the first (as Settings sections do). */
const panels = new Map<string, PanelSpec>()
const toolbars = new Map<PlaceId, string[]>()
/** What an app puts at the start of a workspace's toolbar (a control with behaviour: the shell names none). */
const toolbarSlots = new Map<PlaceId, ComponentType>()
const listeners = new Set<() => void>()
let version = 0
const bump = () => { version++; listeners.forEach((f) => f()) }

export function registerPanel(p: PanelSpec): void { panels.set(p.id, p); bump() }
/** The 44 px row at the top of a workspace (C.10 item 6): the items are message keys; a placeholder toolbar has no behaviour yet. */
export function registerToolbar(workspace: PlaceId, items: string[]): void { toolbars.set(workspace, items); bump() }
export function registerToolbarSlot(workspace: PlaceId, slot: ComponentType): void { toolbarSlots.set(workspace, slot); bump() }
/** The run bar: one 48 px bar at the foot of every workspace that has a run (the app puts its own; the shell names none, and a phone has none). */
let runBar: ComponentType<{ c: PanelCtx }> | undefined
export function registerRunBar(bar: ComponentType<{ c: PanelCtx }>): void { runBar = bar; bump() }
export const runBarSlot = (): ComponentType<{ c: PanelCtx }> | undefined => runBar
export const toolbarSlotFor = (w: PlaceId): ComponentType | undefined => toolbarSlots.get(w)
/** A workspace whose right region may be hidden (*Map only*): the panel that stays as a bar at the foot, with its rescue actions (`PanelSpec.foot`). */
const mapOnly = new Map<PlaceId, string>()
export function registerMapOnly(workspace: PlaceId, footPanel: string): void { mapOnly.set(workspace, footPanel); bump() }
export const mapOnlyFoot = (w: PlaceId): string | undefined => mapOnly.get(w)
export const toolbarFor = (w: PlaceId): string[] => toolbars.get(w) ?? []
export const panelById = (id: string): PanelSpec | undefined => panels.get(id)
/** Every registered panel, built or not (`#kit` shows them all). */
export const allPanels = (): PanelSpec[] => [...panels.values()]
/** What a screen may draw: a panel that is not built is never drawn (owner's decision of 2026-12-21). */
export const builtPanels = (): PanelSpec[] => allPanels().filter((p) => !p.unbuilt)
export function panelsIn(workspace: PlaceId): PanelSpec[] {
  const at = (p: PanelSpec) => p.workspaces.find((w) => w.workspace === workspace)
  return builtPanels().filter(at).sort((a, b) => at(a)!.order - at(b)!.order)
}
export function useRegistry(): number {
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => version)
}
