// Monitor for a managed scope, and several side by side (mockup 14-one-monitor): one pane per scope with its picture, its chips and its own run
// line. Every button acts on its own pane's box and says which; Stop motion never asks and is never greyed.
import { useState } from 'react'
import { t, tr } from '../i18n'
import { boxClient, FleetError } from './client'
import { Box, useFleet } from './store'
import { managed, scopeHref } from './managed'
import { ago, problemText, scopeOf, stateTone, stateWord } from './Card'
import './fleet.css'

/** The scopes this page can run: this box, and every box whose key has Manage. */
export const manageable = (boxes: Box[]): Box[] => boxes.filter((b) => !b.peer || (b.peer.rights === 'manage' && !!b.peer.token))

const OVER = ['done', 'ended', 'stopped', 'failed']

function RunLine({ box }: { box: Box }) {
  const [asking, setAsking] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const g = box.glance
  const r = g?.run && !OVER.includes(g.run.state) ? g.run : null
  const name = scopeOf(box)
  const paused = g?.state === 'paused'
  const act = (path: string, body?: unknown) => {
    setError(null); setAsking(false)
    boxClient(box.peer).api('POST', path, body).catch((e: unknown) => setError(e instanceof FleetError ? problemText(e.problem, name) : (e as Error).message))
  }
  return (
    <div className="scope-run">
      <span className={`fleet-state ${stateTone(box)}`}>{stateWord(box)}</span>
      {asking && r ? (
        <div className="btnrow tight" role="alertdialog" aria-label={t('fleet.skip_ask', { target: r.target ?? r.plan, name })}>
          <p>{t('fleet.skip_ask', { target: r.target ?? r.plan, name })}</p>
          <button type="button" autoFocus onClick={() => setAsking(false)}>{t('confirm.cancel')}</button>
          <button type="button" className="danger" onClick={() => act('/run/active/skip', { confirm: true })}>{t('fleet.skip_on', { name })}</button>
        </div>
      ) : (
        <>
          <p className="scope-doing">{!r ? t('fleet.doing_nothing') : g?.heads[0]?.capture.total
            ? t('fleet.doing_run', { target: r.target ?? r.plan, done: String(g.heads[0].capture.done), total: String(g.heads[0].capture.total) })
            : t('fleet.doing_target', { target: r.target ?? r.plan })}</p>
          <div className="btnrow tight">
            {r && <button type="button" onClick={() => act(paused ? '/run/active/resume' : '/run/active/pause')}>{paused ? t('fleet.resume') : t('fleet.pause')}</button>}
            {r && <button type="button" onClick={() => setAsking(true)}>{t('fleet.skip')}</button>}
            <button type="button" className="stop" aria-label={t('fleet.stop_motion_on', { name })} onClick={() => act('/mount/stop')}>{t('deepsky.stop_motion')}</button>
          </div>
        </>
      )}
      {error && <p className="fleet-problem" role="alert">{error}</p>}
    </div>
  )
}

function Pane({ box }: { box: Box }) {
  const g = box.glance
  const head = g?.heads[0]
  const name = scopeOf(box)
  const here = (box.peer?.box_id ?? null) === (managed?.box_id ?? null)
  const serverNow = g ? g.server_time_unix_ms + (box.seen ? Date.now() - box.seen : 0) : null
  const rms = g?.guide?.rms_arcsec ?? null
  return (
    <section className={`scope-pane${here ? ' here' : ''}`} data-testid="scope-pane" data-box={box.peer?.box_id ?? 'home'} aria-label={name}>
      <header>
        <h3>{name}</h3>
        <small>{box.peer ? t('fleet.pane_manage', { box: g?.name ?? box.peer.name }) : t('fleet.pane_here')}</small>
        {!here && <a href={scopeHref(box.peer?.box_id ?? null, '#/monitor')}>{t('fleet.plan_named', { name })}</a>}
      </header>
      <div className="scope-pic">
        {box.picture
          ? <img src={box.picture} alt={t('fleet.picture_alt', { name })} />
          : <p className="fleet-nopic">{t('fleet.no_picture')}</p>}
        <div className="scope-chips">
          {g?.run?.target && <span className="tb-chip">{g.run.target}</span>}
          {head?.filter && <span className="tb-chip">{head.filter}</span>}
          {head?.temperature_c != null && <span className="tb-chip">{t('fleet.degrees', { n: head.temperature_c.toFixed(1) })}</span>}
          {rms != null && <span className="tb-chip">{t('fleet.rms_chip', { n: rms.toFixed(2) })}</span>}
          {head?.last_frame_unix && serverNow ? <span className="tb-chip">{ago(serverNow - head.last_frame_unix * 1000)}</span> : null}
        </div>
      </div>
      {box.problem && <p className="fleet-problem" role="status">{problemText(box.problem, name)}</p>}
      {g?.alerts[0] && <p className={`fleet-alert ${g.alerts[0].level}`}>{tr(g.alerts[0].key, g.alerts[0].params, g.alerts[0].text)}</p>}
      <RunLine box={box} />
    </section>
  )
}

/** `all`: every manageable scope; else only the one the page is on. */
export function ScopeMonitor({ all }: { all: boolean }) {
  const boxes = manageable(useFleet(true, true))
  const shown = all ? boxes : boxes.filter((b) => (b.peer?.box_id ?? null) === (managed?.box_id ?? null))
  return (
    <div className="scope-monitor" data-testid="scope-monitor">
      {shown.map((b) => <Pane key={b.peer?.box_id ?? 'home'} box={b} />)}
    </div>
  )
}

/** A screen that stays on the other box (mockup 12: greyed, with its reason). */
export function OwnPage({ what }: { what: string }) {
  if (!managed) return null
  const hash = what === 'logs' ? '#/logs' : '#/equipment'
  return (
    <div className="own-page" data-testid="own-page">
      <h2>{t('fleet.own_title', { name: managed.name })}</h2>
      <p>{t('fleet.own_body', { name: managed.name })}</p>
      <a className="btn primary" href={`${managed.origin}/${hash}&home=${encodeURIComponent(window.location.origin)}`}>{t('fleet.open_named', { name: managed.name })}</a>
    </div>
  )
}
