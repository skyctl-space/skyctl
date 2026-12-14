import { Fragment, ReactNode, useSyncExternalStore } from 'react'
import en from './en.json'
import tourData from '../content/tour.json'
import glossaryData from '../content/glossary.json'
import { contentEntries } from './contentKeys.mjs'

/**
 * The translation layer (ADR 0052): a key to a string, named `{params}`, plurals by `Intl.PluralRules`, English as the source and the
 * fallback. Keys are stable names (`more.site.latitude`), never the English sentence. See docs/project/translating.md.
 */
export type Lang = 'en' | 'es' | 'fr' | 'qps'
export type Pref = 'auto' | Lang
export type Params = Record<string, string | number | null | undefined>

/** The languages offered, with their own name (a reader who cannot read English must find theirs). `qps` is the pseudo-locale and is never listed. */
export const LANGUAGES: { id: Exclude<Lang, 'qps'>; name: string }[] = [
  { id: 'en', name: 'English' },
  { id: 'es', name: 'Español' },
  { id: 'fr', name: 'Français' },
]

const STORE_KEY = 'rf-lang'
// the tour and the glossary keep their English in content/*.json (the manual's generator reads it too); the keys are derived (contentKeys.mjs)
const EN: Record<string, string> = { ...(en as Record<string, string>), ...contentEntries(tourData, glossaryData) }
const dicts: Partial<Record<Lang, Record<string, string>>> = { en: EN }
const warned = new Set<string>()
const listeners = new Set<() => void>()

function stored(): Pref {
  try {
    const v = localStorage.getItem(STORE_KEY)
    if (v === 'en' || v === 'es' || v === 'fr' || v === 'qps' || v === 'auto') return v
  } catch { /* storage blocked: the default */ }
  return 'auto'
}

/** The first of the browser's languages that we have, English otherwise. */
export function detectLanguage(list: readonly string[] = typeof navigator !== 'undefined' ? (navigator.languages?.length ? navigator.languages : [navigator.language]) : []): Lang {
  for (const l of list) {
    const base = (l || '').toLowerCase().split('-')[0]
    if (base === 'es' || base === 'fr' || base === 'en') return base
  }
  return 'en'
}

let pref: Pref = stored()
let lang: Lang = pref === 'auto' ? detectLanguage() : pref
let version = 0

export const currentLanguage = () => lang
export const languagePref = () => pref

async function load(l: Lang): Promise<void> {
  if (dicts[l] || l === 'qps' || l === 'en') return
  try {
    dicts[l] = (await (l === 'es' ? import('./es.json') : import('./fr.json'))).default as Record<string, string>
  } catch (e) {
    console.warn(`[i18n] the ${l} file could not be loaded; English is used`, e)
    dicts[l] = {}
  }
}

function setHtmlLang() {
  if (typeof document !== 'undefined') document.documentElement.lang = lang === 'qps' ? 'en' : lang
}

/** Loads the chosen language before the first render (main.tsx), so nothing flashes in English. */
export async function initLanguage(): Promise<void> {
  await load(lang)
  setHtmlLang()
}

/** Chooses a language (or `auto`), keeps it in the browser and renders the page again. */
export async function setLanguage(next: Pref): Promise<void> {
  const l: Lang = next === 'auto' ? detectLanguage() : next
  await load(l)
  pref = next
  lang = l
  try { localStorage.setItem(STORE_KEY, next) } catch { /* not kept: still applied */ }
  setHtmlLang()
  version++
  listeners.forEach((f) => f())
}

/** Subscribes a component (the root) to language changes: when it changes the whole tree renders again. */
export function useLanguage(): { lang: Lang; pref: Pref; setPref: (p: Pref) => Promise<void> } {
  useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => version)
  return { lang, pref, setPref: setLanguage }
}

/** Makes the letters accented and the text about 40 % longer, keeping `{params}` and `*marks*`: the pseudo-locale for the layout tests. */
export function pseudo(s: string): string {
  const map: Record<string, string> = { a: 'á', e: 'é', i: 'í', o: 'ö', u: 'ü', c: 'ç', n: 'ñ', y: 'ý', A: 'Å', E: 'É', I: 'Î', O: 'Ö', U: 'Û' }
  const body = s.replace(/(\{\w+\})|[A-Za-z]/g, (m, p) => (p ? p : map[m] ?? m))
  const extra = Math.ceil(s.replace(/\{\w+\}/g, '').length * 0.4)
  return `${body}${'·'.repeat(Math.min(extra, 60))}`
}

const plurals: Record<string, Intl.PluralRules> = {}
function category(n: number): string {
  const l = lang === 'qps' ? 'en' : lang
  return (plurals[l] ??= new Intl.PluralRules(l)).select(n)
}

/** The raw string for a key: the language's own (plural variant first), else English. */
function lookup(key: string, params?: Params): { text: string; own: boolean } | undefined {
  const cat = params && typeof params.count === 'number' ? category(params.count) : null
  const keys = cat ? [`${key}_${cat}`, `${key}_other`, key] : [key]
  const d = lang === 'en' || lang === 'qps' ? undefined : dicts[lang]
  if (d) for (const k of keys) { if (d[k]) return { text: d[k], own: true } }
  const encat = cat && lang !== 'en' ? new Intl.PluralRules('en').select((params as Params).count as number) : cat
  for (const k of encat ? [`${key}_${encat}`, `${key}_other`, key] : [key]) { if (k in EN) return { text: lang === 'qps' ? pseudo(EN[k]) : EN[k], own: false } }
  return undefined
}

function warnMissing(key: string) {
  if (!import.meta.env?.DEV || warned.has(`${lang}:${key}`)) return
  warned.add(`${lang}:${key}`)
  console.warn(`[i18n] no ${lang} text for "${key}"`)
}

/** `{n}` with a number is written with the language's decimal separator and no grouping (English reads as it always did). */
export function fmtNumber(n: number, opts?: Intl.NumberFormatOptions): string {
  return new Intl.NumberFormat(lang === 'qps' ? 'en' : lang, { useGrouping: false, maximumFractionDigits: 20, ...opts }).format(n)
}

/** A clock time in the language's habit. */
export function fmtTime(d: Date, opts: Intl.DateTimeFormatOptions = { hour: '2-digit', minute: '2-digit' }): string {
  return d.toLocaleTimeString(lang === 'qps' ? 'en' : lang, opts)
}

export function fmtDate(d: Date, opts: Intl.DateTimeFormatOptions = { dateStyle: 'medium' }): string {
  return d.toLocaleDateString(lang === 'qps' ? 'en' : lang, opts)
}

export function interpolate(text: string, params?: Params): string {
  if (!params) return text
  return text.replace(/\{(\w+)\}/g, (m, name: string) => {
    const v = params[name]
    if (v === undefined || v === null) return m
    return typeof v === 'number' ? fmtNumber(v) : String(v)
  })
}

/** The text for a key in the language of the page, `{params}` filled. A key the language lacks gives the English (logged in development), then the key itself. */
export function t(key: string, params?: Params): string {
  const r = lookup(key, params)
  if (!r) { warnMissing(key); return key }
  if (!r.own && lang !== 'en' && lang !== 'qps') warnMissing(key)
  return interpolate(r.text, params)
}

/**
 * A message the server sent: its key and parameters when it has them and the page has the text for the key, else the English `text` the
 * server sent (the fallback, and what an older page or a script reads). The server's keys are under `srv.` in the resource files.
 */
export function tr(key: string | null | undefined, params: Params | null | undefined, text: string): string {
  if (key && lang !== 'en') {
    const r = lookup(`srv.${key}`, params ?? undefined)
    if (r && (r.own || lang === 'qps')) return interpolate(r.text, params ?? undefined)
  }
  return text
}

/** Renders `*term*` marks as italics: the terms that stay in English in a translation (docs/project/translating.md). */
export function marked(text: string): ReactNode {
  const parts = text.split(/\*([^*]+)\*/g)
  if (parts.length === 1) return text
  return <>{parts.map((p, i) => (i % 2 ? <em key={i} lang="en" className="en-term">{p}</em> : <Fragment key={i}>{p}</Fragment>))}</>
}

const TAGS = new Set(['b', 'strong', 'i', 'em', 'code', 'kbd', 'br'])

/**
 * A sentence with a little markup, as nodes: `<b>..</b>`, `<code>..</code>`, `<em>`, `<i>`, `<kbd>`, `<br/>` and `*term*` (italic English term). The
 * parameters are put into the text pieces only, never parsed as markup. A sentence that holds a button or a link is split into keys instead.
 */
export function rich(key: string, params?: Params): ReactNode {
  const r = lookup(key, params)
  if (!r) { warnMissing(key); return key }
  if (!r.own && lang !== 'en' && lang !== 'qps') warnMissing(key)
  const out: ReactNode[] = []
  const stack: { tag: string; kids: ReactNode[] }[] = [{ tag: '', kids: out }]
  const top = () => stack[stack.length - 1].kids
  let n = 0
  const re = /<(\/?)([a-z]+)\s*(\/?)>/g
  let last = 0
  let m: RegExpExecArray | null
  const text = (s: string) => { if (s) top().push(<Fragment key={n++}>{marked(interpolate(s, params))}</Fragment>) }
  while ((m = re.exec(r.text))) {
    if (!TAGS.has(m[2])) continue
    text(r.text.slice(last, m.index))
    last = re.lastIndex
    if (m[2] === 'br' || m[3]) { top().push(<br key={n++} />); continue }
    if (!m[1]) { stack.push({ tag: m[2], kids: [] }); continue }
    if (stack.length > 1 && stack[stack.length - 1].tag === m[2]) {
      const done = stack.pop()!
      const El = done.tag as 'b'
      top().push(<El key={n++}>{done.kids}</El>)
    }
  }
  text(r.text.slice(last))
  while (stack.length > 1) { const d = stack.pop()!; top().push(...d.kids) }
  return <>{out}</>
}

/** The text of a key with its `*terms*` in italics, for a place that shows nodes (a label that is plain text uses `t`). */
export function T({ k, p }: { k: string; p?: Params }) {
  return <>{marked(t(k, p))}</>
}

/** A word that stays in English inside a translated sentence, in italics where the language has no word of its own. */
export function En({ children }: { children: ReactNode }) {
  return <em lang="en" className="en-term">{children}</em>
}
