#!/usr/bin/env node
// The translation check (ADR 0053, docs/project/translating.md). Run by CI in the unit job; run it before a commit that adds or renames a string.
//
//   node web/scripts/check-i18n.mjs            check (exit 1 on a problem)
//   node web/scripts/check-i18n.mjs --sync     copy the server's catalog (crates/server/data/messages.en.json) into en.json as `srv.*`
//   node web/scripts/check-i18n.mjs --prune    remove the keys of en.json that nothing refers to
//
// What it checks:
//  1. every key the code uses (t('..'), tx, rich, <T k=..>, and any quoted string that is a key of en) exists in en.json, or is derived from
//     the tour and the glossary (src/i18n/contentKeys.mjs);
//  2. no language file has a key that en lacks (a plural variant `key_one` needs `key` or `key_other` or the same variant in en);
//  3. every translation has the same named {parameters} as the English of the same key (a plural variant is compared with the same variant
//     in en, else with its `_other`, else the bare key), keeps its numbers and its units (MB, ms, px, %, degrees), and the same <b>/<code> tags;
//  4. `srv.*` in en.json is the server's catalog, word for word;
//  5. no language file, en included, writes a key twice (JSON.parse would keep the last value without a word).
// Not an error: an en key nothing refers to (listed; --prune removes it), a key a language has not translated yet (counted).
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { contentEntries } from '../src/i18n/contentKeys.mjs'

const here = path.dirname(fileURLToPath(import.meta.url))
const SRC = path.join(here, '..', 'src')
const I18N = path.join(SRC, 'i18n')
const CATALOG = path.join(here, '..', '..', 'crates', 'server', 'data', 'messages.en.json')
export const LANGS = ['es', 'fr']
const UNITS = ['MB', 'GB', 'kB', 'KB', 'TB', 'ms', 'µs', 'px', 'fps', 'Hz', 'MHz', 'dB', 'ADU', 'Mbit/s', '%', '°', '″', '′']
const PLURAL = /_(zero|one|two|few|many|other)$/

const readJson = (p) => JSON.parse(fs.readFileSync(p, 'utf8'))

export const paramsOf = (s) => [...new Set([...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1].replace(/_(the|The)$/, "")))].sort()
const tagsOf = (s) => [...s.matchAll(/<\/?(b|strong|i|em|code|kbd|br)\s*\/?>/g)].map((m) => m[0].replace(/\s/g, '')).sort()
// a thousands group is written "65,536" in English and "65 536" (no-break space) in French and "65.536" in Spanish: all are 65536
const ungroup = (s) => s.replace(/(?<![\d.,])([1-9]\d{0,2})[.,\u00a0\u202f](\d{3})(?!\d)/g, '$1$2')
const numbersOf = (s) => [...ungroup(s.replace(/\{\w+\}/g, '')).matchAll(/\d+(?:[.,]\d+)?/g)].map((m) => m[0].replace(',', '.')).sort()
const unitCount = (s, u) => {
  const esc = u.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')
  return (s.replace(/\{\w+\}/g, '').match(new RegExp(/[A-Za-z]/.test(u[0]) ? `(?<![A-Za-z])${esc}(?![A-Za-z])` : esc, 'g')) ?? []).length
}

/** Keys written twice in a flat catalog: JSON.parse keeps the last value without a word. Every string is consumed whole, so a colon inside a
 * text is never read as a key. */
export function duplicateKeys(text) {
  const seen = new Set()
  const out = new Set()
  for (const m of text.matchAll(/("(?:[^"\\]|\\.)*")(\s*:)?/g)) {
    if (!m[2]) continue
    const k = JSON.parse(m[1])
    if (seen.has(k)) out.add(k)
    seen.add(k)
  }
  return [...out]
}

/** Problems of one translation against its English text (an empty list is fine). */
export function compareText(en, tr) {
  const out = []
  const pe = paramsOf(en), pt = paramsOf(tr)
  if (pe.join() !== pt.join()) out.push(`parameters {${pt.join(', ')}} differ from English {${pe.join(', ')}}`)
  const te = tagsOf(en), tt = tagsOf(tr)
  if (te.join() !== tt.join()) out.push(`markup differs (English ${te.join(' ') || 'none'}, here ${tt.join(' ') || 'none'})`)
  const ne = numbersOf(en), nt = numbersOf(tr)
  if (ne.join() !== nt.join()) out.push(`numbers differ (English ${ne.join(' ') || 'none'}, here ${nt.join(' ') || 'none'})`)
  for (const u of UNITS) if (unitCount(en, u) !== unitCount(tr, u)) out.push(`the unit ${u} appears ${unitCount(tr, u)} times, English ${unitCount(en, u)}`)
  return out
}

/** The English text a translation key is compared with: the same plural variant, else `_other`, else the bare key. */
export function englishFor(en, key) {
  if (key in en) return en[key]
  const m = PLURAL.exec(key)
  if (m) {
    const base = key.slice(0, -m[0].length)
    return en[`${base}_other`] ?? en[base]
  }
  return en[`${key}_other`] ?? en[`${key}_one`]
}

function listFiles(dir) {
  const out = []
  for (const f of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, f.name)
    if (f.isDirectory()) out.push(...listFiles(p))
    else if (dir === I18N && f.name !== 'LanguageSwitch.tsx') continue // the layer itself has only examples in its comments
    else if (/\.tsx?$/.test(f.name) && !f.name.endsWith('.d.ts')) out.push(p)
  }
  return out
}

/** Keys used by static calls, and every quoted string in src that has the shape of a key (for the keys held in data: HINTS, WHY ...). */
export function scanSources() {
  const called = new Map() // key -> first place
  const quoted = new Set()
  for (const f of listFiles(SRC)) {
    const text = fs.readFileSync(f, 'utf8')
    const rel = path.relative(SRC, f)
    for (const m of text.matchAll(/(?<![\w.])(?:t|tx|rich|tr)\(\s*['"]([a-z0-9_]+(?:\.[a-z0-9_]+)+)['"]/g)) if (!called.has(m[1])) called.set(m[1], rel)
    for (const m of text.matchAll(/<T\s+k=["']([a-z0-9_.]+)["']/g)) if (!called.has(m[1])) called.set(m[1], rel)
    for (const m of text.matchAll(/['"`]([a-z0-9_]+(?:\.[a-z0-9_]+)+)['"`]/g)) quoted.add(m[1])
  }
  return { called, quoted }
}

function main() {
  const sync = process.argv.includes('--sync')
  const prune = process.argv.includes('--prune')
  const enPath = path.join(I18N, 'en.json')
  // 0. no key twice, checked before --sync or --prune rewrites a file (rewriting would drop one value unnoticed)
  const twice = ['en', ...LANGS].flatMap((lang) => duplicateKeys(fs.readFileSync(path.join(I18N, `${lang}.json`), 'utf8')).map((k) => `${lang}.json: ${k} is written twice: keep one`))
  if (twice.length) {
    console.error(`\n${twice.length} problem(s):\n  ` + twice.join('\n  '))
    process.exit(1)
  }
  let en = readJson(enPath)
  const catalog = readJson(CATALOG)
  const content = contentEntries(readJson(path.join(SRC, 'content', 'tour.json')), readJson(path.join(SRC, 'content', 'glossary.json')))
  const problems = []

  // 4. the server's catalog
  const catKey = (k) => (k.startsWith("term.") ? k : `srv.${k}`) // a term is `term.<id>` in every file, the server's messages are `srv.<key>`
  const srv = Object.fromEntries(Object.entries(catalog).map(([k, v]) => [catKey(k), v]))
  if (sync) {
    en = Object.fromEntries(Object.entries(en).filter(([k]) => !k.startsWith('srv.')))
    Object.assign(en, srv)
    fs.writeFileSync(enPath, JSON.stringify(Object.fromEntries(Object.entries(en).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))), null, 2) + '\n')
    en = readJson(enPath)
    console.log(`synced ${Object.keys(srv).length} server messages into en.json`)
  }
  for (const [k, v] of Object.entries(srv)) if (en[k] !== v) problems.push(`en.json: ${k} is not the server's text: run  node web/scripts/check-i18n.mjs --sync`)
  for (const k of Object.keys(en)) if (k.startsWith('srv.') && !(k in srv)) problems.push(`en.json: ${k} is not in the server's catalog: run  node web/scripts/check-i18n.mjs --sync`)

  const all = { ...en, ...content }

  // 1. keys used exist
  const { called, quoted } = scanSources()
  const exists = (k) => k in all || `${k}_other` in all || `${k}_one` in all
  for (const [k, where] of called) if (!exists(k)) problems.push(`${where}: the key ${k} is not in en.json`)
  // settings keys (`ui.tab`, `hud.opacity`) are strings of the same shape: not keys of en
  const namespaces = new Set(Object.keys(en).map((k) => k.split('.')[0]).filter((n) => n !== 'ui' && n !== 'hud'))
  for (const k of quoted) if (namespaces.has(k.split('.')[0]) && !exists(k) && !called.has(k) && !/\.(tsx?|json|mjs|css|svg|png)$/.test(k)) problems.push(`a string "${k}" in src looks like a key of en.json and is not one`)

  // unused
  const refs = new Set([...called.keys(), ...quoted])
  const unused = Object.keys(en).filter((k) => !k.startsWith('srv.') && !k.startsWith('control.') && !(k in srv) && !refs.has(k) && !refs.has(k.replace(PLURAL, '')))
  if (prune && unused.length) {
    for (const k of unused) delete en[k]
    fs.writeFileSync(enPath, JSON.stringify(en, null, 2) + '\n')
    console.log(`pruned ${unused.length} unused keys`)
  } else if (unused.length) console.log(`note: ${unused.length} keys of en.json are not referred to (node web/scripts/check-i18n.mjs --prune removes them)${process.env.VERBOSE ? ':\n  ' + unused.join('\n  ') : ''}`)

  // 2 and 3. languages
  const total = Object.keys(all).filter((k) => !PLURAL.test(k)).length
  for (const lang of LANGS) {
    const file = path.join(I18N, `${lang}.json`)
    const d = readJson(file)
    let done = 0
    for (const [k, v] of Object.entries(d)) {
      const e = englishFor(all, k)
      if (e === undefined) { problems.push(`${lang}.json: ${k} is not a key of en.json`); continue }
      if (typeof v !== 'string') { problems.push(`${lang}.json: ${k} is not a string`); continue }
      if (v === '') continue // empty means not translated yet: the English shows
      done++
      for (const p of compareText(e, v)) problems.push(`${lang}.json: ${k}: ${p}`)
    }
    // terms: a language that has started on them has every one (its bare form; `term.<id>.the` is optional, the bare word then), because a sentence
    // with `{body_the}` is translated for ALL the words the server may send; a language with none yet shows the English words, as before they existed
    const bare = (o) => Object.keys(o).filter((k) => /^term\.[A-Za-z0-9_]+$/.test(k))
    if (bare(d).length) for (const k of bare(srv)) if (!d[k]) problems.push(`${lang}.json: the term ${k} has no form (a language that has terms needs every one of en.json's)`)
    console.log(`${lang}: ${done} of ${total} texts translated`)
  }

  // every deep-sky panel whose title is made from its id (`deepsky.p_<id>`) has that key in en.json
  const panelsSrc = path.join(path.dirname(I18N), 'deepsky', 'panels.tsx')
  if (fs.existsSync(panelsSrc)) {
    for (const m of fs.readFileSync(panelsSrc, 'utf8').matchAll(/\bpanel\('([a-z_0-9]+)'/g)) if (!(`deepsky.p_${m[1]}` in en)) problems.push(`en.json: the panel ds.${m[1]} has no title key deepsky.p_${m[1]}`)
  }

  if (problems.length) {
    console.error(`\n${problems.length} problem(s):\n  ` + problems.join('\n  '))
    process.exit(1)
  }
  console.log(`i18n check: ${Object.keys(en).length} keys in en.json (${Object.keys(content).length} more from the tour and the glossary), no problem`)
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main()
