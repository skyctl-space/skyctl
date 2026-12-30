import { tr } from '../../i18n'

/** `GET /api/updates` (ADR 0098): the running version and the versions this box knows, with the release notes, the person's note and Marked good. */
export interface UpdateVersion {
  version: string
  running: boolean
  good: boolean
  note: string
  first_seen: string | null
  left: string | null
  hours: number
  starts: number
  /** the two parts of the release note, as plain text (never interpreted) */
  in_short: string
  before: string
}
export interface LatestNotes { version: string; in_short: string; before: string }
/** What the last look found (`check` of `GET /api/updates`). */
export interface CheckInfo {
  /** this computer can look (the helper is there, and it is not a local build) */
  can: boolean
  backend: string
  state: 'idle' | 'checking'
  last_at: string | null
  last_result: 'online' | 'offline' | 'failed' | null
  last_error: string | null
  /** look once a day by itself */
  auto: boolean
  latest: string | null
  available: boolean
  latest_notes: LatestNotes | null
}
export interface UpdatesInfo {
  version: string
  state: 'local' | 'unknown' | 'up_to_date' | 'available'
  check: CheckInfo
  /** not installed from the repository: the page offers nothing */
  local_build: boolean
  platform: 'linux' | 'windows' | 'macos'
  floor: string
  versions: UpdateVersion[]
}

const requestKey = (): string => {
  const b = new Uint8Array(16)
  crypto.getRandomValues(b)
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('')
}

const isInfo = (j: unknown): j is UpdatesInfo => !!j && typeof j === 'object' && Array.isArray((j as UpdatesInfo).versions) && typeof (j as UpdatesInfo).version === 'string' && !!(j as UpdatesInfo).check

export async function getUpdates(): Promise<UpdatesInfo | null> {
  try {
    const r = await fetch('/api/updates', { credentials: 'same-origin', headers: { accept: 'application/json' } })
    if (!r.ok) return null
    const j: unknown = await r.json().catch(() => null)
    return isInfo(j) ? j : null
  } catch {
    return null
  }
}

export interface PutResult { ok: boolean; message?: string; info?: UpdatesInfo }

/** Writes the note and/or Marked good of one version. */
export async function putVersion(version: string, body: { note?: string; good?: boolean }): Promise<PutResult> {
  try {
    const r = await fetch(`/api/updates/versions/${encodeURIComponent(version)}`, { method: 'PUT', credentials: 'same-origin', headers: { 'content-type': 'application/json', 'Idempotency-Key': requestKey() }, body: JSON.stringify(body) })
    const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
    if (r.ok) return { ok: true, info: isInfo(j) ? j : undefined }
    return { ok: false, message: tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText) }
  } catch {
    return { ok: false }
  }
}

/** Looks for updates now: the box answers at once (202) and the page asks again until `check.state` is `idle`. */
export async function postCheck(): Promise<PutResult> {
  try {
    const r = await fetch('/api/updates/check', { method: 'POST', credentials: 'same-origin', headers: { 'Idempotency-Key': requestKey() } })
    const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
    if (r.ok) return { ok: true, info: isInfo(j) ? j : undefined }
    return { ok: false, message: tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText) }
  } catch {
    return { ok: false }
  }
}

/** The switch "Look for updates by itself". */
export async function putSettings(body: { look_daily: boolean }): Promise<PutResult> {
  try {
    const r = await fetch('/api/updates/settings', { method: 'PUT', credentials: 'same-origin', headers: { 'content-type': 'application/json', 'Idempotency-Key': requestKey() }, body: JSON.stringify(body) })
    const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
    if (r.ok) return { ok: true, info: isInfo(j) ? j : undefined }
    return { ok: false, message: tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText) }
  } catch {
    return { ok: false }
  }
}
