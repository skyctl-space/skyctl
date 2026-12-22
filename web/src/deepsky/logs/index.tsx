import { useEffect, useState } from 'react'
import { useAuth } from '../../access/auth'
import { api } from '../../api'
import { AuditLog } from '../../boxsettings/security/SecurityPage'
import { Diagnostics } from '../../components/Diagnostics'
import { ErrorLine, Segmented, ToneIcon } from '../../components/ui'
import { InfoTip } from '../../components/Term'
import { t } from '../../i18n'
import type { JournalEvent } from '../../journal'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime } from '../../timeofday'

/** Journal, Mount commands, Audit log and Diagnostics: read from the box's own routes. Event and command names are shown as the box writes them. */
const when = (iso: string) => { const ms = Date.parse(iso); return Number.isFinite(ms) ? formatTime(new Date(ms), { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', second: '2-digit' }) : iso }

const SHOWN = 200

/**
 * Words first: the sentence for an event kind (a literal key each, so the catalogs are checked); an event with no sentence shows its key as the primary text. The raw key is
 * always kept as small secondary text and the raw fields are behind Details.
 */
const WORDS: Record<string, string> = {
  frame_gap: 'deepsky.logs.ev_frame_gap', frames_dropped: 'deepsky.logs.ev_frames_dropped', mount_rate_from_record: 'deepsky.logs.ev_mount_rate_from_record', mount_rate_at_connect: 'deepsky.logs.ev_mount_rate_at_connect',
  mount_sync: 'deepsky.logs.ev_mount_sync', mount_slew_finished: 'deepsky.logs.ev_mount_slew_finished', mount_reconnected: 'deepsky.logs.ev_mount_reconnected', mount_link_lost: 'deepsky.logs.ev_mount_link_lost',
  mount_tracking_changed: 'deepsky.logs.ev_mount_tracking_changed', mount_stopped_tracking: 'deepsky.logs.ev_mount_stopped_tracking', mount_moving_not_ours: 'deepsky.logs.ev_mount_moving_not_ours',
  capture_start: 'deepsky.logs.ev_capture_start', capture_end: 'deepsky.logs.ev_capture_end', capture_abort: 'deepsky.logs.ev_capture_abort', capture_resumed: 'deepsky.logs.ev_capture_resumed', capture_stopped_early: 'deepsky.logs.ev_capture_stopped_early',
  goto: 'deepsky.logs.ev_goto', goto_residual: 'deepsky.logs.ev_goto_residual', plate_solve: 'deepsky.logs.ev_plate_solve',
  guiding_start: 'deepsky.logs.ev_guiding_start', guiding_stop: 'deepsky.logs.ev_guiding_stop', guiding_diverged: 'deepsky.logs.ev_guiding_diverged',
  calibration_started: 'deepsky.logs.ev_calibration_started', calibration_done: 'deepsky.logs.ev_calibration_done', calibration_failed: 'deepsky.logs.ev_calibration_failed',
  filter_wheel_open: 'deepsky.logs.ev_filter_wheel_open', filter_wheel_move: 'deepsky.logs.ev_filter_wheel_move', filter_wheel_at: 'deepsky.logs.ev_filter_wheel_at',
  focuser_open: 'deepsky.logs.ev_focuser_open', focuser_move: 'deepsky.logs.ev_focuser_move', focuser_halt: 'deepsky.logs.ev_focuser_halt',
  rotator_open: 'deepsky.logs.ev_rotator_open', rotator_move: 'deepsky.logs.ev_rotator_move', stack_done: 'deepsky.logs.ev_stack_done', usb_trouble: 'deepsky.logs.ev_usb_trouble',
  cooler_off_armed: 'deepsky.logs.ev_cooler_off_armed', cooler_off_when_done: 'deepsky.logs.ev_cooler_off_when_done', optics_setup_applied: 'deepsky.logs.ev_optics_setup_applied',
  flip_done: 'deepsky.logs.ev_flip_done', 'security.wifi_applied': 'deepsky.logs.ev_wifi_applied', home: 'deepsky.logs.ev_home', search_home: 'deepsky.logs.ev_search_home',
}
/** What the Sun model and the Sun tracker say: noise on the deep-sky screens (filtered, never deleted: a switch shows it). */
const SUN_NOISE = /^(sun_predicted|tracking_(found|lost|resumed)|tracker_reseeded|dead_reckoning_\w+|eclipse_\w+|disc_position_missing|rehearsal_(start|end)|guiding_held_wrong_radius)$/
/** A site's coordinates are private (a screenshot leaks them): fields that carry them are masked until the person asks. */
const SITE_FIELD = /^(lat|latitude|lon|lng|longitude)(_deg|_east_deg)?$/i
const MASK = '••••'
const maskSite = (v: unknown, show: boolean): unknown => {
  if (show || v == null || typeof v !== 'object') return v
  if (Array.isArray(v)) return v.map((x) => maskSite(x, show))
  return Object.fromEntries(Object.entries(v as Record<string, unknown>).map(([k, x]) => [k, SITE_FIELD.test(k) ? MASK : maskSite(x, show)]))
}

/** Copies text; true when it was copied (a page that is not secure has no clipboard: the text stays selectable in its box). */
async function copyText(text: string): Promise<boolean> {
  try { await navigator.clipboard.writeText(text); return true } catch { return false }
}

function Journal({ c }: { c: PanelCtx }) {
  const [open, setOpen] = useState<number | null>(null)
  const [copied, setCopied] = useState<'yes' | 'no' | null>(null)
  const [events, setEvents] = useState<JournalEvent[] | null>(null)
  const [only, setOnly] = useState<'all' | 'warn' | 'error'>('all')
  const [sun, setSun] = useState(false)
  const [site, setSite] = useState(false)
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
  const bySeverity = (events ?? []).filter((e) => only === 'all' || e.severity === 'error' || (only === 'warn' && e.severity === 'warn'))
  const hidden = bySeverity.filter((e) => SUN_NOISE.test(e.event) && e.severity !== 'warn' && e.severity !== 'error').length
  const shown = sun ? bySeverity : bySeverity.filter((e) => !(SUN_NOISE.test(e.event) && e.severity !== 'warn' && e.severity !== 'error'))
  return (
    <>
      <Segmented label={t('deepsky.logs.filter')} value={only} onChange={setOnly} options={[{ id: 'all', label: t('deepsky.logs.all') }, { id: 'warn', label: t('deepsky.logs.warnings') }, { id: 'error', label: t('deepsky.logs.errors') }]} />
      <ErrorLine error={err} />
      {(hidden > 0 || sun) && (
        <p className="hint-text" data-testid="ds-sun-noise">
          {sun ? t('deepsky.logs.sun_shown') : t('deepsky.logs.sun_hidden', { count: hidden })}{' '}
          <button type="button" className="quiet small" aria-pressed={sun} onClick={() => setSun(!sun)}>{sun ? t('deepsky.logs.hide') : t('deepsky.logs.show')}</button>
        </p>
      )}
      {events && shown.length === 0 && <p className="hint-text">{t('deepsky.logs.no_events')}</p>}
      <ul className="ds-log" data-testid="ds-journal">
        {shown.map((e) => {
          const words = e.event === 'notice' && typeof e.detail?.text === 'string' ? e.detail.text : WORDS[e.event] ? t(WORDS[e.event]) : null
          const raw = e.detail ? JSON.stringify(maskSite(e.detail, site), null, 2) : null
          if (c.phone) {
            // a phone: one 44 px row to tap; the raw fields open under it as plain text that can be selected or copied (never HTML)
            const isOpen = open === e.seq
            const line = `${e.t} ${e.severity} ${e.event}${words ? ` (${words})` : ''}${raw ? `\n${raw}` : ''}`
            return (
              <li key={e.seq} data-event={e.event} data-severity={e.severity} className="ds-log-phone">
                <button type="button" className="ds-log-row" aria-expanded={isOpen} data-testid="ds-log-row" onClick={() => { setOpen(isOpen ? null : e.seq); setCopied(null) }}>
                  <span className="ds-log-top">{(e.severity === 'warn' || e.severity === 'error') && <ToneIcon tone={e.severity === 'warn' ? 'warn' : 'bad'} size={12} />}<span className="hint-text">{when(e.t)}</span></span>
                  <b className="ds-words">{words ?? e.event}</b>
                </button>
                {isOpen && (
                  <div className="ds-log-open" data-testid="ds-log-open">
                    <code className="ds-key">{e.event}</code>
                    {raw && <pre>{raw}</pre>}
                    <div className="btnrow">
                      <button type="button" data-testid="ds-log-copy" onClick={() => { void copyText(line).then((ok) => setCopied(ok ? 'yes' : 'no')) }}>{t('deepsky.logs.copy')}</button>
                      {raw && (raw.includes(MASK) || site) ? <button type="button" className="quiet" aria-pressed={site} onClick={() => setSite(!site)}>{site ? t('deepsky.logs.hide_site') : t('deepsky.logs.show_site')}</button> : null}
                    </div>
                    {copied && <p className="hint-text" role="status">{t(copied === 'yes' ? 'deepsky.logs.copied' : 'deepsky.logs.copy_failed')}</p>}
                  </div>
                )}
              </li>
            )
          }
          return (
            <li key={e.seq} data-event={e.event}>
              {(e.severity === 'warn' || e.severity === 'error') && <><ToneIcon tone={e.severity === 'warn' ? 'warn' : 'bad'} size={12} />{' '}</>}
              <span className="hint-text">{when(e.t)}</span> {words ? <><b className="ds-words">{words}</b> <code className="ds-key">{e.event}</code></> : <code>{e.event}</code>}
              {raw && (
                <details className="ds-raw">
                  <summary>{t('deepsky.logs.details')}</summary>
                  <pre>{raw}</pre>
                  {raw.includes(MASK) || site ? <button type="button" className="quiet small" aria-pressed={site} onClick={() => setSite(!site)}>{site ? t('deepsky.logs.hide_site') : t('deepsky.logs.show_site')}</button> : null}
                </details>
              )}
            </li>
          )
        })}
      </ul>
    </>
  )
}

interface Exchange { t: string; cmd: string; reply?: string; error?: string; ms: number }

/** The commands whose reply or argument is the site's coordinates (the ZWO site read-back :GMGE and its set, the LX200 latitude and longitude, and the setters): masked until asked. */
const SITE_CMD = /^:(GMGE|SMGE|Gt|Gg|St|Sg|GL|SL)/

function MountLog() {
  const [lines, setLines] = useState<Exchange[] | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [site, setSite] = useState(false)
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
      <p className="ds-facts"><InfoTip title={t('deepsky.p_mount_log')} text={t('deepsky.logs.mount_hint')} /></p>
      <p className="hint-text" data-testid="ds-site-mask">
        {site ? t('deepsky.logs.site_shown') : t('deepsky.logs.site_hidden')}{' '}
        <button type="button" className="quiet small" aria-pressed={site} onClick={() => setSite(!site)}>{site ? t('deepsky.logs.hide') : t('deepsky.logs.show')}</button>
      </p>
      <ErrorLine error={err} />
      {lines && lines.length === 0 && <p className="hint-text">{t('deepsky.logs.no_commands')}</p>}
      <ul className="ds-log">
        {(lines ?? []).map((l, i) => (
          <li key={`${l.t}-${i}`}><span className="hint-text">{when(l.t)}</span> {(() => { const priv = !site && SITE_CMD.test(l.cmd); return <><code>{priv ? l.cmd.replace(/^(:[A-Za-z]+)[^#]+/, `$1${MASK}`) : l.cmd}</code> <code>{l.error ? t('deepsky.logs.failed', { error: l.error }) : priv ? MASK : l.reply}</code></> })()} <span className="hint-text">{t('deepsky.logs.ms', { value: l.ms })}</span></li>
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
