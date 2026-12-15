#!/usr/bin/env node
// The red night-vision theme's palette check (UI shell contract, section O). No browser, no server: it reads `:root[data-theme='red']` in
// web/src/styles.css and checks (1) the WCAG 2.x contrast ratios the contract computed, which must not be lowered, and (2) the hue rule:
// in every colour token green and blue are at most 0.55 of red, so there is no orange, green or blue and no white.
// Also imported by web/e2e/theme-red.spec.ts for the same numbers.
//
//   node web/scripts/check-theme-contrast.mjs
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const CSS = path.join(here, '..', 'src', 'styles.css')

/** The numbers of the contract (a luminance above this, or a hue outside it, in the red theme is a bug). */
export const HUE_MAX = 0.55 // green and blue, each at most this fraction of red
export const LUM_MAX = 0.42 // the brightest permitted ink (--fg #ff8a73 is 0.40); white is 1.0
export const SAT_FLOOR = 48 // a colour whose brightest channel is below this is "black" for the hue rule

export function redTokens(css = fs.readFileSync(CSS, 'utf8')) {
  const out = {}
  for (const m of css.matchAll(/:root\[data-theme='red'\]\s*\{([^}]*)\}/g)) {
    for (const d of m[1].matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/g)) out[d[1]] = d[2].trim()
  }
  return out
}

const lin = (c) => { const s = c / 255; return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4 }
export const rgb = (hex) => {
  const h = hex.replace('#', '')
  const f = h.length === 3 ? h.split('').map((x) => x + x).join('') : h
  return [0, 2, 4].map((i) => parseInt(f.slice(i, i + 2), 16))
}
export const lum = (hex) => { const [r, g, b] = rgb(hex).map(lin); return 0.2126 * r + 0.7152 * g + 0.0722 * b }
export const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }

/** [foreground token, background token, minimum ratio, what it is] */
export const PAIRS = [
  ['--fg', '--bg', 7, 'body text'], ['--fg', '--surface', 7, 'body text on a surface'],
  ['--muted', '--bg', 4.5, 'secondary text'], ['--muted', '--surface', 4.5, 'secondary text on a surface'],
  ['--faint', '--bg', 4.5, 'faint text'], ['--faint', '--surface', 4.5, 'faint text on a surface'],
  ['--link', '--bg', 4.5, 'links'],
  ['--control-line', '--bg', 3, 'control border on the page'], ['--control-line', '--raised', 3, 'control border on a button'],
  ['--track', '--bg', 3, 'slider track'],
  ['--disabled-fg', '--bg', 3, 'greyed text on the page'], ['--disabled-fg', '--raised', 3, 'greyed text on a button'], ['--disabled-fg', '--surface', 3, 'greyed text on a surface'],
  ['--accent', '--bg', 3, 'accent on the page'], ['--accent-ink', '--accent', 4.5, 'text on the accent'],
  ['--ok', '--bg', 4.5, 'ok text'], ['--bad', '--bg', 4.5, 'bad text'], ['--warn', '--bg', 4.5, 'warn text'], ['--info', '--bg', 4.5, 'info text'],
  ['--series-ra', '--plot-bg', 3, 'RA series'], ['--series-dec', '--plot-bg', 3, 'Dec series'],
  ['--hist-m', '--plot-bg', 3, 'histogram'], ['--hist-r', '--plot-bg', 3, 'histogram'], ['--hist-g', '--plot-bg', 3, 'histogram'], ['--hist-b', '--plot-bg', 3, 'histogram'],
]

/** Problems of the palette; an empty list means it holds. */
export function check(tok = redTokens()) {
  const bad = []
  for (const [f, b, min, what] of PAIRS) {
    if (!tok[f] || !tok[b]) { bad.push(`${f} or ${b} is missing in :root[data-theme='red']`); continue }
    const r = ratio(tok[f], tok[b])
    if (r < min) bad.push(`${what}: ${f} on ${b} is ${r.toFixed(2)}:1, needs ${min}`)
  }
  for (const [k, v] of Object.entries(tok)) {
    if (!/^#[0-9a-f]{6}$/i.test(v)) continue
    const [r, g, b] = rgb(v)
    if (Math.max(r, g, b) >= SAT_FLOOR && (g > r * HUE_MAX || b > r * HUE_MAX)) bad.push(`${k} ${v} has green or blue above ${HUE_MAX} of red`)
    if (lum(v) > LUM_MAX) bad.push(`${k} ${v} is brighter than ${LUM_MAX}`)
  }
  return bad
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const bad = check()
  if (bad.length) { console.error(bad.join('\n')); process.exit(1) }
  console.log(`red theme palette ok (${PAIRS.length} contrast pairs, hue rule on ${Object.keys(redTokens()).length} tokens)`)
}
