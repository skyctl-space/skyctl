import { requestSignIn } from '../access/auth'

/**
 * The sky's read routes (`/api/sky/*`, ADR 0072). Unlike `api()` this keeps the status and `Retry-After`, because the sheet answers each refusal in its own
 * words: a busy pool (429) waits and asks again, a recording (503) says new questions wait, a box without the pack (503) says what to install.
 */
export interface SkyObject {
  id: string
  name: string
  names: string[]
  kind: string
  group: string
  source: string
  ra_hours: number | null
  dec_deg: number | null
  mag: number | null
  size_arcmin: [number, number | null] | null
  constellation: string | null
}

export interface Visibility {
  now: { alt_deg: number; az_deg: number; above_limit: boolean }
  state: 'crosses' | 'always_above' | 'never_rises'
  limit_deg: number
  rise: number | null
  transit: number | null
  set: number | null
  transit_alt_deg: number | null
  sun: { alt_deg: number; separation_deg: number }
  moon: { separation_deg: number }
}

export interface ObjectAnswer { object: SkyObject; visibility: Visibility | null; visibility_reason?: string }

export type Problem =
  | { kind: 'busy'; retryS: number }
  | { kind: 'recording' }
  | { kind: 'no_data'; damaged: boolean }
  | { kind: 'no_site' }
  | { kind: 'failed'; message: string }
  | { kind: 'aborted' }

export type Result<T> = { ok: true; value: T } | { ok: false; problem: Problem }

async function get<T>(path: string, signal: AbortSignal): Promise<Result<T>> {
  let r: Response
  try {
    r = await fetch('/api/sky' + path, { signal })
  } catch (e) {
    if ((e as Error).name === 'AbortError') return { ok: false, problem: { kind: 'aborted' } }
    return { ok: false, problem: { kind: 'failed', message: '' } }
  }
  const j = (await r.json().catch(() => ({}))) as { key?: string; error?: string }
  if (r.ok) return { ok: true, value: j as T }
  if (r.status === 401) requestSignIn()
  if (r.status === 429) return { ok: false, problem: { kind: 'busy', retryS: Math.min(30, Math.max(1, Number(r.headers.get('Retry-After')) || 2)) } }
  if (r.status === 503 && j.key === 'error.sky.waits_for_recording') return { ok: false, problem: { kind: 'recording' } }
  if (r.status === 503 && (j.key === 'error.sky.no_data' || j.key === 'error.sky.data_damaged')) return { ok: false, problem: { kind: 'no_data', damaged: j.key === 'error.sky.data_damaged' } }
  if (j.key === 'error.sky.no_site') return { ok: false, problem: { kind: 'no_site' } }
  return { ok: false, problem: { kind: 'failed', message: j.error ?? r.statusText } }
}

export const searchObjects = (q: string, signal: AbortSignal) =>
  get<{ objects: SkyObject[] }>(`/objects?q=${encodeURIComponent(q)}&limit=20`, signal)

export const objectCard = (id: string, signal: AbortSignal) => get<ObjectAnswer>(`/objects/${encodeURIComponent(id)}`, signal)
