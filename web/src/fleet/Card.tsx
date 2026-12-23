// One scope on the all-scopes screen (mockup 02-fleet-ipad): its rig drawing, the last picture and its age, what it does now, the guiding number,
// sensor and drive, tonight's targets, what needs saying, and Open. There is no control of the mount here: rescue is on the scope's own screen.
import { useState } from 'react'
import { t, tr } from '../i18n'
import { Drawing } from '../drawing/Drawing'
import { builtin, guessType, tubeSize } from '../drawing/builtins'
import { goTo } from '../shell/route'
import { Box, reconnect, removePeer } from './store'
import type { Glance, Problem } from './client'

export const stateWord = (b: Box): string => (b.problem ? t('fleet.state_silent') : b.glance ? t(`fleet.state_${b.glance.state}`) : t('fleet.state_asking'))
export const stateTone = (b: Box): string => (b.problem || !b.glance ? 'off' : b.glance.state === 'need' ? 'need' : b.glance.state === 'idle' ? 'idle' : 'run')
export const nameOf = (b: Box): string => b.glance?.name ?? b.peer?.name ?? ''
export const scopeOf = (b: Box): string => b.glance?.rig?.setup ?? nameOf(b)
export const openHref = (b: Box): string => (b.peer ? `${b.peer.origin}/#/monitor` : '#/monitor')

export function problemText(p: Problem): string { return t(`fleet.problem_${p}`) }

export function ago(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000))
  return s < 90 ? t('fleet.seconds_ago', { n: String(s) }) : t('fleet.minutes_ago', { n: String(Math.round(s / 60)) })
}

function doing(g: Glance): string {
  const r = g.run
  if (r && !['done', 'ended', 'stopped', 'failed'].includes(r.state)) return t('fleet.doing_run', { target: r.target ?? r.plan, done: String(g.capture.done), total: String(g.capture.total ?? 0) })
  if (g.capture.state !== 'idle') return t('fleet.doing_recording', { done: String(g.capture.done) })
  return t('fleet.doing_nothing')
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

export function Card({ box }: { box: Box }) {
  const [asking, setAsking] = useState(false)
  const g = box.glance
  const name = nameOf(box)
  const serverNow = g ? g.server_time_unix_ms + (box.seen ? Date.now() - box.seen : 0) : null
  const rms = g?.guide?.rms_arcsec ?? null
  return (
    <article className={`fleet-card ${stateTone(box)}`} data-testid="fleet-card" data-box={box.peer?.box_id ?? 'home'} aria-label={scopeOf(box)}>
      <header>
        <h3>{scopeOf(box)}</h3>
        <span className={`fleet-state ${stateTone(box)}`}>{stateWord(box)}</span>
        <small>{name}</small>
      </header>
      {box.problem && <p className="fleet-problem" role="status">{problemText(box.problem)}{box.seen ? ` ${t('fleet.last_heard', { when: ago(Date.now() - box.seen) })}` : ''}</p>}
      {g && (
        <div className="fleet-body">
          <div className="fleet-pics">
            <Rig g={g} />
            {box.picture
              ? <figure><img src={box.picture} alt={t('fleet.picture_alt', { name: scopeOf(box) })} />{g.last_frame_unix && serverNow ? <figcaption>{ago(serverNow - g.last_frame_unix * 1000)}</figcaption> : null}</figure>
              : <p className="fleet-nopic">{t('fleet.no_picture')}</p>}
          </div>
          <p className="fleet-doing">{doing(g)}</p>
          <div className="fleet-numbers">
            <div><b>{rms == null ? '–' : rms.toFixed(2)}</b><small>{t('fleet.guiding_rms')}</small><Spark values={box.rms} /></div>
            <div><b>{g.camera?.temperature_c == null ? '–' : t('fleet.degrees', { n: g.camera.temperature_c.toFixed(1) })}</b><small>{t('fleet.sensor')}</small></div>
            <div><b>{g.drive?.free == null ? '–' : t('fleet.gigabytes', { n: (g.drive.free / 1e9).toFixed(0) })}</b><small>{t('fleet.drive_free')}</small></div>
          </div>
          <Targets g={g} />
          {g.alerts[0] && <p className={`fleet-alert ${g.alerts[0].level}`}>{tr(g.alerts[0].key, g.alerts[0].params, g.alerts[0].text)}</p>}
        </div>
      )}
      <footer>
        {asking && box.peer ? (
          <div className="btnrow tight" role="alertdialog" aria-label={t('fleet.forget_ask', { name: scopeOf(box) })}>
            <p>{t('fleet.forget_ask', { name: scopeOf(box) })}</p>
            <button type="button" autoFocus onClick={() => setAsking(false)}>{t('confirm.cancel')}</button>
            <button type="button" className="danger" onClick={() => { setAsking(false); void removePeer(box.peer!) }}>{t('fleet.forget_named', { name: scopeOf(box) })}</button>
          </div>
        ) : (
          <div className="btnrow tight">
            {box.peer && <button type="button" onClick={() => setAsking(true)}>{t('fleet.forget')}</button>}
            {box.problem && <button type="button" onClick={() => reconnect(box.peer)}>{t('fleet.reconnect')}</button>}
            <a className="fleet-open" href={openHref(box)} onClick={(e) => { if (!box.peer) { e.preventDefault(); goTo('#/monitor') } }}>{t('fleet.open_named', { name: scopeOf(box) })}</a>
          </div>
        )}
      </footer>
    </article>
  )
}
