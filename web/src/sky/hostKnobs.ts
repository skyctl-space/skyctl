/**
 * The skyview element's slow-device knobs (skyview docs/integration.md, "Slow devices"), as attributes. Without a knob every animation frame ticks and draws.
 *   idle-fps       a map that drew nothing looks for a change only this often (4: a change the page makes while idle shows within 0.25 s; a finger is never delayed by it)
 *   max-fps        the draws a second while the view moves
 *   gesture-fps    the same while a finger, the mouse or the wheel is on the map
 *   pixel-ratio    the render resolution is capped at this device pixel ratio
 * Everywhere the idle beat is slowed (a map nobody touches should not keep a phone's battery busy). A phone also caps the draws at 30 and the resolution at 2 (a ratio-3
 * screen draws nine pixels for four). Slow mode (Safari without its JIT on plain http, see jitProbe.ts) caps the draws at 15 (10 while a finger is on the map) and the
 * resolution at 1: the wasm runs about 20 times slower there, so fewer and smaller frames are what keeps the page answering. `null` removes the attribute (no cap).
 * Values chosen from skyview's own measurements (its integration.md); how the real component behaves on a real Safari is not measured here.
 */
export type Knobs = Record<'idle-fps' | 'max-fps' | 'gesture-fps' | 'pixel-ratio', string | null>

export function hostKnobs(phone: boolean, slow: boolean): Knobs {
  if (slow) return { 'idle-fps': '4', 'max-fps': '15', 'gesture-fps': '10', 'pixel-ratio': '1' }
  if (phone) return { 'idle-fps': '4', 'max-fps': '30', 'gesture-fps': null, 'pixel-ratio': '2' }
  return { 'idle-fps': '4', 'max-fps': null, 'gesture-fps': null, 'pixel-ratio': null }
}

export function applyKnobs(el: Element, k: Knobs) {
  for (const [name, v] of Object.entries(k)) { if (v === null) el.removeAttribute(name); else el.setAttribute(name, v) }
}
