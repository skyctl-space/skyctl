import type { Status } from '../api'

/**
 * The pure part of the sky map's wrapper (milestone I6): what to hand to `<sky-view>` from what the box says, and nothing else. No DOM, no network,
 * so `web/unit/sky-map-logic.test.ts` (Vitest) runs it without a browser. The map draws; the box decides (the Sun model, the site, the clock, a move).
 */

/** The app's theme (`data-theme`) as skyview's built-in theme (plan D.4). The names differ: the app's `night` is dark, skyview's `night` is strict red. */
export type AppTheme = 'night' | 'day' | 'red'
export type SkyTheme = 'default' | 'light' | 'night'
export function skyTheme(app: string | null | undefined): SkyTheme {
  return app === 'red' ? 'night' : 'default' // the day theme keeps the dark sky: skyview's light theme draws the colour tiles as ink on paper
}

export function julianDay(unixMs: number): number { return unixMs / 86400000 + 2440587.5 }

/** Local mean sidereal time in degrees (east longitude positive), from the box's clock. Good to a second of time, which a map does not notice. */
export function lstDeg(unixMs: number, lonDeg: number): number {
  const d = julianDay(unixMs) - 2451545.0
  const t = d / 36525
  const gmst = 280.46061837 + 360.98564736629 * d + 0.000387933 * t * t - (t * t * t) / 38710000
  return (((gmst + lonDeg) % 360) + 360) % 360
}

/** The room the host covers over the map, in px: the panel, the recording bar and the Stop strip. The canvas is never resized. */
export interface Covered { top: number; bottom: number; right: number }
export const NOTHING: Covered = { top: 0, bottom: 0, right: 0 }

/**
 * Where to point the view so that a sky position lands in the middle of the part of the map that shows (K2 of the plan is a nicety: the host does this
 * itself). Chart orientation: north up, east to the left; the scale near the centre is width / fov pixels per degree.
 */
export function centreFor(raDeg: number, decDeg: number, c: Covered, widthPx: number, fovDeg: number): { ra: number; dec: number } {
  if (!(widthPx > 0) || !(fovDeg > 0)) return { ra: raDeg, dec: decDeg }
  const pxPerDeg = widthPx / fovDeg
  const dy = (c.bottom - c.top) / 2 / pxPerDeg // the object sits above the centre when the bottom is covered: the centre is south of it
  const dx = -c.right / 2 / pxPerDeg // the object sits left of the centre when the right is covered: the centre is west of it (smaller RA)
  const dec = Math.max(-89.5, Math.min(89.5, decDeg - dy))
  const cos = Math.max(0.05, Math.cos((dec * Math.PI) / 180))
  return { ra: (((raDeg + dx / cos) % 360) + 360) % 360, dec }
}

/**
 * The same with a site. The component keeps the ground level (up on the screen is the zenith, not north), so the shift has to be made in altitude and
 * azimuth: a shift in declination moves the object sideways at most hours and can leave it under the panel. Takes the position of date and the box's local
 * sidereal time; returns where `setViewAltAz` should point.
 */
export function centreAltAz(raDeg: number, decDeg: number, latDeg: number, lst: number, c: Covered, widthPx: number, fovDeg: number): { alt: number; az: number } {
  const rad = Math.PI / 180
  const h = (lst - raDeg) * rad, dec = decDeg * rad, lat = latDeg * rad
  const alt = Math.asin(Math.max(-1, Math.min(1, Math.sin(lat) * Math.sin(dec) + Math.cos(lat) * Math.cos(dec) * Math.cos(h)))) / rad
  const az = Math.atan2(-Math.cos(dec) * Math.sin(h), Math.sin(dec) * Math.cos(lat) - Math.cos(dec) * Math.cos(h) * Math.sin(lat)) / rad
  if (!(widthPx > 0) || !(fovDeg > 0)) return { alt, az: (az + 360) % 360 }
  const pxPerDeg = widthPx / fovDeg
  const up = Math.max(-89.5, Math.min(89.5, alt - (c.bottom - c.top) / 2 / pxPerDeg)) // the object sits above the centre when the bottom is covered
  const cos = Math.max(0.05, Math.cos(up * rad))
  return { alt: up, az: (((az + c.right / 2 / pxPerDeg / cos) % 360) + 360) % 360 } // and left of it when the right is covered: the centre has a larger azimuth
}

/** A tap on the map is only a SUGGESTION: an id the sheet may select. Anything else, and the empty sky, selects nothing. Never a move. */
export function suggestion(pick: { host_id?: string | null } | null | undefined): string | null {
  const id = pick?.host_id
  return typeof id === 'string' && id.length <= 80 && /^(dso|star|body|user):[^\u0000-\u001f]+$/.test(id) ? id : null
}

const SIZE: Record<string, number> = { sun: 0.53, moon: 0.52 }
/** What the component draws a body's picture with: its picture, the lit fraction and the bright limb's angle. */
export interface BodyLook { image?: string; phase?: number; limb_deg?: number }
const PICTURES = ['moon', 'mercury', 'venus', 'mars', 'jupiter', 'saturn', 'uranus', 'neptune']
export interface MapBody { id: number; name: string; kind: 'sun' | 'moon' | 'planet'; ra_deg: number; dec_deg: number; size_deg: number; image?: string; phase?: number; limb_deg?: number }
/** The Sun, Moon and planets the box computed (`status.sky_sun`, `status.sky_targets`): the one model, the browser computes none of them. */
export function bodiesFrom(status: Pick<Status, 'sky_sun' | 'sky_targets'> | null | undefined, sunName: string, looks?: Record<string, BodyLook>): MapBody[] {
  const out: MapBody[] = []
  let n = 1
  const s = status?.sky_sun
  if (s && Number.isFinite(s.ra_hours) && Number.isFinite(s.dec_deg)) out.push({ id: n++, name: sunName, kind: 'sun', ra_deg: s.ra_hours * 15, dec_deg: s.dec_deg, size_deg: SIZE.sun })
  for (const b of status?.sky_targets ?? []) {
    if (!Number.isFinite(b.ra_hours) || !Number.isFinite(b.dec_deg)) continue
    // the position and the size are the box's; the picture is named by the body's id, the phase and limb angle come from the component's own tables (`looks`)
    const look = looks?.[b.id]
    const body: MapBody = { id: n++, name: b.name, kind: b.id === 'moon' ? 'moon' : 'planet', ra_deg: b.ra_hours * 15, dec_deg: b.dec_deg, size_deg: SIZE[b.id] ?? 0.006 }
    if (PICTURES.includes(b.id)) body.image = b.id
    if (look && Number.isFinite(look.phase)) body.phase = look.phase
    if (look && Number.isFinite(look.limb_deg)) body.limb_deg = look.limb_deg
    out.push(body)
  }
  return out.slice(0, 100)
}

/** The mount's pointing as degrees, or null (no mount, no position yet). */
export function mountPoint(status: Pick<Status, 'mount'> | null | undefined): { ra: number; dec: number } | null {
  const p = status?.mount?.pointing
  return p && Number.isFinite(p.ra_hours) && Number.isFinite(p.dec_deg) ? { ra: p.ra_hours * 15, dec: p.dec_deg } : null
}

/**
 * The camera's field on the map, in degrees: `2 atan(side / 2f)` of the sensor's sides, the same flat-sky rectangle the server gives (`skyctl_sky::setup::fov`,
 * `/api/sky/setup`), read from the same status: the frame's (binned, region-aware) pixels, the pixel size times the binning, the effective focal length. The angle is
 * the rotator's sky angle, else the last solve's rotation, else 0. `null` while the optics, the camera or its first frame are missing: the map then draws no field.
 */
/** `angle`: a framing being drafted (the Frame tab) draws the field at this sky angle instead of the rotator's or the last solve's. */
export function fieldRect(status: Pick<Status, 'camera' | 'optics' | 'rotator' | 'solve'> | null | undefined, angle?: number | null): { w: number; h: number; rot: number } | null {
  const cam = status?.camera, f = status?.optics?.effective_focal_mm, px = status?.optics?.pixel_size_um
  if (!cam || !f || !px || !(f > 0) || !(px > 0) || !(cam.width > 0) || !(cam.height > 0)) return null
  const pixelMm = px * Math.max(1, cam.binning ?? 1) / 1000
  const side = (n: number) => 2 * Math.atan(n * pixelMm / 2 / f) * 180 / Math.PI
  const a = [angle, status?.rotator?.sky_pa_deg, status?.solve?.rotation_deg].find((v) => typeof v === 'number' && Number.isFinite(v)) as number | undefined
  return { w: side(cam.width), h: side(cam.height), rot: a == null ? 0 : ((a % 360) + 360) % 360 }
}

/** The box's clock now: its last reported time plus the time since the page received it (monotonic), never the phone's own clock. */
export function boxNow(serverMs: number | undefined, receivedAtPerf: number, perfNow: number): number | null {
  return typeof serverMs === 'number' && Number.isFinite(serverMs) ? serverMs + Math.max(0, perfNow - receivedAtPerf) : null
}

/** One entry of the Layers sheet: skyview's id, the group it shows under, and the key of its name. Only the ids here are offered (an unknown future id is not, it has no words). */
export type LayerGroup = 'sky' | 'lines' | 'overlays'
export const LAYER_NAMES: Record<string, string> = {
  stars: 'sky.layers.stars', star_labels: 'sky.layers.star_labels', deep_sky_objects: 'sky.layers.deep_sky_objects', deep_sky_labels: 'sky.layers.deep_sky_labels',
  planets: 'sky.layers.planets', planet_moons: 'sky.layers.planet_moons', allsky: 'sky.layers.allsky', milky_way: 'sky.layers.milky_way', satellites: 'sky.layers.satellites', comets: 'sky.layers.comets',
  constellation_lines: 'sky.layers.constellation_lines', constellation_names: 'sky.layers.constellation_names', constellation_boundaries: 'sky.layers.constellation_boundaries',
  meridian: 'sky.layers.meridian', equator: 'sky.layers.equator', ecliptic: 'sky.layers.ecliptic', grid_equatorial: 'sky.layers.grid_equatorial', grid_altaz: 'sky.layers.grid_altaz',
  horizon: 'sky.layers.horizon', horizon_fill: 'sky.layers.horizon_fill', cardinals: 'sky.layers.cardinals', landscape: 'sky.layers.landscape',
  fov: 'sky.layers.fov', fov_compass: 'sky.layers.fov_compass', mount_crosshair: 'sky.layers.mount_crosshair', selection: 'sky.layers.selection',
  observation_list: 'sky.layers.observation_list', user_objects: 'sky.layers.user_objects',
}
export interface LayerDef { id: string; default: boolean; group: LayerGroup; later: boolean; deprecated?: boolean }
export const GROUPS: LayerGroup[] = ['sky', 'lines', 'overlays']
/** The layers to offer, by group, in the component's order. A deprecated one (`milky_way`, now `allsky`), the landscape photo (cut from release 1) and an unknown id are left out. */
export function offeredLayers(defs: LayerDef[]): Record<LayerGroup, LayerDef[]> {
  const out: Record<LayerGroup, LayerDef[]> = { sky: [], lines: [], overlays: [] }
  for (const d of defs) {
    if (d.deprecated || d.id === 'landscape' || !LAYER_NAMES[d.id] || !out[d.group]) continue
    out[d.group].push(d)
  }
  return out
}

/** What a person changed, as the layers object to assign: only the ids that differ from the component's defaults are kept, so a new default still reaches everyone. */
export function layerChanges(defs: LayerDef[], state: Record<string, boolean>): Record<string, boolean> {
  const out: Record<string, boolean> = {}
  for (const d of defs) if (typeof state[d.id] === 'boolean' && state[d.id] !== d.default) out[d.id] = state[d.id]
  return out
}
/** Reads the saved choice (a JSON object of booleans) defensively. */
export function readLayerChoice(raw: string | null): Record<string, boolean> {
  try {
    const v = JSON.parse(raw ?? '{}')
    const out: Record<string, boolean> = {}
    if (v && typeof v === 'object') for (const [k, b] of Object.entries(v)) if (typeof b === 'boolean' && /^[a-z_]{1,40}$/.test(k)) out[k] = b
    return out
  } catch { return {} }
}
