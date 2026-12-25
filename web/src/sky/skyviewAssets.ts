/**
 * Where the pinned skyview artifact and the data pack are served and how they are loaded. One file knows the paths, so the contract with the box is in one place:
 * the component is at `/sky/skyview/<version>/` (milestone I5: the version is the pin in `vendor/skyview-manifest.json`, written into the build; `0.0.0` while the
 * manifest holds placeholders, which is the folder the browser tests' fixture uses) and the data pack is at `/sky/pack/<pack_version>/`, the version the box's own
 * sky routes report (`GET /api/sky/setup`, `pack.version`). Nothing is requested before the sheet's map asks (a lazy chunk, never at start-up) and nothing
 * leaves the box: the CSP names no other host.
 */
declare const __SKYVIEW_VERSION__: string
export const SKYVIEW_VERSION: string = (typeof __SKYVIEW_VERSION__ === 'string' && __SKYVIEW_VERSION__) || '0.0.0'

/** `colour` is the folder name of the colour sky picture's version (the box's `skyctl-sky-colour` package, ADR 0089), or null when the box has none: the picture is released apart from the map component, so its version is read from the box, never assumed to be `version`. */
export interface Located { code: string; pack: string; version: string; packVersion: string; colour: string | null; deep: string[] }

const plain = (v: unknown): v is string => typeof v === 'string' && /^[0-9A-Za-z._+-]{1,40}$/.test(v) && !v.startsWith('.')

/** What the box's setup route says about the sky's data (the sky routes read the same pack): the data pack's version (throws when the box has no pack) and the colour picture's version (null when it is not installed). */
export async function skyData(signal?: AbortSignal): Promise<{ pack: string; colour: string | null; deep: string[] }> {
  const r = await fetch('/api/sky/setup', { signal, cache: 'no-cache' })
  if (!r.ok) throw new Error(`setup ${r.status}`)
  const j = await r.json() as { pack?: { state?: unknown; version?: unknown }; colour?: { state?: unknown; version?: unknown }; deep?: { state?: unknown; versions?: unknown } }
  if (j.pack?.state !== 'ready' || !plain(j.pack.version)) throw new Error('no sky data')
  const deep = j.deep?.state === 'ready' && Array.isArray(j.deep.versions) ? j.deep.versions.filter(plain) : []
  return { pack: j.pack.version, colour: j.colour?.state === 'ready' && plain(j.colour.version) ? j.colour.version : null, deep }
}

export async function locate(signal?: AbortSignal): Promise<Located> {
  const d = await skyData(signal)
  return { code: `/sky/skyview/${SKYVIEW_VERSION}/`, pack: `/sky/pack/${d.pack}/`, version: SKYVIEW_VERSION, packVersion: d.pack, colour: d.colour, deep: d.deep }
}

let loading: Promise<Located> | null = null
/** What the box has changed (the colour picture was downloaded or removed in Settings): the next map asks again. */
export function forgetSkyview() { loading = null }
/** Imports `sky-view.js` once (it defines `<sky-view>`) and points the element at the box's wasm and font. A failure is forgotten so Try again can ask again. */
export function loadSkyview(): Promise<Located> {
  loading ??= (async () => {
    const at = await locate()
    const mod = await import(/* @vite-ignore */ `${at.code}sky-view.js`) as { SkyViewElement?: { wasmUrl: URL; fontUrl: URL; bodiesUrl?: URL } }
    if (!mod.SkyViewElement || !customElements.get('sky-view')) throw new Error('the skyview component did not define <sky-view>')
    mod.SkyViewElement.wasmUrl = new URL(`${at.code}skyview_wasm_bg.wasm`, window.location.href)
    mod.SkyViewElement.fontUrl = new URL(`${at.code}DejaVuSansMono.ttf`, window.location.href)
    mod.SkyViewElement.bodiesUrl = new URL(`${at.code}bodies.webp`, window.location.href) // the pictures of the Moon and the planets
    return at
  })().catch((e) => { loading = null; throw e })
  return loading
}

/** The DSS2 colour tiles' folder of this version (`/sky/colour/<version>/`), the survey's id and what its manifest says; null when the box has none (the package `skyctl-sky-colour` is not installed, a 404). */
export interface ColourTiles { base: string; order_min: number; order_max: number; tile_w: number }
export async function colourTiles(at: Located, signal?: AbortSignal): Promise<ColourTiles | null> {
  if (!at.colour) return null // the package is not installed: nothing is asked for, the map keeps the data pack's own all-sky picture
  const base = `/sky/colour/${at.colour}/`
  const r = await fetch(`${base}manifest.json`, { signal })
  if (!r.ok) return null
  const m = await r.json() as { order_min?: unknown; order_max?: unknown; tile_w?: unknown; tile_format?: unknown }
  const n = (v: unknown, lo: number, hi: number) => (typeof v === 'number' && Number.isInteger(v) && v >= lo && v <= hi ? v : null)
  const [lo, hi, w] = [n(m.order_min, 0, 12), n(m.order_max, 0, 12), n(m.tile_w, 64, 2048)]
  if (lo == null || hi == null || w == null || m.tile_format !== 'webp') return null
  return { base, order_min: lo, order_max: hi, tile_w: w }
}

/** The deep star pack's folder of this version (`/sky/deep/<version>/`): stars of magnitude 9 to 12 near the ecliptic and the framing targets, read by the map when the field is
 * under 3 degrees. Null when the box has none (a package built without it, a 404): the map then draws the base pack's stars. */
export async function deepPack(at: Located, signal?: AbortSignal): Promise<string | null> {
  if (!at.deep.includes(at.version)) return null // not on this box: nothing is asked for, so no 404
  const base = `/sky/deep/${at.version}/`
  const r = await fetch(`${base}manifest.json`, { signal })
  if (!r.ok) return null
  const m = await r.json() as { format?: unknown; files?: unknown }
  return m.format === 'skyview-pack' && Array.isArray(m.files) ? base : null
}

/** The path of one tile, in the HiPS layout the pack uses (`Dir` is the tile number rounded down to 10000). */
export const tilePath = (order: number, npix: number): string => `Norder${order}/Dir${Math.floor(npix / 10000) * 10000}/Npix${npix}.webp`
