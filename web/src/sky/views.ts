import type { LayerDef } from './mapLogic'

/**
 * The map's view profiles (docs/project/deep-sky/sky-map.md): one pure table, read by `SkyMapView`; nothing else branches on the view. P1 has `sheet` (the
 * solar Sky sheet), `plan` and `frame`; the `sequence` profile and the Monitor locator come with P2 and later.
 */
export type ViewId = 'sheet' | 'plan' | 'frame'

export interface ViewProfile {
  /** what the profile changes from the component's own layer defaults (the person's changes are kept on top of this) */
  layers: Record<string, boolean>
  timeBar: boolean
  frameButton: boolean
  /** the Frame button is pressed at the start and whenever the selection changes (the field on the selected target) */
  framePressed: boolean
  /** where the view starts and what a selection zooms to */
  start: 'selected' | 'framing'
  /** the framing rectangle is dragged only once the numbers panel (`ds.framing_numbers`) exists: its number fields are the drag's twin */
  moveFrame: 'never' | 'with_numbers'
  /** a tap becomes a selection (the host decides what it does with it) */
  tapSelects: boolean
  /** a chip says that new searches wait while a recording runs (ADR 0072) */
  waitsChip: boolean
  /** the map's actions need a tablet or a laptop: on a phone it selects, zooms and has Layers, nothing else */
  readOnlyOnPhone: boolean
}

export const VIEWS: Record<ViewId, ViewProfile> = {
  sheet: { layers: {}, timeBar: true, frameButton: true, framePressed: false, start: 'selected', moveFrame: 'never', tapSelects: true, waitsChip: false, readOnlyOnPhone: false },
  plan: { layers: {}, timeBar: true, frameButton: true, framePressed: false, start: 'selected', moveFrame: 'never', tapSelects: true, waitsChip: true, readOnlyOnPhone: true },
  frame: { layers: { fov_compass: true, constellation_lines: false, constellation_names: false }, timeBar: true, frameButton: true, framePressed: true, start: 'framing', moveFrame: 'with_numbers', tapSelects: true, waitsChip: true, readOnlyOnPhone: true },
}

/** The component's layer definitions with this view's defaults in place of its own: what the Layers list shows and what a change is measured against. */
export function viewDefs(view: ViewId, defs: LayerDef[]): LayerDef[] {
  const own = VIEWS[view].layers
  return defs.map((d) => (typeof own[d.id] === 'boolean' ? { ...d, default: own[d.id] } : d))
}

/** The layers to hand the component: the profile's changes with the person's on top. */
export function viewLayers(view: ViewId, choice: Record<string, boolean>): Record<string, boolean> {
  return { ...VIEWS[view].layers, ...choice }
}

/** Whether the framing rectangle can be dragged now (`Move frame` unlocked, and the numbers panel is there). */
export function frameDraggable(view: ViewId, numbersPanel: boolean, locked: boolean): boolean {
  const m = VIEWS[view].moveFrame
  return m === 'with_numbers' && numbersPanel && !locked
}


/** Where a view's layer changes are kept: `sky.layers.<view>` in the shell's device store (a device setting; the Sky sheet keeps its own key per solar profile). */
export const layerSettingKey = (view: ViewId): string => `sky.layers.${view}`
