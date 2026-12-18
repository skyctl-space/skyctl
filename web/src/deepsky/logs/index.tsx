import { useEffect, useState } from 'react'
import { useAuth } from '../../access/auth'
import { api } from '../../api'
import { AuditLog } from '../../boxsettings/security/SecurityPage'
import { Diagnostics } from '../../components/Diagnostics'
import { ErrorLine, Segmented, ToneIcon } from '../../components/ui'
import { t } from '../../i18n'
import type { JournalEvent } from '../../journal'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime } from '../../timeofday'

/** Journal, Mount commands, Audit log and Diagnostics: read from the box's own routes. Event and command names are shown as the box writes them. */
const when = (iso: string) => { const ms = Date.parse(iso); return Number.isFinite(ms) ? formatTime(new Date(ms), { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', second: '2-digit' }) : iso }

const SHOWN = 200

function Journal({ c }: { c: PanelCtx }) {
  const [events, setEvents] = useState<JournalEvent[] | null>(null)
  const [only, setOnly] = useState<'all' | 'warn' | 'error'>('all')
  const [err, setErr] = useState<string | null>(null)
  // read again when the box has journalled something new
  const head = c.status?.event_head
  useEffect(() => {
    let alive = true
    api<{ head: number }>('GET', '/events?limit=1')
      .then((h) => api<{ events: JournalEvent[] }>('GET', `/events?since=${Math.max(0, h.head - SHOWN)}&limit=${SHOWN}`))
      .then((r) => { if (alive) { setEvents(r.events.slice().reverse()); setErr(null) } })
      .catch((e: Error) => { if (alive) setErr(e.message) })
    return () => { alive = false }
  }, [head])
  const shown = (events ?? []).filter((e) => only === 'all' || e.severity === 'error' || (only === 'warn' && e.severity === 'warn'))
  return (
    <>
      <Segmented label={t('deepsky.logs.filter')} value={only} onChange={setOnly} options={[{ id: 'all', label: t('deepsky.logs.all') }, { id: 'warn', label: t('deepsky.logs.warnings') }, { id: 'error', label: t('deepsky.logs.errors') }]} />
      <ErrorLine error={err} />
      {events && shown.length === 0 && <p className="hint-text">{t('deepsky.logs.no_events')}</p>}
      <ul className="ds-log" data-testid="ds-journal">
        {shown.map((e) => (
          <li key={e.seq}>
            {(e.severity === 'warn' || e.severity === 'error') && <><ToneIcon tone={e.severity === 'warn' ? 'warn' : 'bad'} size={12} />{' '}</>}
            <span className="hint-text">{when(e.t)}</span> <code>{e.event}</code>
            {e.detail && <span className="hint-text ds-detail">{Object.entries(e.detail).map(([k, v]) => `${k}: ${typeof v === 'object' ? JSON.stringify(v) : String(v)}`).join(' · ')}</span>}
          </li>
        ))}
      </ul>
    </>
  )
}

interface Exchange { t: string; cmd: string; reply?: string; error?: string; ms: number }

function MountLog() {
  const [lines, setLines] = useState<Exchange[] | null>(null)
  const [err, setErr] = useState<string | null>(null)
  useEffect(() => {
    let alive = true
    const load = () => api<Exchange[]>('GET', '/debug/mount?n=100&skip_polls=1')
      .then((r) => { if (alive) { setLines(r.slice().reverse()); setErr(null) } })
      .catch((e: Error) => { if (alive) setErr(e.message) })
    void load()
    const id = window.setInterval(() => { if (!document.hidden) void load() }, 3000)
    return () => { alive = false; window.clearInterval(id) }
  }, [])
  return (
    <>
      <p className="hint-text">{t('deepsky.logs.mount_hint')}</p>
      <ErrorLine error={err} />
      {lines && lines.length === 0 && <p className="hint-text">{t('deepsky.logs.no_commands')}</p>}
      <ul className="ds-log">
        {(lines ?? []).map((l, i) => (
          <li key={`${l.t}-${i}`}><span className="hint-text">{when(l.t)}</span> <code>{l.cmd}</code> <code>{l.error ? t('deepsky.logs.failed', { error: l.error }) : l.reply}</code> <span className="hint-text">{t('deepsky.logs.ms', { value: l.ms })}</span></li>
        ))}
      </ul>
    </>
  )
}

function Audit() {
  const { role } = useAuth()
  return <AuditLog admin={role === 'admin'} />
}

export const journal: Partial<PanelSpec> = {
  data: { status: ['event_head'] },
  actions: [{ id: 'events', route: 'GET /api/events', tag: 'read', confirm: 'none' }],
  render: (c) => <Journal c={c} />,
}
export const mountLog: Partial<PanelSpec> = {
  actions: [{ id: 'mount_log', route: 'GET /api/debug/mount', tag: 'debug', confirm: 'none' }],
  render: () => <MountLog />,
}
export const audit: Partial<PanelSpec> = {
  // GET /api/audit is tagged `security` (Admins only, ADR 0067), a tag the shell has no word for yet, so it is not declared as an action
  render: () => <Audit />,
}
export const diagnostics: Partial<PanelSpec> = {
  data: { status: ['capture.state'] },
  actions: [
    { id: 'collect', route: 'POST /api/diag/collect', tag: 'moves', confirm: 'inline' },
    { id: 'download', route: 'GET /api/diag/download', tag: 'read', confirm: 'none' },
  ],
  render: (c) => <Diagnostics status={c.status} ask />,
}
