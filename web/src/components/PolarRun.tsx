import { onDesktop, onMac } from '../platform'
import { useEffect, useRef, useState } from 'react'
import { api, KeyedNote, PolarErr, PolarRunStatus, PolarSaved, PolarSavedResult, PolarState, Status } from '../api'
import { ErrorLine, useAction } from './ui'
import { t, tr } from '../i18n'
import { PolarBullseye } from './PolarBullseye'
import { MagneticNote } from './MagneticNote'
import { NumberField } from '../deepsky/capture/NumberField'
import { formatTime } from '../timeofday'

/** Within this many arcminutes the axis counts as aligned (a few arcminutes is what a measurement from plate solves can tell). */
export const ALIGNED_ARCMIN = 3
/** A live value older than this many seconds is dimmed with its age (a screw was turned and no solve has come since). */
const STALE_S = 30
/** The turn between two pictures, as the design's default and the range the server accepts. */
const STEP_DEFAULT = 30, STEP_MIN = 8, STEP_MAX = 60

/** What the person does after each way a run fails: one sentence per key (the server's own sentence says what happened). */
const DO_NEXT: Record<string, string> = {
  dec_moved: 'polarrun.do_dec_moved', wrong_way: 'polarrun.do_wrong_way', no_motion: 'polarrun.do_no_motion', limit: 'polarrun.do_limit', time_cap: 'polarrun.do_time_cap',
  link_lost: 'polarrun.do_link_lost', stop_unconfirmed: 'polarrun.do_stop_unconfirmed', busy: 'polarrun.do_busy', no_solve: 'polarrun.do_no_solve',
}
/** The last word of a failure's key (`polar.turn.dec_moved`) names what to do. */
export const doNextKey = (key: string | undefined): string => (key ? DO_NEXT[key.split('.').pop() ?? ''] : undefined) ?? 'polarrun.do_generic'

/** The one line of a state, for the screens that are not the polar panel (one key each, so that nothing is built from pieces). */
export const LINE: Record<PolarState, string> = {
  checking: 'polarrun.line_checking', solving: 'polarrun.line_solving', turning: 'polarrun.line_turning', waiting_for_hand: 'polarrun.line_waiting_for_hand', measuring: 'polarrun.line_measuring',
  adjusting: 'polarrun.line_adjusting', returning: 'polarrun.line_returning', done: 'polarrun.line_done', stopped: 'polarrun.line_stopped', failed: 'polarrun.line_failed',
}

/** How many earlier results the start screen lists. */
const HISTORY_SHOWN = 5

/** "Last alignment: 2.0′ off the pole, 3 days ago": one key per unit (a sentence is one key, never pieces). */
export function lastLine(r: PolarSavedResult, nowS: number): string {
  const arcmin = r.total_arcmin.toFixed(1)
  const age = Math.max(0, nowS - r.at_unix)
  if (age < 60) return t('polarrun.last_now', { arcmin })
  if (age < 3600) return t('polarrun.last_min', { arcmin, count: Math.round(age / 60) })
  if (age < 86400) return t('polarrun.last_hour', { arcmin, count: Math.round(age / 3600) })
  return t('polarrun.last_day', { arcmin, count: Math.round(age / 86400) })
}
const whenText = (at: number) => formatTime(new Date(at * 1000), { year: '2-digit', month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit' })

/** What the box remembers for the optical setup in use: the last result with its age, the note that it says nothing about a moved mount, and the earlier ones. */
function Saved({ saved, nowS }: { saved: PolarSaved; nowS: number }) {
  const last = saved.last
  if (!last) return null
  const older = saved.results.slice(1, HISTORY_SHOWN)
  return (
    <div className="polar-saved" data-testid="polar-saved">
      <p data-testid="polar-last">{lastLine(last, nowS)}</p>
      <p className="hint-text" data-testid="polar-last-note">{t('polarrun.last_note')}</p>
      {older.length > 0 && (
        <>
          <p className="hint-text"><b>{t('polarrun.history_title')}</b></p>
          <ul className="polar-history" data-testid="polar-history">
            {older.map((r) => <li key={r.at_unix} data-kind={r.kind}>{t(r.kind === 'live' ? 'polarrun.hist_live' : 'polarrun.hist_measured', { when: whenText(r.at_unix), arcmin: r.total_arcmin.toFixed(1) })}</li>)}
          </ul>
        </>
      )}
    </div>
  )
}

type Check = { ok: boolean; refusal?: KeyedNote | null }

const arcmin = (n: number) => t('polarrun.arcmin', { arcmin: Math.abs(n).toFixed(1) })
const dirWord = (d: 'west' | 'east') => t(d === 'west' ? 'polarrun.dir_west' : 'polarrun.dir_east')
/** The server's clock against this browser's, kept from each status message: the age of a live value is read from it, so a wrong clock here does not age it. */
function useServerNow(status: Status): () => number {
  const offset = useRef(0)
  if (status.server_time_unix_ms) offset.current = status.server_time_unix_ms - Date.now()
  return () => (Date.now() + offset.current) / 1000
}

/** The altitude word and the azimuth word of the live value, with their arrows (the arrows are drawn, the words say the same). */
export function liveWords(e: PolarErr) {
  return {
    alt: t(e.move_alt_arcmin >= 0 ? 'polarrun.alt_raise' : 'polarrun.alt_lower', { arcmin: arcmin(e.move_alt_arcmin) }),
    az: t(e.move_az_arcmin >= 0 ? 'polarrun.az_east' : 'polarrun.az_west', { arcmin: arcmin(e.move_az_arcmin) }),
  }
}

/** Stop motion: the same stop as everywhere (it also ends a turn of the run), never greyed, never asks. */
function StopMotion({ act }: { act: ReturnType<typeof useAction> }) {
  return <button type="button" className="rescue stop wide" data-testid="polar-stop" onClick={() => void act.run(() => api('POST', '/mount/stop'))}>{t('deepsky.stop_motion')}</button>
}

/** The reason a run stopped or failed, as the server wrote it, with what to do next. */
function Reason({ run }: { run: PolarRunStatus }) {
  const r = run.reason
  if (!r) return null
  return (
    <div className="polar-reason" role="alert" data-testid="polar-reason" data-key={r.key}>
      <p>{tr(r.key, r.params, r.text)}</p>
      {(run.state === 'failed' || run.state === 'stopped') && <p className="hint-text" data-testid="polar-do-next">{t(doNextKey(run.state === 'failed' ? r.key : undefined))}</p>}
    </div>
  )
}

/** What the run does now, as one sentence. */
function Headline({ run }: { run: PolarRunStatus }) {
  const total = run.points_total
  switch (run.state) {
    case 'checking': return <p role="status" data-testid="polar-headline">{t('polarrun.st_checking')}</p>
    case 'solving': return <p role="status" data-testid="polar-headline">{t('polarrun.st_solving', { point: run.point ?? 1, total, try: run.try ?? 1, tries: 3 })}</p>
    case 'turning': return <p role="status" data-testid="polar-headline">{run.turn ? t('polarrun.st_turning', { direction: dirWord(run.turn.direction), turned: Math.max(0, run.turn.turned_deg).toFixed(1), planned: run.turn.planned_deg.toFixed(0) }) : t('polarrun.st_turning_wait')}</p>
    case 'measuring': return <p role="status" data-testid="polar-headline">{t('polarrun.st_measuring')}</p>
    case 'returning': return <p role="status" data-testid="polar-headline">{t('polarrun.st_returning')}</p>
    case 'waiting_for_hand': return <p role="status" data-testid="polar-headline">{t('polarrun.st_hand', { point: run.point ?? 1, total })}</p>
    case 'stopped': return <p role="status" data-testid="polar-headline">{t('polarrun.st_stopped')}</p>
    case 'failed': return <p role="status" data-testid="polar-headline">{t('polarrun.st_failed')}</p>
    case 'done': return <p role="status" data-testid="polar-headline">{t('polarrun.st_done')}</p>
    default: return null
  }
}

/** The three pictures, one line each, so the person sees which one the run is at. */
function Points({ run }: { run: PolarRunStatus }) {
  const here = run.state === 'solving' || run.state === 'turning' || run.state === 'waiting_for_hand' || run.state === 'stopped' || run.state === 'failed' ? (run.point ?? run.points.length + 1) : 0
  return (
    <ol className="polar-points" data-testid="polar-points" aria-label={t('polarrun.points_aria')}>
      {Array.from({ length: run.points_total }, (_, i) => {
        const p = run.points.find((x) => x.n === i + 1)
        const key = p ? 'polarrun.point_done' : here === i + 1 && run.state === 'solving' ? 'polarrun.point_now' : 'polarrun.point_wait'
        return <li key={i} data-done={p ? 'yes' : 'no'}>{t(key, { n: i + 1, stars: p?.stars ?? 0 })}</li>
      })}
    </ol>
  )
}

/** The live screen: two numbers and their directions, the bullseye, the age of the value, and what the loop is doing. */
function Live({ run, nowS }: { run: PolarRunStatus; nowS: number }) {
  const live = run.live
  const e = live?.error ?? run.measurement?.error
  if (!e) return <p className="hint-text" role="status">{t('polarrun.live_waiting')}</p>
  const w = liveWords(e)
  const age = live ? Math.max(0, Math.round(nowS - live.at_unix)) : 0
  const stale = !!live && age > STALE_S
  const good = e.total_arcmin <= ALIGNED_ARCMIN
  const bull = live?.bullseye ?? { x_arcmin: e.move_az_arcmin * -1, y_arcmin: e.move_alt_arcmin * -1, total_arcmin: e.total_arcmin, ring_arcmin: Math.max(1, Math.ceil(e.total_arcmin * 1.25)) }
  return (
    <div className="polar-live" data-testid="polar-live" data-good={good ? 'yes' : 'no'} data-stale={stale ? 'yes' : 'no'}>
      <div className="polar-nums" aria-live="off">
        <div className="polar-num" data-testid="polar-alt" data-dir={e.move_alt_arcmin >= 0 ? 'raise' : 'lower'}>
          <span className="polar-num-name">{t('polarrun.altitude')}</span>
          <span className="polar-num-value" data-testid="polar-alt-value" data-arcmin={Math.abs(e.move_alt_arcmin).toFixed(2)}><span aria-hidden="true">{e.move_alt_arcmin >= 0 ? '↑' : '↓'}</span> {arcmin(e.move_alt_arcmin)}</span>
          <span className="polar-num-word" data-testid="polar-alt-word">{w.alt}</span>
        </div>
        <div className="polar-num" data-testid="polar-az" data-dir={e.move_az_arcmin >= 0 ? 'east' : 'west'}>
          <span className="polar-num-name">{t('polarrun.azimuth')}</span>
          <span className="polar-num-value" data-testid="polar-az-value" data-arcmin={Math.abs(e.move_az_arcmin).toFixed(2)}><span aria-hidden="true">{e.move_az_arcmin >= 0 ? '→' : '←'}</span> {arcmin(e.move_az_arcmin)}</span>
          <span className="polar-num-word" data-testid="polar-az-word">{w.az}</span>
        </div>
      </div>
      <p className={`polar-total${good ? ' good' : ''}`} data-testid="polar-total" role="status">
        {good ? <><span aria-hidden="true">✓ </span>{t('polarrun.aligned', { arcmin: e.total_arcmin.toFixed(1), good: ALIGNED_ARCMIN })}</> : t('polarrun.total', { arcmin: e.total_arcmin.toFixed(1) })}
      </p>
      <PolarBullseye b={bull} goodArcmin={ALIGNED_ARCMIN} stale={stale} />
      <p className="hint-text">{t('polarrun.screws_hint')}</p>
      {live && <p className={`hint-text${stale ? ' stale' : ''}`} data-testid="polar-age">{stale ? t('polarrun.value_old', { s: age }) : t('polarrun.value_age', { s: age })}</p>}
      {run.previous_total_arcmin != null && <p className="hint-text" data-testid="polar-before">{t('polarrun.before_now', { before: run.previous_total_arcmin.toFixed(1), now: e.total_arcmin.toFixed(1) })}</p>}
      {live?.pending_jump && <p className="hint-text" role="note" data-testid="polar-jump">{t('polarrun.pending_jump')}</p>}
      {!!live?.skipped && <p className="hint-text" data-testid="polar-skipped">{t('polarrun.skipped', { count: live.skipped })}</p>}
      {live?.updates === 'paused' && <p className="hint-text" role="note" data-testid="polar-paused">{t('polarrun.updates_paused')}</p>}
      {live?.updates === 'idle_stopped' && <p className="hint-text" role="note" data-testid="polar-idle">{t('polarrun.updates_idle')}</p>}
      {run.measurement && <p className="hint-text" data-testid="polar-fit">{t('polarrun.fit', { rms: run.measurement.fit_rms_arcmin.toFixed(1) })}</p>}
    </div>
  )
}

/** The screen of a run that exists: its state, the pictures, and the buttons the server allows in that state. */
function Running({ status, run }: { status: Status; run: PolarRunStatus }) {
  const act = useAction()
  const nowS = useServerNow(status)()
  const [, tick] = useState(0)
  useEffect(() => { const id = window.setInterval(() => tick((n) => n + 1), 5000); return () => window.clearInterval(id) }, [])
  const [ask, setAsk] = useState<null | 'return' | 'again'>(null)
  useEffect(() => { setAsk(null) }, [run.state])
  const post = (path: string, body?: unknown) => void act.run(() => api('POST', path, body))
  const s = run.state
  const box = run.mode === 'box'
  const adjusting = s === 'adjusting'
  const waiting = s === 'stopped' || s === 'failed' || s === 'waiting_for_hand'
  const canReturn = box && (adjusting || s === 'stopped' || s === 'failed') && run.turned_deg > 0.5
  const turnDeg = Math.round(run.settings.step_deg * 2)
  return (
    <div data-testid="polar-run" data-state={s} data-mode={run.mode}>
      <Headline run={run} />
      {s === 'turning' && run.turn && <progress className="polar-progress" data-testid="polar-turn-progress" max={run.turn.planned_deg} value={Math.max(0, Math.min(run.turn.planned_deg, run.turn.turned_deg))} aria-label={t('polarrun.turn_aria')} />}
      {s !== 'adjusting' && s !== 'done' && <Points run={run} />}
      {(adjusting || s === 'done') && <Live run={run} nowS={nowS} />}
      {s === 'done' && <><p className="hint-text" data-testid="polar-done-note">{t('polarrun.done_note')}</p><p className="hint-text">{t('polarrun.after_note')}</p></>}
      <Reason run={run} />
      {ask && (
        <div className="confirm" role="alertdialog" aria-label={t(ask === 'return' ? 'polarrun.return' : 'polarrun.again')} data-testid="polar-confirm">
          <p>{ask === 'return' ? t('polarrun.confirm_return', { degrees: Math.round(run.turned_deg) }) : t(box ? 'polarrun.confirm_again_box' : 'polarrun.confirm_again_hand', { degrees: turnDeg })}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(null)}>{t('polarrun.cancel')}</button>
            <button type="button" className="danger grow" disabled={act.busy} data-testid="polar-confirm-go" onClick={() => { post(ask === 'return' ? '/polar/return' : '/polar/measure-again', { confirm: true }); setAsk(null) }}>{t(ask === 'return' ? 'polarrun.return' : 'polarrun.again')}</button>
          </div>
        </div>
      )}
      {!ask && (
        <div className="btnrow wrap tight" data-testid="polar-actions">
          {waiting && <button type="button" className="grow" data-testid="polar-continue" disabled={act.busy} onClick={() => post('/polar/continue')}>{t(s === 'waiting_for_hand' ? 'polarrun.i_turned_it' : s === 'failed' ? 'polarrun.try_again' : 'polarrun.continue')}</button>}
          {adjusting && run.live && <button type="button" className="grow" data-testid="polar-updates" aria-pressed={run.live.updates !== 'on'} disabled={act.busy} onClick={() => post('/polar/updates', { on: run.live!.updates !== 'on' })}>{t(run.live.updates === 'on' ? 'polarrun.pause_updates' : 'polarrun.resume_updates')}</button>}
          {adjusting && <button type="button" className="grow" data-testid="polar-again" onClick={() => setAsk('again')}>{t('polarrun.again')}</button>}
          {canReturn && <button type="button" className="grow" data-testid="polar-return" onClick={() => setAsk('return')}>{t('polarrun.return')}</button>}
          <button type="button" className="grow" data-testid="polar-finish" disabled={act.busy} onClick={() => post('/polar/finish')}>{t(s === 'done' ? 'polarrun.close' : 'polarrun.finish')}</button>
        </div>
      )}
      {box && s !== 'done' && <StopMotion act={act} />}
      <ErrorLine error={act.err} />
    </div>
  )
}

/** One line of the check list: a mark in shape (a tick or a cross) and a sentence, never colour alone. */
function Item({ id, ok, text }: { id: string; ok: boolean; text: string }) {
  return <li data-testid={`polar-chk-${id}`} data-ok={ok ? 'yes' : 'no'}><span aria-hidden="true" className="polar-mark">{ok ? '✓' : '✗'}</span> <span>{text}</span></li>
}

/** Before a run: what the box needs (each line with its reason), how to turn, and Start with a confirmation that names the turn. */
function Start({ status }: { status: Status }) {
  const m = status.mount
  const act = useAction()
  const [mode, setMode] = useState<'box' | 'hand'>('box')
  const ha = m?.pointing?.hour_angle_h ?? null
  const [direction, setDirection] = useState<'west' | 'east'>(ha != null && ha < 0 ? 'east' : 'west')
  const [step, setStep] = useState(STEP_DEFAULT)
  const [tube, setTube] = useState<'' | 'west' | 'east'>('')
  const [cw, setCw] = useState(false)
  const [check, setCheck] = useState<Check | null>(null)
  const [asking, setAsking] = useState(false)
  const [saved, setSaved] = useState<PolarSaved | null>(null)
  const nowS = useServerNow(status)()
  // what the last run chose is put back in the choices once (Restore moves nothing); a person who touched them first keeps theirs
  const touched = useRef(false)
  useEffect(() => {
    let live = true
    api<PolarSaved>('GET', '/polar/saved').then((r) => {
      if (!live) return
      setSaved(r)
      if (r.settings && !touched.current) { setDirection(r.settings.direction); setStep(r.settings.step_deg) }
    }, () => {})
    return () => { live = false }
  }, [])
  const cam = status.camera
  const siteOk = !!status.site
  const mountOk = mode === 'hand' || (!!m && !m.alt_az)
  const stillOk = !!cam?.manual_exposure
  const solverOk = !!status.solver?.ready
  const key = [mode, direction, step, tube, cw, m?.pointing ? Math.round(m.pointing.ra_hours * 20) : 'x', m?.slewing ? 1 : 0, m?.park, status.capture.state, status.guiding?.state, siteOk].join('|')
  useEffect(() => {
    if (mode !== 'box' || !m || !siteOk) { setCheck(null); return }
    let live = true
    const id = window.setTimeout(() => {
      api<Check>('POST', '/polar/check', { direction, step_deg: step, ...(tube ? { tube_side: tube } : {}), counterweight_down: cw }).then((r) => { if (live) setCheck(r) }, () => { if (live) setCheck(null) })
    }, 300)
    return () => { live = false; window.clearTimeout(id) }
  }, [key]) // eslint-disable-line react-hooks/exhaustive-deps
  const refusal = mode === 'box' && check && !check.ok ? check.refusal ?? null : null
  const needSide = refusal?.key.endsWith('say_the_side') ?? false
  const needHome = refusal?.key.endsWith('near_pole_not_home') ?? false
  const items: { id: string; ok: boolean; text: string }[] = [
    { id: 'site', ok: siteOk, text: t(siteOk ? 'polarrun.chk_site_ok' : 'polarrun.chk_site_no') },
    mode === 'hand' ? { id: 'mount', ok: true, text: t('polarrun.chk_mount_hand') } : { id: 'mount', ok: mountOk, text: t(!m ? 'polarrun.chk_mount_no' : m.alt_az ? 'polarrun.chk_mount_altaz' : 'polarrun.chk_mount_ok') },
    { id: 'camera', ok: !!cam, text: t(cam ? 'polarrun.chk_camera_ok' : 'polarrun.chk_camera_no') },
    { id: 'still', ok: stillOk || !cam, text: t(stillOk ? 'polarrun.chk_frames_ok' : 'polarrun.chk_frames_no') },
    { id: 'solver', ok: solverOk, text: solverOk ? t('polarrun.chk_solver_ok') : (onDesktop(status) ? t(onMac(status) ? 'macos.solver' : 'windows.solver') : status.solver?.reason ?? t('polarrun.chk_solver_no')) },
  ]
  if (mode === 'box' && m && siteOk) items.push({ id: 'arc', ok: !refusal, text: refusal ? tr(refusal.key, refusal.params, refusal.text) : t('polarrun.chk_arc_ok') })
  const firstWhy = items.find((i) => !i.ok)?.text ?? null
  const total = Math.round(step * 2)
  const start = () => void act.run(async () => {
    await api('POST', '/polar/start', { mode, direction, step_deg: step, ...(tube ? { tube_side: tube } : {}), counterweight_down: cw, confirm: true })
    setAsking(false)
  })
  return (
    <div data-testid="polar-start">
      <p className="hint-text">{t('polarrun.how')}</p>
      <MagneticNote status={status} testId="polar-magnetic" />
      {saved && <Saved saved={saved} nowS={nowS} />}
      <div className="btnrow tight" role="group" aria-label={t('polarrun.who_turns')}>
        <button type="button" className={`grow${mode === 'box' ? ' on' : ''}`} aria-pressed={mode === 'box'} disabled={asking} onClick={() => setMode('box')}>{t('polarrun.who_box')}</button>
        <button type="button" className={`grow${mode === 'hand' ? ' on' : ''}`} aria-pressed={mode === 'hand'} disabled={asking} onClick={() => setMode('hand')}>{t('polarrun.who_hand')}</button>
      </div>
      <ul className="polar-checks" data-testid="polar-checks" aria-label={t('polarrun.checks_aria')}>{items.map((i) => <Item key={i.id} {...i} />)}</ul>
      <div className="polar-options">
        <div className="btnrow tight" role="group" aria-label={t('polarrun.direction')}>
          <button type="button" className={`grow${direction === 'west' ? ' on' : ''}`} aria-pressed={direction === 'west'} disabled={asking} data-testid="polar-dir-west" onClick={() => { touched.current = true; setDirection('west') }}>{t('polarrun.dir_west_btn')}</button>
          <button type="button" className={`grow${direction === 'east' ? ' on' : ''}`} aria-pressed={direction === 'east'} disabled={asking} data-testid="polar-dir-east" onClick={() => { touched.current = true; setDirection('east') }}>{t('polarrun.dir_east_btn')}</button>
        </div>
        <NumberField label={t('polarrun.step')} value={step} min={STEP_MIN} max={STEP_MAX} disabled={asking} onSet={(v) => { touched.current = true; setStep(v) }} />
        {needSide && (
          <label className="polar-side"><span>{t('polarrun.tube_side')}</span>
            <select value={tube} onChange={(e) => setTube(e.target.value as '' | 'west' | 'east')}><option value="">{t('polarrun.tube_side_pick')}</option><option value="east">{t('polarrun.tube_east')}</option><option value="west">{t('polarrun.tube_west')}</option></select>
          </label>
        )}
        {needHome && <label className="switch-line"><input type="checkbox" checked={cw} onChange={(e) => setCw(e.target.checked)} /> <span>{t('polarrun.cw_down')}</span></label>}
      </div>
      {mode === 'hand' && <p className="hint-text" data-testid="polar-hand-note">{t('polarrun.hand_note', { degrees: step })}</p>}
      {!asking && (
        <>
          <button type="button" className="wide primary" data-testid="polar-start-go" disabled={act.busy || !!firstWhy} aria-describedby={firstWhy ? 'why-polar' : undefined} onClick={() => (mode === 'box' ? setAsking(true) : start())}>{t(mode === 'box' ? 'polarrun.start_box' : 'polarrun.start_hand')}</button>
          {firstWhy && <p className="gate-why hint-text" id="why-polar" role="note" data-testid="polar-why">{firstWhy}</p>}
        </>
      )}
      {asking && (
        <div className="confirm" role="alertdialog" aria-label={t('polarrun.confirm_title')} data-testid="polar-start-confirm">
          <p><b>{t('polarrun.confirm_title')}</b></p>
          <p>{t('polarrun.confirm_box', { direction: dirWord(direction), step: Math.round(step), total })}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" data-testid="polar-start-cancel" onClick={() => setAsking(false)}>{t('polarrun.cancel')}</button>
            <button type="button" className="danger grow" data-testid="polar-start-confirm-go" disabled={act.busy} onClick={start}>{t('polarrun.confirm_go')}</button>
          </div>
          <StopMotion act={act} />
        </div>
      )}
      <ErrorLine error={act.err} />
    </div>
  )
}

/** Polar alignment (docs/project/deep-sky/polar-alignment.md): the box's run, drawn from `status.polar`; the page keeps only what the person is choosing. */
export function PolarRun({ status }: { status: Status }) {
  return status.polar ? <Running status={status} run={status.polar} /> : <Start status={status} />
}

/** One line for the screens that are not the polar panel (the run's card on the Monitor and on a phone): where the run is, and the two numbers while adjusting. */
export function PolarLine({ status }: { status: Status }) {
  const run = status.polar
  if (!run) return null
  const e = run.state === 'adjusting' || run.state === 'done' ? run.live?.error ?? run.measurement?.error : null
  const w = e ? liveWords(e) : null
  const text = w ? t('polarrun.line_adjust', { alt: w.alt, az: w.az }) : t(LINE[run.state], { point: run.point ?? 1, total: run.points_total })
  return <p className="ds-run-text polar-line" role="status" data-testid="polar-line" data-state={run.state}>{text}</p>
}
