import type { LayerDef } from './mapLogic'

/**
 * The map's view profiles (docs/project/deep-sky/sky-map.md): one pure table, read by `SkyMapView`; nothing else branches on the view. `sheet` (the solar Sky sheet), `plan`, `frame` and `sequence` (P2); the Monitor locator comes later.
 */
export type ViewId = 'sheet' | 'plan' | 'frame' | 'sequence'

export interface ViewProfile {
  /** what the profile changes from the component's own layer defaults (the person's changes are kept on top of this) */
  layers: Record<string, boolean>
  timeBar: boolean
  frameButton: boolean
  /** the Frame button is pressed at the start and whenever the selection changes (the field on the selected target) */
  framePressed: boolean
  /** where the view starts and what a selection zooms to */
  start: 'selected' | 'framing' | 'plan'
  /** the framing rectangle is dragged only once the numbers panel (`ds.framing_numbers`) exists: its number fields are the drag's twin */
  moveFrame: 'never' | 'with_numbers'
  /** a tap becomes a selection (the host decides what it does with it) */
  tapSelects: boolean
  /** a tap names the object in a chip with *Open in Plan* and selects nothing of this workspace (Sequence: the plan's targets have no list on the map yet) */
  tapChip: boolean
  /** the map never moves by itself: nothing follows the running target, a selection does not pan it */
  neverMoves: boolean
  /** a chip says that new searches wait while a recording runs (ADR 0072) */
  waitsChip: boolean
  /** the map's actions need a tablet or a laptop: on a phone it selects, zooms and has Layers, nothing else */
  readOnlyOnPhone: boolean
  /** the plan's targets are drawn as numbered marks in plan order with the path between them (skyview's `observation_list`) */
  planList: boolean
}

export const VIEWS: Record<ViewId, ViewProfile> = {
  sheet: { layers: {}, timeBar: true, frameButton: true, framePressed: false, start: 'selected', moveFrame: 'never', tapSelects: true, waitsChip: false, readOnlyOnPhone: false, tapChip: false, neverMoves: false, planList: false },
  plan: { layers: { observation_list: true }, timeBar: true, frameButton: true, framePressed: false, start: 'selected', moveFrame: 'never', tapSelects: true, waitsChip: true, readOnlyOnPhone: true, tapChip: false, neverMoves: false, planList: true },
  frame: { layers: { fov_compass: true, constellation_lines: false, constellation_names: false }, timeBar: true, frameButton: true, framePressed: true, start: 'framing', moveFrame: 'with_numbers', tapSelects: true, waitsChip: true, readOnlyOnPhone: true, tapChip: false, neverMoves: false, planList: false },
  // the Sequence map: the plan on the sky, read only. Objects and labels off; the Moon and the meridian on; no Frame button, no Go to, no drag, no follow.
  sequence: { layers: { deep_sky_objects: false, deep_sky_labels: false, constellation_lines: false, star_labels: false, observation_list: true, planets: true, meridian: true }, timeBar: true, frameButton: false, framePressed: false, start: 'plan', moveFrame: 'never', tapSelects: true, waitsChip: false, readOnlyOnPhone: true, tapChip: true, neverMoves: true, planList: false },
}

/**
 * Slow mode (jitProbe.ts): what the map draws less of while the engine runs without its JIT. Only layers and the star limit are asked of skyview (they are all it exposes: no frame rate and no pixel ratio);
 * the person's own layer choices still win. `mag_limit` is the faintest star drawn (null is automatic, which follows the zoom).
 */
export const SLOW_LAYERS: Record<string, boolean> = { star_labels: false, deep_sky_labels: false, constellation_names: false, planet_moons: false, ecliptic: false }
export const SLOW_MAG_LIMIT = 6.5

/** The component's layer definitions with this view's defaults in place of its own: what the Layers list shows and what a change is measured against. */
export function viewDefs(view: ViewId, defs: LayerDef[], slow = false): LayerDef[] {
  const own = slow ? { ...VIEWS[view].layers, ...SLOW_LAYERS } : VIEWS[view].layers
  return defs.map((d) => (typeof own[d.id] === 'boolean' ? { ...d, default: own[d.id] } : d))
}

/** The layers to hand the component: the profile's changes with the person's on top. */
export type SlowMode = 'off' | 'on' | 'back'
export function viewLayers(view: ViewId, choice: Record<string, boolean>, slow: SlowMode = 'off', starOffset?: number): Record<string, boolean | number | null> {
  const own = VIEWS[view].layers
  // 'back': slow mode was on and is not now. The component merges what it is given, so what slow mode switched off is named again, at the profile's value (else the component's default, on)
  const back = slow === 'back' ? Object.fromEntries(Object.keys(SLOW_LAYERS).map((id) => [id, own[id] ?? true])) : {}
  return { ...own, ...back, ...(slow === 'on' ? SLOW_LAYERS : {}), ...choice, ...(slow === 'on' ? { mag_limit: SLOW_MAG_LIMIT } : slow === 'back' ? { mag_limit: null } : {}), ...(starOffset === undefined ? {} : { star_offset: starOffset }) }
}

/** Whether the framing rectangle can be dragged now (`Move frame` unlocked, and the numbers panel is there). */
export function frameDraggable(view: ViewId, numbersPanel: boolean, locked: boolean): boolean {
  const m = VIEWS[view].moveFrame
  return m === 'with_numbers' && numbersPanel && !locked
}


/** Where a view's layer changes are kept: `sky.layers.<view>` in the shell's device store (a device setting; the Sky sheet keeps its own key per solar profile). */
export const layerSettingKey = (view: ViewId): string => `sky.layers.${view}`
