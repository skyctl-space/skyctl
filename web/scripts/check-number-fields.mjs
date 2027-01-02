// A number field follows the APP's language, not the computer's: `<input type="number">` shows the browser's own decimal mark (a comma on a
// German machine in an English page). Use `NumInput` (web/src/components/ui.tsx: a text field with the decimal keyboard, shown and
// parsed with the page's language) or `inputMode="decimal"` with `parseNumber`. A `type="number"` in web/src is refused here.
//
//   node web/scripts/check-number-fields.mjs              check web/src
//   node web/scripts/check-number-fields.mjs --self-test  check the checker
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

const RULES = [
  ['type="number" (use NumInput)', /\btype\s*[=:]\s*\{?\s*['"]number['"]/],
  ['input[type=number] in a stylesheet or selector', /\[\s*type\s*=\s*['"]?number['"]?\s*\]/],
  ['a number formatted in the computer\'s locale (use fmtNumber)', /\bIntl\s*\.\s*NumberFormat\s*\(\s*(undefined\s*)?[,)]|\.toLocaleString\s*\(\s*\)/],
]

export function scan(files) {
  const found = []
  for (const [file, text] of files) {
    text.split('\n').forEach((line, i) => {
      const code = line.replace(/^\s*\/\/.*$/, '')
      for (const [name, re] of RULES) if (re.test(code)) found.push(`${file}:${i + 1}: ${name}: ${line.trim().slice(0, 100)}`)
    })
  }
  return found
}

function walk(dir, out = []) {
  for (const n of readdirSync(dir)) {
    const p = join(dir, n)
    if (statSync(p).isDirectory()) walk(p, out)
    else if (/\.(ts|tsx|js|jsx|mjs|css)$/.test(n)) out.push(p)
  }
  return out
}

if (process.argv.includes('--self-test')) {
  const bad = ['<input type="number" min={1} />', "<input type='number' />", '<input type={"number"} />', "input[type='number'] { width: 4rem }", '.a input[type=number] {}', 'new Intl.NumberFormat().format(n)', 'n.toLocaleString()']
  const ok = ['<NumInput min={1} />', '<input type="text" inputMode="decimal" />', '// type="number" is refused', 'const numbers = 3']
  let fail = 0
  for (const s of bad) if (scan([['x.tsx', s]]).length < 1) { console.error('not caught: ' + s); fail++ }
  for (const s of ok) { const r = scan([['x.tsx', s]]); if (r.length) { console.error('wrongly caught: ' + s + ' ' + r); fail++ } }
  if (fail) process.exit(1)
  console.log('check-number-fields self-test ok')
} else {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')
  const found = scan(walk(root).map((f) => [relative(root, f), readFileSync(f, 'utf8')]))
  if (found.length) {
    console.error(found.join('\n'))
    console.error(`\n${found.length} number field(s) follow the computer's language: use NumInput (web/src/components/ui.tsx), see docs/project/ui-guidelines.md`)
    process.exit(1)
  }
  console.log('no type="number" in web/src')
}
