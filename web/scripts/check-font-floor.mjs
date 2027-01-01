// No text on screen is smaller than 12 px, at any interface size. A CSS font-size written in rem follows the root size of the page (16 px in Gloves,
// less in the smaller sizes), so a size under 12 px at the SMALLEST root is a bug unless it is written max(12px, ...).
//
//   node web/scripts/check-font-floor.mjs [--root=13.5]   check every stylesheet in web/src (the smallest root of the sizes in use; default 13.5, Compact with a mouse)
//   node web/scripts/check-font-floor.mjs --self-test   check the checker
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

const FLOOR = 12

// the smallest value a font-size declaration can have; null when it cannot be judged (a variable, em, a percentage...)
export function smallest(value, root) {
  const v = value.trim().replace(/\s*!important$/, '')
  if (/^max\(\s*(\d+(\.\d+)?)px\s*,/.test(v)) return Math.max(Number(RegExp.$1), 0)
  let m = v.match(/^(\d*\.?\d+)rem$/)
  if (m) return Number(m[1]) * root
  m = v.match(/^(\d*\.?\d+)px$/)
  if (m) return Number(m[1])
  return null
}

export function scan(files, root = 16) {
  const found = []
  for (const [file, text] of files) {
    text.split('\n').forEach((line, i) => {
      if (line.includes('font-floor: svg')) return // a size in the units of an SVG drawing, not CSS px
      // `font-size: x` and the size inside the shorthand `font: 700 x/1 family`
      const decls = [...line.matchAll(/(?:^|[;{\s])font-size\s*:\s*([^;}]+)/g)].concat([...line.matchAll(/(?:^|[;{\s])font\s*:\s*(?:[a-z0-9.]+\s+)*?((?:\d*\.?\d+(?:rem|px)))(?=\/|\s)/g)])
      for (const d of decls) {
        const px = smallest(d[1], root)
        if (px !== null && px < FLOOR) found.push(`${file}:${i + 1}: font-size ${d[1].trim()} is ${+px.toFixed(1)} px (at a root of ${root} px); write max(${FLOOR}px, ${d[1].trim()})`)
      }
    })
  }
  return found
}

function cssFiles(dir) {
  return readdirSync(dir).flatMap((n) => { const p = join(dir, n); return statSync(p).isDirectory() ? cssFiles(p) : p.endsWith('.css') ? [p] : [] })
}

if (process.argv.includes('--self-test')) {
  const bad = scan([['a.css', '.a { font-size: .7rem; }\n.b { font-size: 11px }\n.c { font-size: max(12px, .6rem); }\n.d { font-size: .8rem; }\n.e { font-size: .8rem; }']], 16)
  const smaller = scan([['a.css', '.d { font-size: .8rem; }']], 13.5)
  if (bad.length !== 2 || smaller.length !== 1) { console.error('self-test failed', bad, smaller); process.exit(1) }
  console.log('self-test ok')
} else {
  const root = Number((process.argv.find((a) => a.startsWith('--root=')) ?? "--root=13.5").slice(7))
  const src = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')
  const found = scan(cssFiles(src).map((f) => [relative(src, f), readFileSync(f, 'utf8')]), root)
  if (found.length) { console.error(found.join('\n')); console.error(`\n${found.length} font size(s) under ${FLOOR} px`); process.exit(1) }
  console.log(`no font size under ${FLOOR} px at a root of ${root} px`)
}
