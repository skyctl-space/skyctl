import { t } from '../i18n'
import { StoreProblem, UserObject } from './listsApi'

/** A refusal of the store routes in words that say what to do. */
export function problemText(p: StoreProblem): string {
  switch (p.kind) {
    case 'conflict': return t('sky.lists.err_conflict')
    case 'busy': return t('sky.lists.err_busy', { seconds: p.retryS })
    case 'needs_rev': return t('sky.lists.err_needs_rev')
    case 'too_many': return t(p.what === 'lists' ? 'sky.lists.err_too_many_lists' : p.what === 'items' ? 'sky.lists.err_too_many_items' : 'sky.lists.err_too_many_objects', { max: p.max })
    case 'read_only': return t('sky.lists.err_read_only')
    case 'duplicate': return t('sky.lists.err_duplicate')
    case 'missing': return t('sky.lists.err_missing')
    default: return p.message || t('sky.lists.err_failed')
  }
}

// the names of objects seen before (a list keeps only the reference): the card and the searches write them, a row reads them
const NAMES = 'rf-sky-names'
const readNames = (): Record<string, string> => {
  try { const v = JSON.parse(localStorage.getItem(NAMES) ?? '{}'); return v && typeof v === 'object' ? v : {} } catch { return {} }
}
export const rememberName = (ref: string, name: string) => {
  try {
    const all = readNames(); all[ref] = name
    const keys = Object.keys(all); if (keys.length > 400) delete all[keys[0]]
    localStorage.setItem(NAMES, JSON.stringify(all))
  } catch { /* not kept: the reference is shown */ }
}

/** What a list row calls its object: an own object by its name, a catalogue object by the name seen before, else its designation. */
export function refLabel(ref: string, own: UserObject[]): string {
  if (ref.startsWith('user:')) return own.find((o) => o.id === ref)?.name ?? t('sky.lists.own_gone')
  const seen = readNames()[ref]
  if (seen) return seen
  const rest = ref.slice(ref.indexOf(':') + 1)
  return ref.startsWith('star:') ? t('sky.lists.star', { number: rest }) : rest
}

const pad = (n: number, w = 2) => String(n).padStart(w, '0')
export function formatRa(raDeg: number): string {
  const total = raDeg / 15 * 3600
  const h = Math.floor(total / 3600), m = Math.floor((total % 3600) / 60), s = total % 60
  return `${pad(h)}h ${pad(m)}m ${s.toFixed(1).padStart(4, '0')}s`
}
export function formatDec(decDeg: number): string {
  const a = Math.abs(decDeg) * 3600
  const d = Math.floor(a / 3600), m = Math.floor((a % 3600) / 60), s = a % 60
  return `${decDeg < 0 ? '−' : '+'}${pad(d)}° ${pad(m)}′ ${s.toFixed(0).padStart(2, '0')}″`
}
