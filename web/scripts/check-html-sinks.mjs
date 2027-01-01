// No HTML sink in web/src (ADR 0070, rule T2): a name or a note that somebody else wrote must only ever be text. The page's script is the
// one thing that may POST /api/mount/goto, so a line that turns a string into markup or into code is refused here, before it is a hole.
//
//   node web/scripts/check-html-sinks.mjs            check web/src
//   node web/scripts/check-html-sinks.mjs --self-test   check the checker (fixtures below)
//
// A line that needs one anyway is listed in ALLOW with the file, the exact sink and the reason; the reason says why no person's text can
// reach it. An allow-list entry that no longer matches anything is itself an error, so the list cannot rot.
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, relative, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

const SINKS = [
  ['dangerouslySetInnerHTML', /dangerouslySetInnerHTML/],
  ['innerHTML', /\binnerHTML\b/],
  ['outerHTML', /\bouterHTML\b/],
  ['insertAdjacentHTML', /\binsertAdjacentHTML\b/],
  ['document.write', /\bdocument\s*\.\s*write(ln)?\s*\(/],
  ['srcdoc', /\bsrcdoc\b/],
  ['eval', /(^|[^.\w])eval\s*\(/],
  ['new Function', /\bnew\s+Function\s*\(/],
  ['setTimeout with a string', /\bset(Timeout|Interval)\s*\(\s*['"`]/],
  ['createContextualFragment', /\bcreateContextualFragment\b/],
  ['javascript: URL', /['"`]\s*javascript:/i],
  // sky security F18: release 1 has no service worker (it would hold an old page and could answer /api from a cache)
  ['service worker', /\bserviceWorker\b|\bnavigator\.serviceWorker\b/],
]

// { file (relative to web/src), sink, reason }. Empty today: nothing in the app needs one.
export const ALLOW = []

export function scan(files, allow = ALLOW) {
  const found = []
  const used = new Set()
  for (const [file, text] of files) {
    text.split('\n').forEach((line, i) => {
      const code = line.replace(/\/\/.*$/, '') // a comment may name a sink
      for (const [name, re] of SINKS) {
        if (!re.test(code)) continue
        const a = allow.findIndex(x => x.file === file && x.sink === name)
        if (a >= 0) { used.add(a); continue }
        found.push(`${file}:${i + 1}: ${name}: ${line.trim().slice(0, 100)}`)
      }
    })
  }
  allow.forEach((x, i) => { if (!used.has(i)) found.push(`allow-list entry for ${x.file} (${x.sink}) matches nothing: remove it`) })
  return found
}

function walk(dir, out = []) {
  for (const n of readdirSync(dir)) {
    const p = join(dir, n)
    if (statSync(p).isDirectory()) walk(p, out)
    else if (/\.(ts|tsx|js|jsx|mjs|html)$/.test(n)) out.push(p)
  }
  return out
}

if (process.argv.includes('--self-test')) {
  const bad = ['navigator.serviceWorker.register("/sw.js")', 'el.innerHTML = name', '<div dangerouslySetInnerHTML={{ __html: x }} />', 'a.insertAdjacentHTML("beforeend", x)', 'document.write(x)', 'eval(x)', 'new Function("return 1")', "setTimeout('go()', 5)", 'iframe.srcdoc = x', "const u = 'javascript:alert(1)'"]
  const ok = ['const t = 1 // innerHTML in a comment', 'el.textContent = name', 'const retrieval = 1', 'obj.eval2()']
  let fail = 0
  for (const s of bad) if (scan([['x.ts', s]], []).length !== 1) { console.error('not caught: ' + s); fail++ }
  for (const s of ok) { const r = scan([['x.ts', s]], []); if (r.length) { console.error('wrongly caught: ' + s + ' ' + r); fail++ } }
  if (scan([['a.ts', 'el.innerHTML = 1']], [{ file: 'a.ts', sink: 'innerHTML', reason: 'x' }]).length) { console.error('allow-list ignored'); fail++ }
  if (scan([['a.ts', 'ok']], [{ file: 'a.ts', sink: 'innerHTML', reason: 'x' }]).length !== 1) { console.error('a stale allow-list entry passed'); fail++ }
  if (fail) process.exit(1)
  console.log('html sink check: self-test ok')
} else {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')
  const files = walk(root).map(p => [relative(root, p), readFileSync(p, 'utf8')])
  const found = scan(files)
  if (found.length) {
    console.error('HTML sinks in web/src (ADR 0070): text that somebody else wrote must only be shown as text.\n' + found.join('\n'))
    process.exit(1)
  }
  console.log(`html sink check: ${files.length} files, no sink`)
}
