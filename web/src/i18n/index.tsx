import { Fragment, ReactNode, useSyncExternalStore } from 'react'
import en from './en.json' with { type: 'json' }
import tourData from '../content/tour.json' with { type: 'json' }
import glossaryData from '../content/glossary.json' with { type: 'json' }
import { contentEntries } from './contentKeys.mjs'
import { detectLanguage as detect, formatNumber, interpolate as fill, Lang, Params, resolve, termResolver } from './core'
import { formatTime, serverTime } from '../timeofday'

/**
 * The translation layer (ADR 0053): a key to a string, named `{params}`, plurals by `Intl.PluralRules`, English as the source and the
 * fallback. Keys are stable names (`more.site.latitude`), never the English sentence. See docs/project/translating.md.
 */
export type { Lang, Params }
export type Pref = 'auto' | Lang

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
  return detect(list)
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

/** The raw string for a key: the language's own (plural variant first), else English. */
const lookup = (key: string, params?: Params) => resolve(lang, dicts[lang], EN, key, params)

function warnMissing(key: string) {
  if (!import.meta.env?.DEV || warned.has(`${lang}:${key}`)) return
  warned.add(`${lang}:${key}`)
  console.warn(`[i18n] no ${lang} text for "${key}"`)
}

/** A number in the language's decimal separator, with no grouping (English reads as it always did). */
export function fmtNumber(n: number, opts?: Intl.NumberFormatOptions): string {
  return formatNumber(lang, n, opts)
}

/** A clock time in the language's words and the browser's 12 or 24 hour clock. */
export function fmtTime(d: Date, opts?: Intl.DateTimeFormatOptions): string {
  return formatTime(d, opts, lang === 'qps' ? 'en' : lang)
}

export function fmtDate(d: Date, opts: Intl.DateTimeFormatOptions = { dateStyle: 'medium' }): string {
  return d.toLocaleDateString(lang === 'qps' ? 'en' : lang, opts)
}

export const interpolate = (text: string, params?: Params): string => fill(lang, text, params, termResolver(dicts[lang], EN))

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
  return nameShim(trRaw(key, params, text))
}

/**
 * SHIM (removed with server PR D, which rewrites the server's texts): the server still says "press Hold position"; the button is called Guiding now
 * . This is the one place a server text is turned into a screen text, so the one place that maps the old phrase.
 */
const nameShim = (text: string): string => text.replace(/\bpress Hold position\b/g, 'press Start guiding').replace(/\bHold position\b/g, 'Start guiding')

function trRaw(key: string | null | undefined, params: Params | null | undefined, text: string): string {
  // a time the server wrote into a message ("the calibration from 2026-12-12 21:04") follows the browser's clock too
  if (typeof params?.when === 'string') {
    const when = serverTime(params.when)
    text = text.replace(params.when, when)
    params = { ...params, when }
  }
  if (key && lang !== 'en') {
    const r = lookup(`srv.${key}`, params ?? undefined)
    if (r && (r.own || lang === 'qps')) return interpolate(r.text, params ?? undefined)
  }
  return text
}

/**
 * The label of a camera control (`status.camera.controls`): the language's `control.<id>` when it has one, else the label the driver sent (an id the
 * page does not know, such as a driver's own or the simulator's, and English itself, keep the driver's words, with whatever it put in them).
 */
export function controlLabel(id: string, label: string): string {
  if (lang === 'en') return label
  const r = lookup(`control.${id}`)
  return r && (r.own || lang === 'qps') ? interpolate(r.text) : label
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
