// Prints the browser tests that needed a retry (Playwright marks them "flaky") from the JSON report, as a GitHub job summary and as warnings in the log.
//   node scripts/flaky-summary.mjs test-results/report.json [shard label]
// A test that failed and then passed on a retry is a bug in the test or in the app: it is listed here so that it is seen and fixed, never ignored.
// Exit status is always 0; the test step itself decides pass or fail.
import fs from 'node:fs'

const [file = 'test-results/report.json', label = ''] = process.argv.slice(2)
if (!fs.existsSync(file)) { console.log(`no report at ${file}`); process.exit(0) }
const report = JSON.parse(fs.readFileSync(file, 'utf8'))

const flaky = []
const failed = []
const walk = (suite, path) => {
  const here = suite.title && !suite.title.endsWith('.ts') ? [...path, suite.title] : path
  for (const spec of suite.specs ?? []) {
    for (const t of spec.tests ?? []) {
      const name = [...here, spec.title].join(' › ')
      const attempts = (t.results ?? []).map((r) => r.status)
      const row = { project: t.projectName, name, file: spec.file, line: spec.line, attempts, errors: (t.results ?? []).flatMap((r) => (r.errors ?? []).map((e) => (e.message ?? '').split('\n')[0].replace(/\u001b\[[0-9;]*m/g, ''))).slice(0, 2) }
      if (t.status === 'flaky') flaky.push(row)
      else if (t.status === 'unexpected') failed.push(row)
    }
  }
  for (const s of suite.suites ?? []) walk(s, here)
}
for (const s of report.suites ?? []) walk(s, [])

const out = []
if (flaky.length) {
  out.push(`### Flaky browser tests${label ? ` (${label})` : ''}: failed, then passed on a retry`, '')
  for (const f of flaky) out.push(`- [${f.project}] ${f.file}:${f.line} ${f.name} (${f.attempts.join(', ')})${f.errors[0] ? ` - ${f.errors[0].slice(0, 160)}` : ''}`)
  out.push('', 'A flaky test is a bug in the test or in the app: see docs/project/development.md, "Flaky tests: the rules".')
}
for (const f of flaky) console.log(`::warning title=Flaky browser test::[${f.project}] ${f.file}:${f.line} ${f.name}`)
console.log(flaky.length ? out.join('\n') : `No browser test needed a retry${failed.length ? ` (${failed.length} failed)` : ''}.`)
if (flaky.length && process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, out.join('\n') + '\n\n')
