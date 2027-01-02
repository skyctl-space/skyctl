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
  /** this box can install it (the repository lists it, or its installer is kept) */
  installable: boolean
  /** its installer is kept on this box (works with no internet) */
  kept: boolean
  /** it was tried here and did not come up */
  failed: { at: string; reason: string; went_back: boolean } | null
  /** going back to it with its settings copy would undo these (files and sections of the settings file) */
  undo: { taken_at: string; files: string[]; sections: string[] } | null
}
/** How the last install went (`install` of `GET /api/updates`, written by the update helper). */
export interface InstallInfo {
  id: string
  mode?: 'update' | 'go_back'
  phase: 'settings' | 'keeping' | 'restoring' | 'installing' | 'checking' | 'reverting' | 'ended'
  from?: string
  to?: string
  started_at?: string
  ended_at?: string
  result?: 'done' | 'went_back' | 'failed' | 'refused'
  reason?: string
  back_ok?: boolean
  journal?: string[]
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
  can_install: boolean
  install: InstallInfo | null
  pin: { on: boolean; at: string | null }
  /** where Go back points first */
  go_back: string | null
  /** why install, go back and pin are greyed right now (the box's own words, English) */
  busy: { code: string; text: string } | null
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

async function send(method: string, path: string, body?: unknown): Promise<PutResult> {
  try {
    const r = await fetch(path, { method, credentials: 'same-origin', headers: { 'content-type': 'application/json', 'Idempotency-Key': requestKey() }, body: body === undefined ? undefined : JSON.stringify(body) })
    const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
    if (r.ok) return { ok: true, info: isInfo(j) ? j : undefined }
    return { ok: false, message: tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText) }
  } catch {
    return { ok: false }
  }
}

/** Updates to a newer version (the box asks the helper; 202 at once). */
export const postInstall = (version: string) => send('POST', '/api/updates/install', { version })
/** Goes back to an older version, with the settings copy of that version (`copy`) or today's (`keep`). */
export const postGoBack = (version: string, settings: 'copy' | 'keep') => send('POST', '/api/updates/go-back', { version, settings })
export const putPin = (on: boolean) => send(on ? 'PUT' : 'DELETE', '/api/updates/pin')
/** The person has read how the last install ended. */
export const dismissInstall = () => send('DELETE', '/api/updates/install')
