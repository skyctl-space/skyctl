// The pure part of the translation layer (no React, no JSON, no browser): what the unit tests and the page share. See index.tsx and ADR 0053.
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

/** What a person typed in a number field: a comma or a point as the decimal mark, whatever the language (NaN when it is not a number). */
export function parseNumber(text: string): number {
  const s = text.trim().replace(',', '.')
  return /^[+-]?(\d+\.?\d*|\.\d+)$/.test(s) ? Number(s) : NaN
}

/** Which form of a term a placeholder asks for: `{body}` the bare word, `{body_the}` with its article (`{body_The}`: the same capitalised). */
export type TermForm = 'bare' | 'the'
/** Gives the text of a term (`sun`) in a form, in the page's language, or undefined for a term nobody knows. */
export type TermFn = (id: string, form: TermForm) => string | undefined

/** The id of a term in a parameter value: `@sun` is the term `sun` (the server sends it for a word a translation must translate). */
export function termIdOf(v: unknown): string | null {
  return typeof v === 'string' && /^@[A-Za-z0-9_]+$/.test(v) ? v.slice(1) : null
}

/**
 * The terms of a language (docs/project/translating.md): `term.<id>` is the bare word, `term.<id>.the` the one with its article (a missing one is the
 * bare word). A term the language does not have is the English one, so a language with no terms yet reads as it did before they existed.
 */
export function termResolver(dict: Dict | undefined, en: Dict): TermFn {
  return (id, form) => {
    const own = dict?.[`term.${id}`]
    const d = own ? dict! : en
    const bare = own || en[`term.${id}`]
    if (!bare) return undefined
    return form === 'the' ? d[`term.${id}.the`] || bare : bare
  }
}

/**
 * Fills the `{name}` parameters of a text. A number is formatted for the language, a string goes in as it is, a missing parameter stays visible.
 * A value `@id` is a term (the server's word for the Sun, a planet, east...): `{name}` is its bare form, `{name_the}` the form with its article and
 * `{name_The}` that capitalised, resolved by `term` (without it, or for an id nobody knows, the value is written as it is).
 */
export function interpolate(lang: Lang, text: string, params?: Params, term?: TermFn): string {
  if (!params) return text
  return text.replace(/\{(\w+)\}/g, (m, name: string) => {
    let v = params[name]
    let form: TermForm = 'bare'
    let cap = false
    if (v === undefined) {
      const f = /^(\w+)_(the|The)$/.exec(name)
      if (!f) return m
      v = params[f[1]]
      form = 'the'
      cap = f[2] === 'The'
    }
    if (v === undefined || v === null) return m
    const id = termIdOf(v)
    if (id && term) {
      const w = term(id, form)
      if (w !== undefined) return cap ? w.charAt(0).toLocaleUpperCase(lang === 'qps' ? 'en' : lang) + w.slice(1) : w
    }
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

/** The named parameters of a text, sorted: what a translation must keep (`{body_the}` and `{body_The}` are forms of `{body}`). */
export function paramsOf(text: string): string[] {
  return [...new Set([...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1].replace(/_(the|The)$/, '')))].sort()
}
