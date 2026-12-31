// One scope on the all-scopes screen (mockup 02-fleet-ipad): its rig drawing, the last picture and its age, what it does now, the guiding number,
// sensor and drive, tonight's targets, what needs saying, and Open. There is no control of the mount here: rescue is on the scope's own screen.
import { useEffect, useState } from 'react'
import { t, tr } from '../i18n'
import { Drawing } from '../drawing/Drawing'
import { builtin, guessType, tubeSize } from '../drawing/builtins'
import { goTo } from '../shell/route'
import { Switch } from '../components/ui'
import { Box, reconnect, removePeer, setKeepTrying, stopRetrying } from './store'
import type { Glance, Problem } from './client'
import { scopeHref } from './managed'
import { hasNight, NightAxis } from './CardNight'
import { idOf, manageable, useNights, type ScopeNight } from './nights'
import { formatTime } from '../timeofday'

const PROBLEM_STATE: Partial<Record<Problem, () => string>> = { key: () => t('fleet.state_key_ended'), unpaired: () => t('fleet.state_unpaired'), fleet_off: () => t('fleet.state_off') }
export const stateWord = (b: Box): string => (b.problem ? (PROBLEM_STATE[b.problem]?.() ?? t('fleet.state_silent')) : b.glance ? t(`fleet.state_${b.glance.state}`) : t('fleet.state_asking'))
export const stateTone = (b: Box): string => (b.problem || !b.glance ? 'off' : b.glance.state === 'need' ? 'need' : b.glance.state === 'idle' ? 'idle' : 'run')
export const nameOf = (b: Box): string => b.glance?.name ?? b.peer?.name ?? ''
export const scopeOf = (b: Box): string => b.glance?.scope?.name ?? nameOf(b)
/** Another box's own page, told where to come back to. */
export const openHref = (b: Box): string => (b.peer ? `${b.peer.origin}/#/monitor&home=${encodeURIComponent(window.location.origin)}` : '#/monitor')

/** How this page reaches that computer, with the time the last glance took (`LAN 4 ms`). Nothing for this computer itself. */
export function linkOf(b: Box): string | null {
  if (!b.peer || b.rtt == null) return null
  let host = ''
  try { host = new URL(b.peer.origin).hostname } catch { /* not an address */ }
  const tailnet = host.endsWith('.ts.net') || /^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\./.test(host)
  return t(tailnet ? 'fleet.link_tailscale' : 'fleet.link_lan', { ms: String(b.rtt) })
}

/**
 * A computer with no night to draw is one line, not a card: a solar one, one whose mount is parked, and one that is idle with nothing planned (which
 * is known only of a computer this page can run, from its plan). Never one that needs a person, that does not answer or that has a run.
 */
export function lineOf(b: Box, night: ScopeNight | undefined, now: number): 'solar' | 'parked' | 'idle' | null {
  const g = b.glance
  if (!g || b.problem || g.state === 'need' || g.state === 'running' || g.state === 'waiting' || g.state === 'paused') return null
  if (g.mode === 'solar') return 'solar'
  if (g.parked && !g.run) return 'parked'
  return g.state === 'idle' && !g.run && night?.plan != null && !hasNight(night, now) && (night.check?.targets.length ?? 0) === 0 ? 'idle' : null
}

/** That computer's own Logs (its journal), told where to come back to. */
export const journalHref = (b: Box): string => (b.peer ? `${b.peer.origin}/#/logs&home=${encodeURIComponent(window.location.origin)}` : '#/logs')

export function problemText(p: Problem, name = ''): string { return t(`fleet.problem_${p}`, { name }) }

export function ago(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000))
  return s < 90 ? t('fleet.seconds_ago', { n: String(s) }) : t('fleet.minutes_ago', { n: String(Math.round(s / 60)) })
}

function doing(g: Glance): string {
  const r = g.run
  const capture = g.heads[0]?.capture
  if (r && !['done', 'ended', 'stopped', 'failed'].includes(r.state)) return t('fleet.doing_run', { target: r.target ?? r.plan, done: String(capture?.done ?? 0), total: String(capture?.total ?? 0) })
  if (capture && capture.state !== 'idle') return t('fleet.doing_recording', { done: String(capture.done) })
  return t('fleet.doing_nothing')
}

/** A scope's small rig drawing (the switcher's rows): from its glance when it has one, else the plain default. */
export function RigDraw({ box, className }: { box: Box; className?: string }) {
  const g = box.glance
  const type = guessType(g?.rig?.setup ?? '', null, g?.focal_mm ?? null)
  return <Drawing className={className} spec={builtin(type, tubeSize(type, null, g?.focal_mm ?? null))} label={t('fleet.drawing_label', { name: scopeOf(box) })} />
}

function Rig({ g }: { g: Glance }) {
  const setup = g.rig?.setup ?? ''
  const type = guessType(setup, null, g.focal_mm)
  return <Drawing className="fleet-rig" spec={builtin(type, tubeSize(type, null, g.focal_mm))} label={t('fleet.drawing_label', { name: setup || g.name })} />
}

function Spark({ values }: { values: number[] }) {
  if (values.length < 2) return null
  const top = Math.max(1, ...values)
  return <svg className="fleet-spark" viewBox="0 0 100 24" preserveAspectRatio="none" aria-hidden="true"><polyline points={values.map((v, i) => `${(i / (values.length - 1)) * 100},${23 - (v / top) * 22}`).join(' ')} /></svg>
}

/** Tonight's targets as numbered bars: done, now, still to come. */
function Targets({ g }: { g: Glance }) {
  const r = g.run
  if (!r || r.targets_total < 1) return null
  const over = ['done', 'ended'].includes(r.state)
  return (
    <ol className="fleet-strip" aria-label={t('fleet.tonight')}>
      {Array.from({ length: Math.min(r.targets_total, 12) }, (_, i) => i + 1).map((n) => (
        <li key={n} className={over || n < r.target_index ? 'done' : n === r.target_index ? 'now' : ''} aria-current={!over && n === r.target_index ? 'step' : undefined} data-target={((n - 1) % 5) + 1}>{n}</li>
      ))}
    </ol>
  )
}

/** The seconds until `at` (ms), counted down on the screen. */
function useSecondsTo(at: number | null): number | null {
  const [, tick] = useState(0)
  useEffect(() => {
    if (at == null) return
    const id = window.setInterval(() => tick((n) => n + 1), 500)
    return () => window.clearInterval(id)
  }, [at])
  return at == null ? null : Math.max(1, Math.ceil((at - Date.now()) / 1000))
}

export function Card({ box, onPair }: { box: Box; onPair: (origin: string) => void }) {
  const [asking, setAsking] = useState(false)
  const [kept, setKept] = useState(false)
  const g = box.glance
  const head = g?.heads[0]
  const name = nameOf(box)
  const serverNow = g ? g.server_time_unix_ms + (box.seen ? Date.now() - box.seen : 0) : null
  const rms = g?.guide?.rms_arcsec ?? null
  const retryIn = useSecondsTo(box.retryAt)
  const nights = useNights(manageable([box]).filter((x) => !!x.glance))
  const night = nights.get(idOf(box))
  const nowS = Date.now() / 1000
  const link = linkOf(box)
  return (
    <article className={`fleet-card ${stateTone(box)}`} data-testid="fleet-card" data-box={box.peer?.box_id ?? 'home'} aria-label={scopeOf(box)}>
      <header>
        <h3>{scopeOf(box)}</h3>
        <span className={`fleet-state ${stateTone(box)}`}>{stateWord(box)}</span>
        <small>{name}</small>
        {link && <span className="fleet-link" data-testid="fleet-link">{link}</span>}
        {box.peer && <span className="fleet-right">{box.peer.rights === 'manage' ? t('fleet.right_manage') : t('fleet.right_watch')}</span>}
      </header>
      {box.problem && <p className="fleet-problem" role="status">{problemText(box.problem, scopeOf(box))}{box.seen ? ` ${t('fleet.last_heard', { when: ago(Date.now() - box.seen) })}` : ''}</p>}
      {box.problem && box.problem !== 'unpaired' && (retryIn != null || box.stopped) && (
        <p className="fleet-retry" role="status" data-testid="fleet-retry">{box.stopped ? t('fleet.retry_stopped') : t('fleet.retry_in', { n: String(retryIn) })}</p>
      )}
      {g && (
        <div className="fleet-body">
          <div className="fleet-pics">
            <Rig g={g} />
            {box.picture
              ? <figure><img src={box.picture} alt={t('fleet.picture_alt', { name: scopeOf(box) })} />{head?.last_frame_unix && serverNow ? <figcaption>{ago(serverNow - head.last_frame_unix * 1000)}</figcaption> : null}</figure>
              : <p className="fleet-nopic">{t('fleet.no_picture')}</p>}
          </div>
          <p className="fleet-doing">{doing(g)}</p>
          <div className="fleet-numbers">
            <div><b>{rms == null ? '–' : rms.toFixed(2)}</b><small>{t('fleet.guiding_rms')}</small><Spark values={box.rms} /></div>
            <div><b>{head?.temperature_c == null ? '–' : t('fleet.degrees', { n: head.temperature_c.toFixed(1) })}</b><small>{t('fleet.sensor')}</small></div>
            <div><b>{g.drive?.free == null ? '–' : t('fleet.gigabytes', { n: (g.drive.free / 1e9).toFixed(0) })}</b><small>{t('fleet.drive_free')}</small></div>
          </div>
          {night && hasNight(night, nowS) ? <NightAxis night={night} run={g.run} now={nowS} /> : <Targets g={g} />}
          {g.alerts.length > 0 && (
            <ul className="fleet-alert-list" data-testid="fleet-alerts-card">
              {g.alerts.slice(0, 3).map((a, i) => (
                <li key={i} className={`fleet-alert ${a.level}`}>
                  {a.at_unix ? <time dateTime={new Date(a.at_unix * 1000).toISOString()}>{formatTime(new Date(a.at_unix * 1000), { hour: '2-digit', minute: '2-digit' })}</time> : null}
                  {tr(a.key, a.params, a.text)}
                  <a href={journalHref(box)} data-testid="fleet-journal" onClick={(e) => { if (!box.peer) { e.preventDefault(); goTo('#/logs') } }}>{t('fleet.journal')}</a>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      {box.peer?.token && <Switch label={t('fleet.keep_trying')} checked={!!box.peer.keep} onChange={(on) => setKeepTrying(box.peer!, on)} hint={t('fleet.keep_trying_hint')} />}
      {kept && <p className="fleet-problem" role="alert">{t('fleet.forget_admin')}</p>}
      <footer>
        {asking && box.peer ? (
          <div className="btnrow tight" role="alertdialog" aria-label={t('fleet.forget_ask', { name: scopeOf(box) })}>
            <p>{box.peer.token ? t('fleet.forget_ask', { name: scopeOf(box) }) : t('fleet.forget_ask_unpaired', { name: scopeOf(box) })}</p>
            <button type="button" autoFocus onClick={() => setAsking(false)}>{t('confirm.cancel')}</button>
            <button type="button" className="danger" onClick={() => { setAsking(false); void removePeer(box.peer!).then((gone) => setKept(!gone)) }}>{t('fleet.forget_named', { name: scopeOf(box) })}</button>
          </div>
        ) : (
          <div className="btnrow tight">
            {box.peer && <button type="button" onClick={() => setAsking(true)}>{t('fleet.forget')}</button>}
            {box.retryAt != null && <button type="button" data-testid="fleet-stop-retry" onClick={() => stopRetrying(box.peer)}>{t('fleet.stop_retrying')}</button>}
            {box.problem && box.problem !== 'unpaired' && <button type="button" onClick={() => reconnect(box.peer)}>{t('fleet.reconnect')}</button>}
            {box.peer && (box.problem === 'unpaired' || box.problem === 'key') && <button type="button" className="primary" onClick={() => onPair(box.peer!.origin)}>{t('fleet.pair_browser')}</button>}
            {box.peer?.rights === 'manage' && box.peer.token && !box.problem && <a className="fleet-open" data-testid="fleet-manage" href={scopeHref(box.peer.box_id, '#/monitor')}>{t('fleet.plan_named', { name })}</a>}
            <a className="fleet-open" href={openHref(box)} onClick={(e) => { if (!box.peer) { e.preventDefault(); goTo('#/monitor') } }}>{t('fleet.open_named', { name: scopeOf(box) })}</a>
          </div>
        )}
      </footer>
    </article>
  )
}

/** One line for a computer with nothing to draw: its name, what it is doing and the ways in (mockups 02 and 14). */
export function Line({ box, kind }: { box: Box; kind: 'solar' | 'parked' | 'idle' }) {
  const name = nameOf(box)
  const word = kind === 'parked' ? t('fleet.state_parked') : stateWord(box)
  const link = linkOf(box)
  return (
    <li className="fleet-line" data-testid="fleet-line" data-box={box.peer?.box_id ?? 'home'} data-kind={kind}>
      <b>{scopeOf(box)}</b>
      <small>{kind === 'solar' ? `${t('fleet.mode_solar')} · ${word}` : word}{link ? ` · ${link}` : ''}</small>
      {box.peer?.rights === 'manage' && box.peer.token && <a className="fleet-open" data-testid="fleet-manage" href={scopeHref(box.peer.box_id, '#/monitor')}>{t('fleet.plan_named', { name })}</a>}
      <a className="fleet-open" href={openHref(box)} onClick={(e) => { if (!box.peer) { e.preventDefault(); goTo('#/monitor') } }}>{t('fleet.open_named', { name: scopeOf(box) })}</a>
    </li>
  )
}
