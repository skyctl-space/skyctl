import { panelById, panelsIn } from './registry'
import { useDeviceSetting } from './device'
import type { Dock, Orientation, PanelSpec, PlaceId, Region, SizeClass } from './types'

/**
 * Layouts belong to the device (section G): one record per size class (the tablet per orientation). What is stored is the person's changes on top of a
 * built-in preset; a saved id that is no longer registered is ignored and a new panel gets its default place (G.4: repaired, never migrated).
 */
export const LAYOUT_VERSION = 1
export const LAYOUT_KEY = 'layouts'
export type ClassKey = 'tablet-landscape' | 'tablet-portrait' | 'laptop' | 'desktop'
export const classKey = (size: SizeClass, o: Orientation): ClassKey => (size === 'tablet' || size === 'phone' ? `tablet-${o}` : size)

export const PRESETS = ['default', 'night', 'focus', 'guiding', 'review'] as const
export type PresetId = (typeof PRESETS)[number]
export interface Change { region?: Region; stack?: string; collapsed?: boolean; hidden?: boolean; x?: number; y?: number }
/** `changes[workspace][panel id]`, `tabs[workspace][stack]` is the shown tab. */
/** `widths[workspace]` is the right region's width in px and `mapOnly[workspace]` is "the right region is hidden" (both per size class and orientation, with the rest). */
export interface ClassLayout { preset: PresetId; changes: Record<string, Record<string, Change>>; tabs: Record<string, string>; widths?: Record<string, number>; mapOnly?: Record<string, boolean> }
export interface Layouts { layoutVersion: number; classes: Partial<Record<ClassKey, ClassLayout>> }
const EMPTY: ClassLayout = { preset: 'default', changes: {}, tabs: {} }

/** What a preset keeps in view in a workspace it says something about; the other panels of that workspace start hidden. */
const PRESET_SHOWS: Partial<Record<PresetId, Partial<Record<PlaceId, string[]>>>> = {
  night: { monitor: ['ds.live_view', 'ds.monitor_tonight', 'ds.alerts'] },
  focus: { monitor: ['ds.live_view', 'ds.focus', 'ds.take_frames', 'ds.monitor_tonight'] },
  guiding: { monitor: ['ds.live_view', 'ds.guiding', 'ds.monitor_tonight'] },
  review: { review: ['ds.library', 'ds.viewer', 'ds.session_report', 'ds.image_history'] },
}
/** The open panels at once (B.2); the rest of a workspace starts as strips. */
const CAP: Record<ClassKey, number> = { 'tablet-landscape': 5, 'tablet-portrait': 3, laptop: 6, desktop: 8 }

export interface Placed { spec: PanelSpec; region: Region; stack: string; basis?: number; collapsed: boolean; /** a chevron is drawn only on a panel that starts as a strip or that the person has folded (K3): an open card has no chevron, its menu folds it */ foldable: boolean; hidden: boolean; x?: number; y?: number }

/** The right region's width range (shell.md, sky-map.md Q12): the shell's 300 to 560; Sequence keeps its map at least 60 percent of the width (tablet beside the map 300 to 420, laptop 300 to 520). */
export interface WidthRange { min: number; max: number; step: number }
export function rightRange(workspace: PlaceId, size: SizeClass): WidthRange {
  const wide = { min: 300, max: 560, step: 24 }
  if (workspace !== 'sequence') return wide
  return size === 'tablet' ? { ...wide, max: 420 } : size === 'laptop' ? { ...wide, max: 520 } : wide
}

const perClass = <T,>(v: Partial<Record<SizeClass | '*', T>>, size: SizeClass): T | undefined => v[size] ?? v['*']

export function resolve(workspace: PlaceId, size: SizeClass, key: ClassKey, layout: ClassLayout, there: (spec: PanelSpec) => boolean = () => true): Placed[] {
  const shows = PRESET_SHOWS[layout.preset]?.[workspace]
  const open = new Set<string>()
  // a card that is absent now (the picture's view, a device that is not there) does not count as an open one
  return panelsIn(workspace).filter(there).map((spec) => {
    const at = spec.workspaces.find((w) => w.workspace === workspace)!
    const dock: Dock | 'hidden' = perClass(at.defaultDock, size) ?? 'hidden'
    const base: Dock = dock === 'hidden' ? { region: 'right', collapsed: false } : dock
    const change = layout.changes[workspace]?.[spec.id] ?? {}
    // "cannot be hidden" holds where the design puts the panel; elsewhere it is one the person may show
    // K3: a strip is for something with a live one-line summary; a panel that would start as a strip with none starts hidden (its menu shows it, the kit keeps it)
    const bare = !shows && !!base.collapsed && !spec.summary
    const hide = spec.canHide === false && dock !== 'hidden' ? false : change.hidden ?? (shows ? !shows.includes(spec.id) : dock === 'hidden' || bare)
    const stack = change.stack ?? base.stack ?? spec.id
    let collapsed = change.collapsed ?? (shows ? false : !!base.collapsed)
    // tabs of one stack are one open panel
    const at2 = `${change.region ?? base.region}/${stack}`
    if (!hide && !collapsed && !open.has(at2)) { if (open.size >= CAP[key] && change.collapsed === undefined) collapsed = true; else open.add(at2) }
    return { spec, region: change.region ?? base.region, stack, basis: base.basis, collapsed, foldable: collapsed || change.collapsed !== undefined || !!base.collapsed, hidden: hide, x: change.x, y: change.y }
  })
}

export function useLayout(size: SizeClass, orientation: Orientation) {
  const [saved, save] = useDeviceSetting<Layouts>(LAYOUT_KEY, { layoutVersion: LAYOUT_VERSION, classes: {} })
  const all = saved.layoutVersion === LAYOUT_VERSION ? saved : { layoutVersion: LAYOUT_VERSION, classes: {} }
  const key = classKey(size, orientation)
  const layout = all.classes[key] ?? EMPTY
  const put = (next: ClassLayout) => save({ layoutVersion: LAYOUT_VERSION, classes: { ...all.classes, [key]: next } })
  return {
    key, layout,
    change(workspace: PlaceId, id: string, c: Change) {
      const w = layout.changes[workspace] ?? {}
      const next = { ...w[id], ...c }
      if (panelById(id)?.canHide === false && panelById(id)?.workspaces.some((w) => w.workspace === workspace && w.defaultDock['*'] !== 'hidden')) delete next.hidden
      put({ ...layout, changes: { ...layout.changes, [workspace]: { ...w, [id]: next } } })
    },
    tab(workspace: PlaceId, stack: string, id: string) { put({ ...layout, tabs: { ...layout.tabs, [`${workspace}/${stack}`]: id } }) },
    /** the right region's width for this workspace (undefined: the default) */
    width(workspace: PlaceId, px: number | undefined) {
      const widths = { ...layout.widths }
      if (px === undefined) delete widths[workspace]; else widths[workspace] = Math.round(px)
      put({ ...layout, widths })
    },
    mapOnly(workspace: PlaceId, on: boolean) { put({ ...layout, mapOnly: { ...layout.mapOnly, [workspace]: on } }) },
    preset(preset: PresetId) { put({ preset, changes: {}, tabs: {} }) },
    reset(workspace: PlaceId) {
      const changes = { ...layout.changes }
      delete changes[workspace]
      const widths = { ...layout.widths }, mapOnly = { ...layout.mapOnly }
      delete widths[workspace]; delete mapOnly[workspace]
      put({ ...layout, changes, widths, mapOnly, tabs: Object.fromEntries(Object.entries(layout.tabs).filter(([k]) => !k.startsWith(`${workspace}/`))) })
    },
    resetAll() { save({ layoutVersion: LAYOUT_VERSION, classes: {} }) },
  }
}
export type LayoutApi = ReturnType<typeof useLayout>
