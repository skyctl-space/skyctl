// Deep-sky UX rules (docs/project/ui-guidelines.md, "Deep-sky UX rules"): the checks that can be made from the texts alone, without a browser.
// WARN-ONLY: lists the violations and exits 0 unless --strict. `--write` rewrites docs/project/ui-rules-violations.md. Not in CI yet.
// Rule 1 (one verb table) and rule 2 (one task, one name): a banned spelling of a table word. Rule 4: a reason that names a "tab", or "Devices" as a place.
// Rule 6: "coming soon" and "later" on a deep-sky screen. The control budget (rule 7) needs the Playwright count and is not here.
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..')
const en = JSON.parse(readFileSync(join(root, 'web/src/i18n/en.json'), 'utf8'))
// the deep-sky areas of the catalog
const scope = /^(deepsky|runbar|polarrun|seq)\./
const rules = [
  ['1 verb table', /\b(Start the plan|Add to plan|Use as target|Add from search|Save \d+ frames|Stop the plan|Cancel the run)\b/i, 'use the word of the verb table'],
  ['2 one name', /\b(focus loop|Autofocus on stars|auto-focus|polar align\b|polar check)/i, 'Autofocus / Polar alignment'],
  ['4 a real place', /\b(the (Track|Camera|Aim|Focus|Record) tab|in Devices|Open in Files)\b/i, 'name a rail destination, an Equipment row or a Settings section'],
  ['6 only what works', /\b(coming soon|later)\b/i, 'nothing "coming soon" on screen'],
  ['6 deep-sky words', /\b(Video mode|Still mode|\d+ ?ms\b|Sun profile)\b/, 'no Sun, Video/Still or ms in deep sky'],
]
const found = []
for (const [key, text] of Object.entries(en)) {
  if (!scope.test(key) || typeof text !== 'string') continue
  for (const [rule, re, hint] of rules) if (re.test(text)) found.push({ rule, key, text, hint })
}
found.sort((a, b) => a.rule.localeCompare(b.rule) || a.key.localeCompare(b.key))
const lines = ['# Deep-sky UX rules: violations today', '', `Made by \`node web/scripts/check-ui-rules.mjs --write\` (warn-only; ${found.length} found). Rules: [ui-guidelines.md](ui-guidelines.md), "Deep-sky UX rules".`, '']
let last = ''
for (const f of found) {
  if (f.rule !== last) lines.push('', `## Rule ${f.rule} (${f.hint})`, '')
  last = f.rule
  lines.push(`- \`${f.key}\`: ${f.text}`)
}
if (process.argv.includes('--write')) writeFileSync(join(root, 'docs/project/ui-rules-violations.md'), lines.join('\n') + '\n')
for (const f of found) console.log(`warn rule ${f.rule}: ${f.key}: ${f.text}`)
console.log(`check-ui-rules: ${found.length} violation(s) (warn-only)`)
process.exit(process.argv.includes('--strict') && found.length ? 1 : 0)
