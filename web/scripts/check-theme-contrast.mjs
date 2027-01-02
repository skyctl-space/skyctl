#!/usr/bin/env node
// The red night-vision theme's palette check. No browser, no server: it reads `:root[data-theme='red']` in web/src/styles.css and checks
// (1) the WCAG 2.x contrast ratios, which must not be lowered, and (2) the hue rule: STRICT RED (owner's decision of 2026-12-16): in every colour token
// green and blue are exactly 0, so the screen gives off no green or blue light at all.
// The floors are lower than the old orange-red palette's (7 for body text, 4.5 for the rest) because a pure red cannot be brighter than 0.2126 in
// relative luminance: #ff0000 on the near-black ground is 5.2:1 and the dim ink was #e00000 at 4.1:1 and is now #f40000 at 4.7:1 (2027-01-02). So text has a floor of 4.0:1 (WCAG's large-text
// floor is 3 and its normal-text floor is 4.5; the red theme is an eyepiece mode, read dark-adapted at short range, where what hurts is light, not
// contrast), and rank comes from size, weight, position and outline, never from a brighter or a different colour.
// Also imported by web/e2e/theme-red.spec.ts for the same numbers.
//
//   node web/scripts/check-theme-contrast.mjs
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const CSS = path.join(here, '..', 'src', 'styles.css')

/** The numbers of the contract (a luminance above this, or a hue outside it, in the red theme is a bug). */
export const HUE_MAX = 0 // green and blue: exactly zero in every colour
export const LUM_MAX = 0.22 // the brightest permitted ink (--fg #ff0000 is 0.2126); white is 1.0
export const TEXT_MIN = 4.0 // the floor for text and for text-like marks (see the header)
export const DIM_MIN = 4.5 // dim TEXT: 4.5:1 on every ground it sits on (owner's decision of 2027-01-02; before: dim #e00000 4.1). Greyed text is GREYED_MIN below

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

/** The grounds dim and greyed text sit on: the tokens, plus a selected row (the text colour mixed in at 8%, as `.fm-row.sel`) over the page and over a surface. */
export function dimGrounds(tok) {
  const mix = (ground) => { const r = Math.round(0xff * 0.08 + rgb(tok[ground])[0] * 0.92); return '#' + r.toString(16).padStart(2, '0') + '0000' }
  return [['--bg', tok['--bg']], ['--surface', tok['--surface']], ['--raised', tok['--raised']], ['--plot-bg', tok['--plot-bg']], ['a selected row on --bg', mix('--bg')], ['a selected row on --surface', mix('--surface')]]
}
export const DIM_TOKENS = [['--muted', 'dim text'], ['--faint', 'faint text']]
// greyed text stays dimmer on purpose, owner's decision 2027-01-02 (it must read as off): 3:1 on every ground, not 4.5
export const GREYED_MIN = 3.0

/** [foreground token, background token, minimum ratio, what it is] */
export const PAIRS = [
  ['--fg', '--bg', TEXT_MIN, 'body text'], ['--fg', '--surface', TEXT_MIN, 'body text on a surface'], ['--fg', '--raised', TEXT_MIN, 'body text on a button'],
  ['--muted', '--bg', TEXT_MIN, 'dim text'], ['--muted', '--surface', TEXT_MIN, 'dim text on a surface'], ['--muted', '--raised', TEXT_MIN, 'dim text on a button'],
  ['--faint', '--bg', TEXT_MIN, 'faint text'], ['--faint', '--surface', TEXT_MIN, 'faint text on a surface'],
  ['--link', '--bg', TEXT_MIN, 'links'],
  ['--control-line', '--bg', 3, 'control border on the page'], ['--control-line', '--raised', 3, 'control border on a button'],
  ['--track', '--bg', 3, 'slider track'],
  ['--accent', '--bg', TEXT_MIN, 'accent on the page'], ['--accent-ink', '--accent', TEXT_MIN, 'text on the accent (STOP is the one filled control)'],
  ['--ok', '--bg', TEXT_MIN, 'ok text'], ['--bad', '--bg', TEXT_MIN, 'bad text'], ['--warn', '--bg', TEXT_MIN, 'warn text'], ['--info', '--bg', TEXT_MIN, 'info text'],
  ['--series-ra', '--plot-bg', 3, 'RA series'], ['--series-dec', '--plot-bg', 3, 'Dec series'],
  ...[1, 2, 3, 4, 5].flatMap((n) => [['--target-ink', `--target-${n}`, TEXT_MIN, 'the number on a target disc'], [`--target-${n}`, '--bg', TEXT_MIN, 'a target disc on the page']]),
  ['--hist-m', '--plot-bg', 3, 'histogram'], ['--hist-r', '--plot-bg', 3, 'histogram'], ['--hist-g', '--plot-bg', 3, 'histogram'], ['--hist-b', '--plot-bg', 3, 'histogram'],
]

/** The five target colours (DESIGN.md): the dark ink on each disc, and each disc on the night ground. */
export const TARGET_TOKENS = [1, 2, 3, 4, 5].map((n) => `--target-${n}`)

/** CIE76 distance of two colours: enough to say that two are not one colour. */
const lab = (hex) => {
  const [r, g, b] = rgb(hex).map(lin)
  const f = (v) => (v > 0.008856 ? Math.cbrt(v) : 7.787 * v + 16 / 116)
  const x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047), y = f(0.2126 * r + 0.7152 * g + 0.0722 * b), z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883)
  return [116 * y - 16, 500 * (x - y), 200 * (y - z)]
}
export const apart = (a, b) => Math.hypot(...lab(a).map((v, i) => v - lab(b)[i]))
/** The 4th (green) and 5th (yellow) target colours must not read as the state colours ok and warn. */
export const APART_MIN = 25

export function nightTokens(css = fs.readFileSync(CSS, 'utf8')) {
  const out = {}
  const m = css.match(/^:root\s*\{([^}]*)\}/m)
  for (const d of (m?.[1] ?? '').matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/g)) out[d[1]] = d[2].trim()
  return out
}

/** Problems of the target colours in the night theme. */
export function checkTargets(tok = nightTokens()) {
  const bad = []
  for (const k of TARGET_TOKENS) {
    if (!tok[k] || !tok['--target-ink']) { bad.push(`${k} or --target-ink is missing in :root`); continue }
    if (ratio(tok['--target-ink'], tok[k]) < 4.5) bad.push(`target number: --target-ink on ${k} is below 4.5:1`)
    if (ratio(tok[k], tok['--bg']) < 3) bad.push(`target disc: ${k} on --bg is below 3:1`)
  }
  for (const [t, s] of [['--target-4', '--ok'], ['--target-5', '--warn']]) {
    if (tok[t] && tok[s] && apart(tok[t], tok[s]) < APART_MIN) bad.push(`${t} is too close to ${s} (${apart(tok[t], tok[s]).toFixed(0)}, needs ${APART_MIN})`)
  }
  return bad
}

/** Problems of the palette; an empty list means it holds. */
export function check(tok = redTokens()) {
  const bad = []
  for (const [f, b, min, what] of PAIRS) {
    if (!tok[f] || !tok[b]) { bad.push(`${f} or ${b} is missing in :root[data-theme='red']`); continue }
    const r = ratio(tok[f], tok[b])
    if (r < min) bad.push(`${what}: ${f} on ${b} is ${r.toFixed(2)}:1, needs ${min}`)
  }
  for (const [t, what] of DIM_TOKENS) {
    if (!tok[t] || !tok['--bg']) continue
    for (const [name, g] of dimGrounds(tok)) {
      const r = ratio(tok[t], g)
      if (r < DIM_MIN) bad.push(`${what}: ${t} on ${name} is ${r.toFixed(2)}:1, needs ${DIM_MIN}`)
    }
  }
  if (tok['--disabled-fg']) {
    for (const [name, g] of dimGrounds(tok)) {
      const r = ratio(tok['--disabled-fg'], g)
      if (r < GREYED_MIN) bad.push(`greyed text: --disabled-fg on ${name} is ${r.toFixed(2)}:1, needs ${GREYED_MIN}`)
    }
  }
  for (const [k, v] of Object.entries(tok)) {
    if (!/^#[0-9a-f]{6}$/i.test(v)) continue
    const [r, g, b] = rgb(v)
    if (g > r * HUE_MAX || b > r * HUE_MAX) bad.push(`${k} ${v} has green or blue in it (strict red: G = B = 0)`)
    if (lum(v) > LUM_MAX) bad.push(`${k} ${v} is brighter than ${LUM_MAX}`)
  }
  return bad
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const bad = [...check(), ...checkTargets()]
  if (bad.length) { console.error(bad.join('\n')); process.exit(1) }
  console.log(`theme palette ok (target colours; red: ${PAIRS.length} contrast pairs, hue rule (G = B = 0) on ${Object.keys(redTokens()).length} tokens)`)
}
