/**
 * Where the pinned skyview artifact is served (milestone I5) and how it is loaded. One file knows the paths, so the contract with the box is in one place:
 * `/sky/skyview/artifact.json` names the code version and the pack version, the code is at `/sky/skyview/<version>/` and the data at `/sky/pack/<pack_version>/`.
 * Nothing is requested before the sheet's map asks (a lazy chunk, never at start-up) and nothing leaves the box: the CSP names no other host.
 */
export interface Located { code: string; pack: string; version: string; packVersion: string }

export async function locate(signal?: AbortSignal): Promise<Located> {
  const r = await fetch('/sky/skyview/artifact.json', { signal, cache: 'no-cache' })
  if (!r.ok) throw new Error(`artifact ${r.status}`)
  const j = await r.json() as { version?: unknown; pack?: { pack_version?: unknown } }
  const version = String(j.version ?? ''), packVersion = String(j.pack?.pack_version ?? '')
  if (!/^[0-9A-Za-z._-]{1,40}$/.test(version) || !/^[0-9A-Za-z._-]{1,40}$/.test(packVersion)) throw new Error('artifact: bad version')
  return { code: `/sky/skyview/${version}/`, pack: `/sky/pack/${packVersion}/`, version, packVersion }
}

let loading: Promise<Located> | null = null
/** Imports `sky-view.js` once (it defines `<sky-view>`) and points the element at the box's wasm and font. A failure is forgotten so Try again can ask again. */
export function loadSkyview(): Promise<Located> {
  loading ??= (async () => {
    const at = await locate()
    const mod = await import(/* @vite-ignore */ `${at.code}sky-view.js`) as { SkyViewElement: { wasmUrl: URL; fontUrl: URL } }
    mod.SkyViewElement.wasmUrl = new URL(`${at.code}skyview_wasm_bg.wasm`, window.location.href)
    mod.SkyViewElement.fontUrl = new URL(`${at.code}DejaVuSansMono.ttf`, window.location.href)
    return at
  })().catch((e) => { loading = null; throw e })
  return loading
}
