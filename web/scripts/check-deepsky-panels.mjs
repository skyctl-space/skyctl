// Every panel registered in web/src/deepsky/panels.tsx has one row in docs/project/deep-sky/panels.md with a status, and a panel the list calls built or
// is registered: the list is how we know what is ready. A registered panel is on simulators or on hardware; one still to come is "not started" and not
// registered.
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..')
const STATUS = ['not started', 'on simulators', 'on hardware']
const source = (f) => readFileSync(join(root, f), 'utf8')
const registered = [
  ...[...source('web/src/deepsky/panels.tsx').matchAll(/^\s*panel\('([a-z_]+)'/gm)].map((m) => `ds.${m[1]}`),
  // the fleet's own panel is registered only when the box says the fleet is on
  ...[...source('web/src/fleet/register.tsx').matchAll(/registerPanel\(\{ id: '(ds\.[a-z_]+)'/g)].map((m) => m[1]),
]
const listed = new Map()
const problems = []
for (const line of readFileSync(join(root, 'docs/project/deep-sky/panels.md'), 'utf8').split('\n')) {
  const cells = line.split('|').map((c) => c.trim())
  const id = /^`(ds\.[a-z_]+)`$/.exec(cells[1] ?? '')?.[1]
  if (!id) continue
  if (listed.has(id)) problems.push(`${id}: listed twice`)
  listed.set(id, cells[9])
}
if (!registered.length) problems.push('no registered panel found in panels.tsx')
for (const id of registered) {
  const status = listed.get(id)
  if (status === undefined) problems.push(`${id}: registered, not in docs/project/deep-sky/panels.md`)
  else if (!STATUS.slice(1).includes(status)) problems.push(`${id}: a registered panel's status is one of ${STATUS.slice(1).join(', ')}, not "${status}"`)
}
for (const [id, status] of listed) if (!registered.includes(id) && status !== 'not started') problems.push(`${id}: listed as "${status}" and not registered`)
// the "?" of the header: a built panel (on simulators or on hardware) has its help text, one key each, and the run bar and the Check have theirs
const en = JSON.parse(readFileSync(join(root, 'web/src/i18n/en.json'), 'utf8'))
for (const [id, status] of listed) {
  if (!registered.includes(id)) continue
  if (!en[`help.panel.${id.slice(3)}`]) problems.push(`${id}: registered, and no help text help.panel.${id.slice(3)} in en.json (the "?" of the header)`)
}
for (const k of ['runbar', 'check']) if (!en[`help.panel.${k}`]) problems.push(`help.panel.${k} is missing from en.json`)
if (problems.length) {
  console.error(problems.join('\n'))
  process.exit(1)
}
console.log(`deep-sky panel list ok (${registered.length} panels)`)
