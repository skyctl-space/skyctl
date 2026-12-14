// The pure part of the translation layer (no React, no JSON, no browser): what the unit tests and the page share. See index.tsx and ADR 0052.
export type Lang = 'en' | 'es' | 'fr' | 'qps'
export type Params = Record<string, string | number | null | undefined>
type Dict = Record<string, string>

/** The first of the browser's languages that we have, English otherwise (`es-MX` is Spanish). */
export function detectLanguage(list: readonly string[]): Lang {
  for (const l of list) {
    const base = (l || '').toLowerCase().split('-')[0]
    if (base === 'es' || base === 'fr' || base === 'en') return base
  }
  return 'en'
}

/** A number as a parameter: the language's decimal separator and no grouping (English then reads as it always did). */
export function formatNumber(lang: Lang, n: number, opts?: Intl.NumberFormatOptions): string {
  return new Intl.NumberFormat(lang === 'qps' ? 'en' : lang, { useGrouping: false, maximumFractionDigits: 20, ...opts }).format(n)
}

/** Fills the `{name}` parameters of a text. A number is formatted for the language, a string goes in as it is, a missing parameter stays visible. */
export function interpolate(lang: Lang, text: string, params?: Params): string {
  if (!params) return text
  return text.replace(/\{(\w+)\}/g, (m, name: string) => {
    const v = params[name]
    if (v === undefined || v === null) return m
    return typeof v === 'number' ? formatNumber(lang, v) : String(v)
  })
}

/** Makes the letters accented and the text about 40 % longer, keeping `{params}`: the pseudo-locale for the layout tests. */
export function pseudo(s: string): string {
  const map: Record<string, string> = { a: 'á', e: 'é', i: 'í', o: 'ö', u: 'ü', c: 'ç', n: 'ñ', y: 'ý', A: 'Å', E: 'É', I: 'Î', O: 'Ö', U: 'Û' }
  const body = s.replace(/(\{\w+\})|[A-Za-z]/g, (m, p) => (p ? p : map[m] ?? m))
  const extra = Math.ceil(s.replace(/\{\w+\}/g, '').length * 0.4)
  return `${body}${'·'.repeat(Math.min(extra, 60))}`
}

const rules: Record<string, Intl.PluralRules> = {}
/** The plural category (`one`, `other`, ...) of a count in a language. */
export function pluralCategory(lang: Lang, n: number): string {
  const l = lang === 'qps' ? 'en' : lang
  return (rules[l] ??= new Intl.PluralRules(l)).select(n)
}

/**
 * The text of a key: the language's own (the plural variant for a numeric `count` first, then `_other`, then the bare key), else the English
 * one (its plural chosen by the English rule), else undefined. `own` says whether the language had it.
 */
export function resolve(lang: Lang, dict: Dict | undefined, en: Dict, key: string, params?: Params): { text: string; own: boolean } | undefined {
  const count = params && typeof params.count === 'number' ? params.count : null
  const order = (l: Lang) => (count === null ? [key] : [`${key}_${pluralCategory(l, count)}`, `${key}_other`, key])
  if (lang !== 'en' && lang !== 'qps' && dict) for (const k of order(lang)) if (dict[k]) return { text: dict[k], own: true }
  for (const k of order('en')) if (k in en) return { text: lang === 'qps' ? pseudo(en[k]) : en[k], own: false }
  return undefined
}

/** The named parameters of a text, sorted: what a translation must keep. */
export function paramsOf(text: string): string[] {
  return [...new Set([...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]))].sort()
}
