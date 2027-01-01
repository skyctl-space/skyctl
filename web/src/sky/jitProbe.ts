import { useEffect, useState } from 'react'

/**
 * The slow mode of the sky map (docs/project/https-onboarding-options-2026-12-21.md): Safari runs JavaScript and WebAssembly without its JIT on a plain `http://`
 * page that is not loopback (Apple: intended), and the map's engine then takes about 20 times longer a frame. Nothing here looks at the browser's name: a short loop is TIMED once and compared with
 * work the browser does natively (a typed-array scan, the same speed with or without a JIT), so a slow CPU is not mistaken for a missing JIT. The result is kept for the session.
 */

/** The decision: how many times slower than the native reference the JS loop, and the WebAssembly loop when there was one, ran. Measured 2026-12-21 (see the pull request). */
export const SLOW_RATIO = 5
/** A reference too short to time (a coarse clock) decides nothing: the map stays fast. */
const MIN_REF_MS = 0.5

export interface Timings { js: number; wasm: number | null; ref: number }

/** Pure: slow when the compiled loops took at least `SLOW_RATIO` times the native reference. Injected timings in the unit tests. */
export function decideSlow(t: Timings, ratio = SLOW_RATIO): boolean {
  if (!(t.ref >= MIN_REF_MS) || !Number.isFinite(t.js)) return false
  const worst = Math.max(t.js, t.wasm != null && Number.isFinite(t.wasm) ? t.wasm : 0)
  return worst / t.ref >= ratio
}

/** `(func (param i32) (result i32))`: a loop of n turns of `acc = acc * 31 + n`, returned. Eleven bytes of header and a 28 byte body, compiled in the page (CSP: wasm-unsafe-eval, which the map needs anyway). */
const WASM_LOOP = new Uint8Array([
  0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
  0x01, 0x06, 0x01, 0x60, 0x01, 0x7f, 0x01, 0x7f,
  0x03, 0x02, 0x01, 0x00,
  0x07, 0x07, 0x01, 0x03, 0x72, 0x75, 0x6e, 0x00, 0x00,
  0x0a, 0x1e, 0x01, 0x1c, 0x01, 0x01, 0x7f,
  0x03, 0x40,
  0x20, 0x01, 0x41, 0x1f, 0x6c, 0x20, 0x00, 0x6a, 0x21, 0x01,
  0x20, 0x00, 0x41, 0x01, 0x6b, 0x22, 0x00, 0x0d, 0x00,
  0x0b, 0x20, 0x01, 0x0b,
])

const JS_TURNS = 4_000_000
const WASM_TURNS = 8_000_000
const SCAN_ELEMENTS = 1 << 20
const SCANS = 40

let sink = 0 // keeps the loops from being optimised away

function jsLoop(): number {
  const a = performance.now()
  let acc = 0
  for (let i = JS_TURNS; i > 0; i--) acc = (Math.imul(acc, 31) + i) | 0
  sink ^= acc
  return performance.now() - a
}

function refScan(): number {
  const buf = new Float64Array(SCAN_ELEMENTS).fill(1.5)
  const a = performance.now()
  let n = 0
  for (let i = 0; i < SCANS; i++) n += buf.indexOf(-1) // a native scan of 8 MiB, 40 times: the same speed with or without a JIT
  sink ^= n
  return performance.now() - a
}

async function wasmLoop(): Promise<number | null> {
  try {
    if (typeof WebAssembly === 'undefined') return null
    const { instance } = await WebAssembly.instantiate(WASM_LOOP)
    const run = instance.exports.run as (n: number) => number
    run(1000) // lets the engine compile what it will
    const a = performance.now()
    sink ^= run(WASM_TURNS)
    return performance.now() - a
  } catch { return null } // a page that may not compile wasm cannot draw the map either
}

/** Times the three loops, each the best of two (a busy moment makes a loop longer, never shorter). */
export async function measure(): Promise<Timings> {
  const ref = Math.min(refScan(), refScan())
  const js = Math.min(jsLoop(), jsLoop())
  const w1 = await wasmLoop()
  const w2 = await wasmLoop()
  const wasm = w1 == null || w2 == null ? null : Math.min(w1, w2)
  return { js, wasm, ref }
}

let probing: Promise<{ slow: boolean; timings: Timings | null }> | null = null

/** Test hook: a page driven by a test runner (`navigator.webdriver`) may say what the probe found, `window.__skyctlProbe = { js, wasm, ref }`. It is data only, read once, and ignored on any other page. */
function injected(): Timings | null {
  if (typeof navigator === 'undefined' || navigator.webdriver !== true) return null
  const h = (window as unknown as { __skyctlProbe?: Partial<Timings> }).__skyctlProbe
  if (!h || typeof h.js !== 'number' || typeof h.ref !== 'number') return null
  return { js: h.js, ref: h.ref, wasm: typeof h.wasm === 'number' ? h.wasm : null }
}

/** The probe, once per page load; the answer is kept for the session. */
export function jitProbe(): Promise<{ slow: boolean; timings: Timings | null }> {
  probing ??= (async () => {
    const hooked = injected()
    const timings = hooked ?? await measure()
    const slow = decideSlow(timings)
    try { sessionStorage.setItem('rf-sky-jit', JSON.stringify({ slow, timings })) } catch { /* not kept: asked again next visit */ }
    return { slow, timings }
  })()
  return probing
}

/** The person's switch (Settings, Sky): Automatic follows the probe. A device setting. */
export type SlowSetting = 'auto' | 'always' | 'never'
const KEY = 'rf-sky-slow'
const EVENT = 'skyctl-slow-setting'
export function readSlowSetting(): SlowSetting {
  try { const v = localStorage.getItem(KEY); return v === 'always' || v === 'never' ? v : 'auto' } catch { return 'auto' }
}
export function writeSlowSetting(v: SlowSetting) {
  try { if (v === 'auto') localStorage.removeItem(KEY); else localStorage.setItem(KEY, v) } catch { /* kept for this visit only */ }
  window.dispatchEvent(new Event(EVENT))
}
/** The component's own `detail` attribute (skyview: "Lowering the detail by itself") for the person's switch: Automatic watches the frames, Always starts lowered, Never never adapts. */
export function detailAttr(setting: SlowSetting): 'auto' | 'low' | 'off' {
  return setting === 'always' ? 'low' : setting === 'never' ? 'off' : 'auto'
}
/** Whether to draw in slow mode, from the setting and (for Automatic) the probe. */
export function slowNow(setting: SlowSetting, probed: boolean | null): boolean {
  return setting === 'always' ? true : setting === 'never' ? false : probed === true
}

/** What the map needs: whether slow mode is on, and the setting (the chip is shown by Automatic and Always, not by Never). The probe runs only while the setting is Automatic. */
export function useSlowMode(): { slow: boolean; setting: SlowSetting } {
  const [setting, setSetting] = useState<SlowSetting>(readSlowSetting)
  const [probed, setProbed] = useState<boolean | null>(null)
  useEffect(() => {
    const on = () => setSetting(readSlowSetting())
    window.addEventListener(EVENT, on)
    window.addEventListener('storage', on)
    return () => { window.removeEventListener(EVENT, on); window.removeEventListener('storage', on) }
  }, [])
  useEffect(() => {
    if (setting !== 'auto') return
    let dead = false
    void jitProbe().then((r) => { if (!dead) setProbed(r.slow) })
    return () => { dead = true }
  }, [setting])
  return { slow: slowNow(setting, probed), setting }
}
