import { requestSignIn } from '../access/auth'
import { newRequestKey } from '../api'
import { tr } from '../i18n'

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
  pa_deg?: number | null
  /** a dark nebula of Lynds' catalogue, 1 (lightest) to 6 (darkest); absent for any other object */
  opacity?: number
  constellation: string | null
  copies_catalogue?: boolean
}

export interface Visibility {
  now: { alt_deg: number; az_deg: number; above_limit: boolean; look?: { compass: string; fists: number; level: 'below' | 'low' | 'above' | 'overhead' } }
  state: 'crosses' | 'always_above' | 'never_rises'
  limit_deg: number
  rise: number | null
  transit: number | null
  set: number | null
  transit_alt_deg: number | null
  sun: { alt_deg: number; separation_deg: number; sunset?: number | null; sunrise?: number | null }
  moon: { separation_deg: number }
  /** the altitude through the night from sunset to sunrise: `[unix seconds, altitude in degrees]`, with a custom horizon set also the horizon there */
  curve?: [number, number, number?][]
  /** where the Sun is below the astronomical limit: `[{start, end}]` in Unix seconds */
  dark_windows?: { start: number; end: number }[]
}

export interface ObjectAnswer { object: SkyObject; visibility: Visibility | null; visibility_reason?: string }

export type Problem =
  | { kind: 'busy'; retryS: number }
  | { kind: 'recording' }
  | { kind: 'no_data'; damaged: boolean }
  | { kind: 'no_site' }
  | { kind: 'not_found' }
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
  if (r.status === 404 || j.key === 'error.sky.no_such_object' || j.key === 'error.sky.bad_id') return { ok: false, problem: { kind: 'not_found' } }
  return { ok: false, problem: { kind: 'failed', message: j.error ?? r.statusText } }
}

export const searchObjects = (q: string, signal: AbortSignal) =>
  get<{ objects: SkyObject[] }>(`/objects?q=${encodeURIComponent(q)}&limit=20`, signal)

export const objectCard = (id: string, signal: AbortSignal) => get<ObjectAnswer>(`/objects/${encodeURIComponent(id)}`, signal)
/** The same card for another moment (Unix seconds): the map's time. */
export const objectCardAt = (id: string, unix: number, signal: AbortSignal) => get<ObjectAnswer>(`/objects/${encodeURIComponent(id)}?t=${Math.round(unix)}`, signal)

/**
 * The Go to of the sky (`POST /api/mount/goto`, ADR 0070). The page names the object by its id and nothing else: the server resolves it. `check_only` answers what
 * would happen and never moves; a refusal is `would: "refuse"` (a 200), not an error. The one-use ticket of a near-Sun override is held by the caller in memory only.
 */
export interface GotoCheck {
  would: 'go' | 'refuse'
  kind: 'ok' | 'user' | 'limit' | 'trackoff' | 'leave' | 'sun' | 'flip'
  reason?: string
  reason_key?: string
  reason_params?: Record<string, string | number>
  ra_hours: number
  dec_deg: number
  separation_sun_deg: number
  alt_deg: number
  below_limit?: boolean
  ends_tracking_on?: boolean
  /** The distance on the sky from where the mount points to the target, not what the axes turn. */
  turn_deg?: number
  /** Only where the server knows it before the move (a mount whose pose the box chooses): a meridian flip, and each axis' turn. */
  flip?: boolean
  axis_turn?: { ra_deg: number; dec_deg: number }
  near_sun?: { ticket: string; expires_s: number; separation_deg: number }
}

export type GotoCall<T> = { ok: true; value: T } | { ok: false; message: string; notFound: boolean; ticketInvalid: boolean }

export async function postGoto<T>(body: Record<string, unknown>): Promise<GotoCall<T>> {
  const changes = body.confirm === true
  const key = changes ? newRequestKey() : null
  const send = () => fetch('/api/mount/goto', { method: 'POST', headers: { 'content-type': 'application/json', ...(key ? { 'Idempotency-Key': key } : {}) }, body: JSON.stringify(body) })
  let r: Response
  try {
    try { r = await send() } catch { r = await send() } // a network failure: once more, with the same key (a repeated key never moves twice, ADR 0057)
  } catch {
    return { ok: false, message: '', notFound: false, ticketInvalid: false }
  }
  const j = (await r.json().catch(() => ({}))) as { key?: string; error?: string; params?: Record<string, string | number> }
  if (r.ok) return { ok: true, value: j as T }
  if (r.status === 401) requestSignIn()
  return { ok: false, message: tr(j.key, j.params, j.error ?? r.statusText), notFound: r.status === 404 || j.key === 'error.sky.no_such_object', ticketInvalid: j.key === 'error.goto.ticket_invalid' }
}

/** The framed centre of a plan's target, moved off the object's own (arcminutes, east and north); the server applies it to the id it resolves (ADR 0070). */
export interface GotoOffset { offset_east_arcmin?: number; offset_north_arcmin?: number }
export const checkGoto = (objectId: string, off?: GotoOffset) => postGoto<GotoCheck>({ object_id: objectId, ...off, check_only: true })
export const startGoto = (objectId: string, ticket?: string, off?: GotoOffset) =>
  postGoto<unknown>({ object_id: objectId, ...off, confirm: true, ...(ticket ? { allow_near_sun: true, near_sun_ticket: ticket } : {}) })

/**
 * What the active optics give for an object (`GET /api/sky/framing`, ADR 0071). The page sends the position and size it already has from the card: that works
 * during a recording too. The verdict arrives as a key; `field` is null (with `field_missing`) while the optics are not known.
 */
export interface Framing {
  field: { width_deg: number; height_deg: number; scale_arcsec_px: number; frame_px: [number, number] } | null
  field_missing: string[]
  sampling_arcsec_px: number | null
  angle: { source: 'rotator' | 'solve' | 'given' | 'none'; angle_deg: number | null }
  parity: 'normal' | 'mirrored'
  percent_of_short_side: number | null
  object_px: number | null
  verdict: 'fits' | 'too_big' | 'too_small' | null
  object_angle_in_frame_deg: number | null
}

export function framingOf(o: SkyObject, signal: AbortSignal) {
  if (o.ra_hours == null || o.dec_deg == null) return Promise.resolve<Result<Framing>>({ ok: false, problem: { kind: 'not_found' } })
  const q = new URLSearchParams({ ra_hours: String(o.ra_hours), dec_deg: String(o.dec_deg) })
  if (o.size_arcmin) { q.set('major_arcmin', String(o.size_arcmin[0])); if (o.size_arcmin[1] != null) q.set('minor_arcmin', String(o.size_arcmin[1])) }
  if (o.pa_deg != null) q.set('pa_deg', String(o.pa_deg))
  return get<Framing>(`/framing?${q}`, signal)
}
/** One row of `GET /api/sky/tonight` (I4): the night for one object. `warning` is a key (`sky.tonight.too_low`, `sky.tonight.moon_near`) or null. */
export interface TonightRow { id: string; name: string; kind: string; mag: number | null; best_time: number | null; max_alt_deg: number | null; hours_above: number | null; meets: boolean; moon_separation_deg: number | null; warning: string | null; /** only when the site's sky darkness is set: what the sky takes off this object, 0 to 1 */ sky_penalty?: number }
export interface TonightAnswer { site: { lat_deg: number; lon_deg: number } | null; reason_key?: string; objects: TonightRow[]; total?: number; params?: { sky?: { level: string; sqm: number | null } } }
export const tonightRoute = (signal: AbortSignal) => get<TonightAnswer>('/tonight?limit=20', signal)
