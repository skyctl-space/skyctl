import { tr } from '../../i18n'

/** `GET /api/notify` and `PUT /api/notify`, `POST /api/notify/test` (Admin only): alerts to the owner's phone. The access token is never in an answer. */
export interface NotifyInfo {
  enabled: boolean
  server: string
  default_server: string
  /** the secret: whoever knows it can read the alerts (shown to an Admin only) */
  topic: string
  subscribe_url: string
  /** `ntfy://host/topic`, only for a server with https */
  app_url: string | null
  token_set: boolean
  repeat_after_minutes: number
  /** the box sends nothing anywhere (browser tests) */
  sim: boolean
  active: number
  last: { unix: number; ok: boolean; kind: 'alert' | 'test'; error?: string } | null
}

export interface NotifyResult { ok: boolean; status: number; message?: string; info?: NotifyInfo }

const requestKey = (): string => {
  const b = new Uint8Array(16)
  crypto.getRandomValues(b)
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('')
}

const isInfo = (j: unknown): j is NotifyInfo => !!j && typeof j === 'object' && typeof (j as NotifyInfo).enabled === 'boolean' && typeof (j as NotifyInfo).topic === 'string'

/** The status code (401 or 403: not an Admin) and the settings when there are some. */
export async function getNotify(): Promise<{ status: number; info: NotifyInfo | null }> {
  const r = await fetch('/api/notify', { credentials: 'same-origin', headers: { accept: 'application/json' } })
  if (!r.ok) return { status: r.status, info: null }
  const j: unknown = await r.json().catch(() => null)
  return { status: r.status, info: isInfo(j) ? j : null }
}

async function send(method: 'PUT' | 'POST', path: string, body?: unknown): Promise<NotifyResult> {
  try {
    const r = await fetch(path, { method, credentials: 'same-origin', headers: { 'content-type': 'application/json', 'Idempotency-Key': requestKey() }, body: body === undefined ? undefined : JSON.stringify(body) })
    const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
    if (r.ok) return { ok: true, status: r.status, info: isInfo(j) ? j : undefined }
    return { ok: false, status: r.status, message: tr(j.key as string | undefined, j.params as Record<string, string | number> | undefined, typeof j.error === 'string' ? j.error : r.statusText) }
  } catch {
    return { ok: false, status: 0 }
  }
}

/** Any subset of `{enabled, server, token, new_topic}`; `token: null` clears it. */
export const putNotify = (body: { enabled?: boolean; server?: string; token?: string | null; new_topic?: boolean }) => send('PUT', '/api/notify', body)
export const testNotify = () => send('POST', '/api/notify/test')
