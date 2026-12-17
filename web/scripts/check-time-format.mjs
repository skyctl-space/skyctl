// Every time of day on screen follows the BROWSER's 12 or 24 hour setting, so it is formatted in one place, web/src/timeofday.ts. A line that
// formats one anywhere else (and would quietly follow the language, or always 24 hours) is refused here.
//
//   node web/scripts/check-time-format.mjs            check web/src
//   node web/scripts/check-time-format.mjs --self-test   check the checker
//
// Hand-made "HH:MM" cannot be told from a duration by its shape; what is caught is its usual source, a Date's hour.
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

const HOME = 'timeofday.ts'
const RULES = [
  ['toLocaleTimeString / toTimeString', /\b(toLocaleTimeString|toTimeString)\b/],
  ['toLocaleString', /\btoLocaleString\s*\(/],
  ['Intl.DateTimeFormat', /\bIntl\s*\.\s*DateTimeFormat\b(?!\(\)\.resolvedOptions\(\)\.timeZone)/],
  ['hour12 / hourCycle', /\b(hour12|hourCycle)\s*:/],
  ['getHours', /\bget(UTC)?Hours\s*\(/],
]
// a line that reads an hour without showing it: [file, text of the line, reason]
const ALLOW = [
  ['components/FileManager.tsx', 'getHours() === hour', 'filters the files of one hour'],
  ['components/FileManager.tsx', 'const h = new Date(e.modified! * 1000).getHours()', 'counts the files of each hour; the chip is formatted with serverTime'],
]

export function scan(files, allow = ALLOW) {
  const found = []
  const used = new Set()
  for (const [file, text] of files) {
    if (file === HOME) continue
    text.split('\n').forEach((line, i) => {
      const code = line.replace(/\/\/.*$/, '')
      for (const [name, re] of RULES) {
        if (!re.test(code)) continue
        const a = allow.findIndex(([f, part]) => f === file && line.includes(part))
        if (a >= 0) { used.add(a); continue }
        found.push(`${file}:${i + 1}: ${name}: ${line.trim().slice(0, 100)}`)
      }
    })
  }
  allow.forEach(([f, part], i) => { if (!used.has(i)) found.push(`allow-list entry for ${f} (${part}) matches nothing: remove it`) })
  return found
}

function walk(dir, out = []) {
  for (const n of readdirSync(dir)) {
    const p = join(dir, n)
    if (statSync(p).isDirectory()) walk(p, out)
    else if (/\.(ts|tsx|js|jsx|mjs)$/.test(n)) out.push(p)
  }
  return out
}

if (process.argv.includes('--self-test')) {
  const bad = ['d.toLocaleTimeString()', 'd.toLocaleString([], o)', "new Intl.DateTimeFormat(undefined, { hour: '2-digit' })", '{ hour12: false }', '`${d.getHours()}:00`', 'd.getUTCHours()', 'd.toTimeString()']
  const ok = ['// toLocaleTimeString in a comment', 'formatTime(d)', 'Intl.DateTimeFormat().resolvedOptions().timeZone']
  let fail = 0
  for (const s of bad) if (scan([['x.ts', s]], []).length !== 1) { console.error('not caught: ' + s); fail++ }
  for (const s of ok) { const r = scan([['x.ts', s]], []); if (r.length) { console.error('wrongly caught: ' + s + ' ' + r); fail++ } }
  if (scan([[HOME, 'd.toLocaleTimeString()']], []).length) { console.error('the helper itself was caught'); fail++ }
  if (scan([['a.ts', 'ok']], [['a.ts', 'x.getHours()', 'r']]).length !== 1) { console.error('a stale allow-list entry passed'); fail++ }
  if (fail) process.exit(1)
  console.log('time format check: self-test ok')
} else {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')
  const found = scan(walk(root).map((p) => [relative(root, p), readFileSync(p, 'utf8')]))
  if (found.length) {
    console.error(`A time of day formatted outside web/src/${HOME}: use formatTime (or serverTime), so it follows the browser's 12/24 hour setting.\n` + found.join('\n'))
    process.exit(1)
  }
  console.log('time format check: ok')
}
