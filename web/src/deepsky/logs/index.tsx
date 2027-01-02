import { useCallback, useEffect, useState } from 'react'
import { useAuth } from '../../access/auth'
import { api } from '../../api'
import { AuditLog } from '../../boxsettings/security/SecurityPage'
import { Diagnostics } from '../../components/Diagnostics'
import { ErrorLine, Segmented } from '../../components/ui'
import { InfoTip } from '../../components/Term'
import { t } from '../../i18n'
import { PanelMenu, type MenuItem } from '../../shell/PanelFrame'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime } from '../../timeofday'
import { MASK, noonOf, nightOf, rowsOf, shownNight, useEvents, useFrames, useQuiet, type Row } from './data'
import { GuideAnalysis } from './guide/Analysis'
import { guidingIn, pickStretch, type GLog, type Ref, type Target } from './guide/model'
import { takeGuideLog, useGuideLogWanted } from './guide/store'
import { fetchGuideLogs } from './guide/useAnalysis'
import { EventCard, StoryList, timeOf } from './Story'
import { Timeline } from './Timeline'
import './logs.css'
import './guide/guide.css'

/** The Logs screen (visual mockup 10-logs): the night as a timeline, the story in sentences, one event opened; Mount commands, the security log and the diagnostics are behind its menu. */
const when = (iso: string) => { const ms = Date.parse(iso); return Number.isFinite(ms) ? formatTime(new Date(ms), { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', second: '2-digit' }) : iso }

type Filter = 'all' | 'needs' | 'run' | 'mount' | 'guiding' | 'camera'
const passes = (f: Filter, r: Row) => f === 'all' || (f === 'needs' ? r.needs : f === 'camera' ? r.lane === 'camera' || r.lane === 'focus' : r.lane === f)
type Side = 'event' | 'mount_log' | 'audit' | 'diagnostics'

function Logs({ c }: { c: PanelCtx }) {
  const { events, err } = useEvents(c)
  const { runId, frames } = useFrames(c)
  const { role } = useAuth()
  const [filter, setFilter] = useState<Filter>('all')
  const [picked, setPicked] = useState<string | null>(null)
  const [names, setNames] = useState(false)
  const [all, setAll] = useState(false)
  const [around, setAround] = useState<number | null>(null)
  const [side, setSide] = useState<Side>('event')
  const { night, tonight } = shownNight(events)
  // the guide analysis (slice 2): the guide logs' stretches, the one being read (`sel`, with the part of it an event asked for), and "nothing was logged there"
  const desk = !c.phone && c.workspace === 'logs'
  const polled = useQuiet<{ logs: GLog[] }>(desk ? '/guide/logs' : null, 30)
  const [logs, setLogs] = useState<GLog[]>([])
  const [sel, setSel] = useState<(Ref & { zoom?: [number, number] }) | null>(null)
  const [noLog, setNoLog] = useState(false)
  useEffect(() => { if (polled) setLogs(polled.logs) }, [polled])
  const entry = useCallback(async (target: Target) => {
    setNoLog(false)
    let list: GLog[] = []
    try { list = await fetchGuideLogs() } catch { /* the box says nothing: there is nothing to open */ }
    setLogs(list)
    const r = pickStretch(list, target)
    if (!r) { setNoLog(true); return }
    const s = list.find((l) => l.file === r.file)?.stretches.find((x) => x.id === r.id)
    // an event asks for ten minutes around its moment, when that moment is inside the stretch
    const zoom: [number, number] | undefined = target.kind === 'at' && s && target.ms >= s.start_ms && target.ms <= (s.end_ms ?? Infinity) ? [target.ms - 5 * 60_000, target.ms + 5 * 60_000] : undefined
    setSel({ ...r, zoom })
  }, [])
  const wanted = useGuideLogWanted()
  useEffect(() => { if (wanted && desk) { const w = takeGuideLog(); if (w) void entry(w) } }, [wanted, desk, entry])
  const rows = rowsOf(events ?? [], frames, night, all)
  const total = rowsOf(events ?? [], frames, night, true).length
  const shown = rows.filter((r) => passes(filter, r) && (around === null || Math.abs(r.ms - around) <= 10 * 60_000))
  const options = [
    { id: 'all' as const, label: t('deepsky.logs.all') }, { id: 'needs' as const, label: t('deepsky.logs.needs_you') }, { id: 'run' as const, label: t('deepsky.logs.f_run') },
    { id: 'mount' as const, label: t('deepsky.logs.f_mount') }, { id: 'guiding' as const, label: t('deepsky.logs.f_guiding') }, { id: 'camera' as const, label: t('deepsky.logs.f_camera') },
  ]
  const segment = <Segmented label={t('deepsky.logs.filter')} value={filter} onChange={setFilter} options={options} />
  const empty = events && shown.length === 0 && <p className="hint-text" data-testid="logs-empty">{t('deepsky.logs.no_events')}</p>

  if (c.phone) {
    return (
      <div className="lg-phone">
        {segment}
        <ErrorLine error={err} />
        {empty}
        <StoryList rows={shown} selected={picked} pick={(id) => setPicked(picked === id ? null : id)} names={names} newestFirst
          open={(r) => <EventCard row={r} runId={runId} frames={frames} names={names} setNames={setNames} />} />
      </div>
    )
  }
  // the Monitor's column (shown from its menu): the sentences alone
  if (c.workspace !== 'logs') return <><ErrorLine error={err} />{empty}<StoryList rows={shown} selected={null} pick={() => { window.location.hash = '#/logs' }} names={false} newestFirst /></>

  // the open event: the one picked, else the newest that needed a look, else the newest
  const open = shown.find((r) => r.id === picked) ?? [...shown].reverse().find((r) => r.needs) ?? shown[shown.length - 1] ?? null
  const pick = (id: string) => { setPicked(id); setSide('event') }
  const menu: MenuItem[] = [
    { id: 'all-events', label: all ? t('deepsky.logs.told_only') : t('deepsky.logs.all_events'), go: () => setAll(!all) },
    { id: 'mount_log', label: t('deepsky.p_mount_log'), go: () => setSide('mount_log') },
    ...(role === 'admin' ? [{ id: 'audit', label: t('deepsky.p_audit'), go: () => setSide('audit') }] : []),
    { id: 'diagnostics', label: t('deepsky.p_diagnostics'), go: () => setSide('diagnostics') },
  ]
  const shownStretch = sel ? logs.find((l) => l.file === sel.file)?.stretches.find((x) => x.id === sel.id) : undefined
  if (sel && shownStretch) {
    const n = nightOf(shownStretch.start_ms)
    const date = formatTime(new Date(noonOf(n)), { day: 'numeric', month: 'short' })
    return (
      <div className="logs-screen" data-testid="logs-screen" data-mode="analysis">
        <GuideAnalysis sel={sel} setSel={(r) => setSel(r)} nightStretches={guidingIn(logs, noonOf(n), noonOf(n) + 24 * 3600_000)} onBack={() => setSel(null)}
          title={t(n === nightOf(Date.now()) ? 'deepsky.ga_log.folded_tonight' : 'deepsky.ga_log.folded_night', { date })} />
      </div>
    )
  }
  const nightStart = noonOf(night)
  return (
    <div className="logs-screen" data-testid="logs-screen">
      <Timeline c={c} night={night} tonight={tonight} events={events ?? []} frames={frames} rows={rows} selected={open?.id ?? null} pick={(id) => { setFilter('all'); setAround(null); pick(id) }}
        stretches={guidingIn(logs, nightStart, nightStart + 24 * 3600_000)} analyse={(r) => void entry({ kind: 'stretch', ...r })}
        tools={<span className="lg-tools">{segment}<PanelMenu title={t('shell.ws_logs')} items={menu} /></span>} />
      <div className="lg-lower">
        <section className="lg-card lg-story-card" aria-label={t('deepsky.logs.story')}>
          <header className="lg-head">
            <h3>{t('deepsky.logs.story')}</h3>
            <span className="hint-text lg-count" data-testid="logs-count">
              {around !== null ? t('deepsky.logs.around_time', { time: timeOf(around) }) : shown.length < total ? t('deepsky.logs.count_some', { shown: shown.length, total }) : t('deepsky.logs.count', { count: total })}
            </span>
          </header>
          <div className="lg-body" data-scrolls="">
            <ErrorLine error={err} />
            {noLog && <p className="hint-text" role="status" data-testid="ga-none">{t('deepsky.ga_log.none')}</p>}
            {empty}
            <StoryList rows={shown} selected={open?.id ?? null} pick={pick} names={names} />
          </div>
        </section>
        <section className="lg-card lg-side" data-testid="logs-side" data-side={side}>
          {side === 'event'
            ? open
              ? <EventCard head row={open} runId={runId} frames={frames} names={names} setNames={setNames} analyse={(ms) => void entry({ kind: 'at', ms })} around={around !== null} setAround={(v) => setAround(v ? open.ms : null)} />
              : <div className="lg-body"><p className="hint-text">{t('deepsky.logs.nothing_open')}</p></div>
            : (
              <>
                <header className="lg-head">
                  <h3>{t(`deepsky.p_${side}`)}</h3>
                  <button type="button" className="quiet small" onClick={() => setSide('event')}>{t('deepsky.logs.back')}</button>
                </header>
                <div className="lg-body" data-scrolls="">
                  {side === 'mount_log' ? <MountLog /> : side === 'audit' ? <AuditLog admin={role === 'admin'} /> : <Diagnostics status={c.status} ask />}
                </div>
              </>
            )}
        </section>
      </div>
    </div>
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
  // the frame draws no header on the Logs workspace: the screen's cards have their own
  canHide: false,
  data: { status: ['event_head', 'plan_run', 'hand_run', 'filter_plan', 'capture.state'] },
  actions: [
    { id: 'events', route: 'GET /api/events', tag: 'read', confirm: 'none' },
    { id: 'night', route: 'GET /api/sky/night', tag: 'read', confirm: 'none' },
    { id: 'frames', route: 'GET /api/run/{id}/frames', tag: 'read', confirm: 'none' },
    { id: 'thumb', route: 'GET /api/run/{id}/frames/{n}/thumb.jpg', tag: 'read', confirm: 'none' },
    { id: 'guide_samples', route: 'GET /api/guide/samples', tag: 'read', confirm: 'none' },
    { id: 'cooler_history', route: 'GET /api/camera/cooler/history', tag: 'read', confirm: 'none' },
  ],
  render: (c) => <Logs c={c} />,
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
