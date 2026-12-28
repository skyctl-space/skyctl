import { useState, type ReactNode } from 'react'
import { api, Autofocus, Status } from '../api'
import { ErrorLine, useAction } from './ui'
import { Term } from './Term'
import { Graph, scoreVerdict } from './FocusAssist'
import { StarCurve } from './StarCurve'
import { StillButton } from './StillButton'
import { hasStars } from './StarSize'
import { t, rich, tr } from '../i18n'
import { formatTime } from '../timeofday'

/** The step sizes of the - and + buttons. Steps are the focuser's own unit: what one step is in microns depends on the focus tube and the gearing. */
const STEPS = ['10', '50', '200', '1000'] as const

const clock = (unix: number) => formatTime(new Date(unix * 1000))
const sameDay = (unix: number) => new Date(unix * 1000).toDateString() === new Date().toDateString()
/** A Find focus looks this far either side of its wide pass's result in its fine pass (a quarter of the wide range, 25 to 200: the server's rule). */
export const fineRange = (find: number) => Math.min(200, Math.max(25, Math.round(find / 4)))

/** What a running Sun autofocus says in its title, on the chip and in the status bar: which run, which pass, which point. */
export function runWords(af: Autofocus): { title: string; chip: string; bar: string } {
  const n = Math.min(af.step + 1, af.of), of = af.of
  if (af.mode === 'find') {
    const fine = (af.pass ?? 1) >= 2
    return fine
      ? { title: t('focustab.run_find_fine', { n, of }), chip: t('focustab.chip_find_fine', { n, of }), bar: t('focustab.bar_find_fine', { n, of }) }
      : { title: t('focustab.run_find_wide', { n, of }), chip: t('focustab.chip_find_wide', { n, of }), bar: t('focustab.bar_find_wide', { n, of }) }
  }
  if (af.mode === 'refocus') return { title: t('focustab.run_refocus', { n, of }), chip: t('focustab.chip_refocus', { n, of }), bar: t('focustab.bar_refocus', { n, of }) }
  return { title: t('focustab.run_sweep', { n, of }), chip: t('focustab.chip_sweep', { n, of }), bar: t('focustab.bar_sweep', { n, of }) }
}

/**
 * The score of every position of a run, positions on the axis: the wide pass of a Find focus grey and dashed, the fine pass in the accent colour
 * (they differ by dash and dot, not by colour alone, so the red theme keeps them apart), where it started (dashed) and where it went (solid).
 */
export function AfCurve({ af }: { af: Autofocus }) {
  const pts = af.points
  if (pts.length < 2) return null
  const W = 300, H = 96, PX = 10, PT = 8, PB = 20
  const from = Math.min(af.pass_from ?? 0, pts.length)
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1])
  const x0 = Math.min(...xs, af.start, af.best ?? Infinity), x1 = Math.max(...xs, af.start, af.best ?? -Infinity)
  const y1 = Math.max(...ys, 1e-9)
  const X = (x: number) => PX + (x1 > x0 ? ((x - x0) / (x1 - x0)) * (W - 2 * PX) : (W - 2 * PX) / 2)
  const Y = (y: number) => H - PB - (y / y1) * (H - PB - PT)
  const line = (a: [number, number, number][]) => a.map((p) => `${X(p[0]).toFixed(1)},${Y(p[1]).toFixed(1)}`).join(' ')
  const wide = from > 0 ? pts.slice(0, from) : []
  const fine = from > 0 ? pts.slice(from) : pts
  const ticks = [x0, af.start, x1].filter((v, i, a) => a.indexOf(v) === i)
  return (
    <svg viewBox={`0 0 ${W} ${H}`} className="af-curve" role="img" data-testid="af-curve" aria-label={af.best != null ? t('focuserpanel.af_curve_label_best', { n: pts.length, best: af.best }) : t('focuserpanel.af_curve_label', { n: pts.length })}>
      <line x1={X(af.start)} x2={X(af.start)} y1={PT} y2={H - PB} stroke="var(--faint)" strokeWidth="1" strokeDasharray="3 3" />
      {wide.length > 1 && <polyline points={line(wide)} fill="none" stroke="var(--muted)" strokeWidth="1.5" strokeDasharray="4 3" />}
      {wide.map((p, i) => <circle key={`w${i}`} cx={X(p[0])} cy={Y(p[1])} r="2.5" fill="var(--muted)" />)}
      {fine.length > 1 && <polyline points={line(fine)} fill="none" stroke="var(--accent)" strokeWidth="2" />}
      {fine.map((p, i) => <circle key={`f${i}`} cx={X(p[0])} cy={Y(p[1])} r="3" fill="var(--accent)" />)}
      {af.best != null && <line x1={X(af.best)} x2={X(af.best)} y1={PT} y2={H - PB} stroke="var(--ok)" strokeWidth="2" />}
      <line x1={PX} x2={W - PX} y1={H - PB} y2={H - PB} stroke="var(--line)" strokeWidth="1" />
      {ticks.map((v) => <text key={v} x={X(v)} y={H - 6} textAnchor={v === x0 ? 'start' : v === x1 ? 'end' : 'middle'} fontSize="10" fill="var(--muted)">{Math.round(v)}</text>)}
    </svg>
  )
}

/** Where the focuser is and whether it is in focus: one badge, a word and a colour. */
function Badge({ status }: { status: Status }) {
  const f = status.focuser!
  const af = f.autofocus
  const stars = hasStars(status)
  const running = stars ? status.star_focus?.phase === 'running' : af?.state === 'running'
  const found = f.found
  if (running) return <span className="fo-badge live" data-testid="focus-badge">{t('focustab.badge_focusing')}</span>
  if (af && af.state === 'failed') return <span className="fo-badge warn" data-testid="focus-badge">{t('focustab.badge_failed')}</span>
  if (found && sameDay(found.at_unix)) {
    return found.position === f.position
      ? <span className="fo-badge ok" data-testid="focus-badge">{t('focustab.badge_in_focus', { time: clock(found.at_unix) })}</span>
      : <span className="fo-badge warn" data-testid="focus-badge">{t('focustab.badge_moved', { time: clock(found.at_unix) })}</span>
  }
  return <span className="fo-badge" data-testid="focus-badge">{t('focustab.badge_none')}</span>
}

/** The score in one line: the number and its error, the verdict (paused during an autofocus) and a small history. */
function ScoreLine({ status, running }: { status: Status; running: boolean }) {
  const { err, run } = useAction()
  const f = status.focus
  if (!status.camera) return <p className="hint-text" data-tour="focus">{t('focusassist.open_the_camera_first')}</p>
  if (!f?.enabled) {
    return (
      <div className="fo-score off" data-tour="focus">
        <p className="hint-text">{t('focustab.score_off')} <Term id="focus-score" /></p>
        <button type="button" className="quiet" onClick={() => run(() => api('PUT', '/focus', { enabled: true }))}>{t('focusassist.show_the_score')}</button>
        <ErrorLine error={err} />
      </div>
    )
  }
  const verdict = running ? '' : scoreVerdict(f).text
  return (
    <div className="fo-score" data-tour="focus" aria-live="polite">
      <div className="fo-score-num">
        <b>{f.lucky != null ? f.lucky.toFixed(2) : '–'}{f.lucky_err != null && f.lucky_err > 0 ? <small> ± {f.lucky_err.toFixed(2)}</small> : null}</b>
        <span className="muted">{running ? t('focustab.verdict_paused') : <>{t('focustab.live_sharpness', { best: f.best != null ? f.best.toFixed(2) : '–' })}{verdict ? ` · ${verdict}` : ''}</>}</span>
        <Term id="focus-score" />
      </div>
      <div aria-hidden="true" className="fo-score-graph"><Graph history={f.history} best={f.best ?? null} small /></div>
      {f.note && !running && <div className="warn-text" role="status">{f.note}</div>}
    </div>
  )
}

/**
 * The operational part of the Focus tab with a focuser (ADR 0078): where it is and whether it is in focus, the pad, the score, and Find focus and
 * Refocus, which become the run block while one runs and the result block after it. Everything set once is in the Setup rows below.
 */
export function FocusOps({ status }: { status: Status }) {
  const { err, run } = useAction()
  const f = status.focuser!
  const af = f.autofocus
  const stars = hasStars(status)
  const sf = status.star_focus ?? null
  const running = stars ? sf?.phase === 'running' : af?.state === 'running'
  const recording = status.capture.state !== 'idle'
  const camera = !!status.camera
  const still = !!status.camera?.manual_exposure
  const handOff = f.hand_control ? t('focuserpanel.the_focuser_is_being_turned') : null
  const moveOff = recording ? t('focuserpanel.the_focuser_does_not_move') : handOff
  const why = recording ? t('focuserpanel.autofocus_does_not_run_while') : !camera ? t('focuserpanel.autofocus_judges_the_picture_open') : stars && !still ? t('focuserpanel.star_autofocus_needs_still') : handOff
  const ranges = f.ranges ?? { find: 400, find_set: false, refocus: 100, refocus_set: false, refocus_learned: false }
  const foundToday = !!f.found && sameDay(f.found.at_unix)
  const [step, setStepNow] = useState(() => { const v = Number(localStorage.getItem('focus.step')); return (STEPS as readonly string[]).includes(String(v)) ? v : 50 })
  const setStep = (v: string) => { localStorage.setItem('focus.step', v); setStepNow(Number(v)) }
  const move = (by: number) => run(() => api('POST', '/focuser/move', { by }))
  const find = () => stars
    ? run(() => api('POST', '/night/autofocus', { span: 2 * ranges.find, then_finer: true }))
    : run(() => api('POST', '/focuser/autofocus', { mode: 'find' }))
  const refocus = () => run(() => api('POST', '/focuser/autofocus', { mode: 'refocus' }))
  const stop = () => run(() => api('POST', stars ? '/night/autofocus/stop' : '/focuser/autofocus/stop'))
  // Find focus is the primary until focus was found today with this optical setup; then Refocus is what you do next
  const refocusFirst = foundToday && !stars
  const refocusWhy = stars ? t('focustab.refocus_stars') : why
  const result = !stars && af && af.state !== 'running' ? af : null
  const w = af && af.state === 'running' && !stars ? runWords(af) : null
  return (
    <div className="focus-ops" data-testid="focus-ops">
      <div className="fo-head" data-tour="focuser" role="group" aria-label={t('focuserpanel.focuser_position')}>
        <output aria-live="polite" className="fo-pos">{rich('focuserpanel.position_of_max_step', { position: f.position, max_step: f.max_step })}{f.temperature_c != null ? ` · ${t('focustab.temp', { temp: f.temperature_c.toFixed(1) })}` : ''}{f.moving ? <span className="muted">{' '}{t('focuserpanel.moving')}…</span> : null}</output>
        <Badge status={status} />
      </div>
      <div className="btnrow tight fo-pad">
        <button type="button" className="grow" disabled={!!moveOff || f.position <= 0} aria-describedby={moveOff ? 'focuser-why' : undefined} aria-label={t('focuserpanel.move_number_steps_down', { number: step })} onClick={() => move(-step)}>− {step}</button>
        <select className="fo-step" aria-label={t('focustab.step_size')} value={String(step)} onChange={(e) => setStep(e.target.value)}>
          {STEPS.map((s) => <option key={s} value={s}>{s}</option>)}
        </select>
        <button type="button" className="grow" disabled={!!moveOff || f.position >= f.max_step} aria-describedby={moveOff ? 'focuser-why' : undefined} aria-label={t('focuserpanel.move_number_steps_up', { number: step })} onClick={() => move(step)}>+ {step}</button>
        <button type="button" className="danger" onClick={() => run(() => api('POST', '/focuser/halt'))}>{t('focuserpanel.stop')}</button>
      </div>
      {moveOff && <p className="gate-why hint-text" id="focuser-why" role="note">{moveOff}</p>}
      <ScoreLine status={status} running={!!running} />
      {running && !stars && af && w && (
        <div className="fo-run" role="status" aria-live="polite" data-testid="af-run">
          <p className="fo-run-title"><b>{w.title}</b></p>
          {af.mode === 'find'
            ? (
              <div className="fo-prog" aria-hidden="true">
                <div><span>{t('focustab.prog_wide', { span: ranges.find })}{(af.pass ?? 1) >= 2 ? <b className="ok"> · {t('focustab.prog_done')}</b> : null}</span><i style={{ width: `${(af.pass ?? 1) >= 2 ? 100 : (100 * af.step) / Math.max(1, af.of)}%` }} /></div>
                <div><span>{t('focustab.prog_fine', { span: fineRange(ranges.find) })}{(af.pass ?? 1) >= 2 ? ` · ${t('focustab.prog_n_of', { n: Math.min(af.step + 1, af.of), of: af.of })}` : ''}</span><i style={{ width: `${(af.pass ?? 1) >= 2 ? (100 * af.step) / Math.max(1, af.of) : 0}%` }} /></div>
              </div>
            )
            : <div className="fo-prog single" aria-hidden="true"><div><i style={{ width: `${(100 * af.step) / Math.max(1, af.of)}%` }} /></div></div>}
          <p className="hint-text fo-run-msg">{tr(af.message_key, af.message_params, af.message)}</p>
          <AfCurve af={af} />
          <button type="button" className="danger wide" onClick={stop}>{t('focuserpanel.stop_autofocus')}</button>
          <p className="hint-text">{t('focustab.stop_puts_back', { start: af.start })}</p>
        </div>
      )}
      {running && stars && sf && (
        <div className="fo-run" role="status" aria-live="polite" data-testid="star-autofocus">
          <p className="fo-run-title"><b>{t('focuserpanel.star_autofocus_progress', { pass: sf.pass, passes: sf.passes, done: sf.points.length, total: sf.planned })}</b></p>
          <StarCurve points={sf.points} best={sf.best} />
          <button type="button" className="danger wide" onClick={stop}>{t('focuserpanel.stop_autofocus')}</button>
        </div>
      )}
      {!running && result && <ResultBlock af={result} f={f} run={run} />}
      {!running && stars && sf && (
        <div role="status" aria-live="polite" data-testid="star-autofocus">
          <p className={sf.phase === 'failed' ? 'solve-fail' : 'hint-text'} data-testid="star-autofocus-result">{tr(sf.message_key, sf.message_params, sf.message)}</p>
          <StarCurve points={sf.points} best={sf.best} />
        </div>
      )}
      {!running && (
        <>
          {!stars && <RefocusLine f={f} run={run} />}
          <div className="btnrow fo-actions">
            <button type="button" className={`grow fo-act${refocusFirst ? '' : ' primary'}`} data-testid="find-focus" disabled={!!why} aria-describedby={why ? 'af-why' : undefined} onClick={find}><b>{t('focustab.find_focus')}</b><small>{t('focustab.find_sub')}</small></button>
            <button type="button" className={`grow fo-act${refocusFirst ? ' primary' : ''}`} data-testid="refocus" disabled={!!refocusWhy} aria-describedby={refocusWhy ? 'af-why' : undefined} onClick={refocus}><b>{t('focustab.refocus')}</b><small>{t('focustab.refocus_sub')}</small></button>
          </div>
          {(why || refocusWhy) && <p className="gate-why hint-text" id="af-why" role="note">{why ?? refocusWhy}</p>}
          {stars && !still && camera && !recording && <StillButton status={status} />}
          {!why && !result && !sf && <p className="hint-text">{stars ? t('focustab.find_hint_stars', { find: ranges.find }) : refocusFirst ? t('focustab.refocus_hint', { refocus: ranges.refocus }) : t('focustab.find_hint', { find: ranges.find, fine: fineRange(ranges.find) })}</p>}
        </>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/**
 * Refocus during a recording (D7): the space between the pad and the buttons that is always there (the screen does not move, ADR 0022). With no recording
 * it holds one quiet line; while one runs it says when the next refocus is, why one was held back, or that it stopped for this recording.
 */
export function RefocusLine({ f, run }: { f: NonNullable<Status['focuser']>; run: ReturnType<typeof useAction>['run'] }) {
  const r = f.refocus
  if (!r) return null
  const soft = r.trigger === 'softer'
  const last = r.last && (r.last.outcome === 'moved' ? t('focustab.rf_last_moved', { time: clock(r.last.at_unix), from: r.last.from, to: r.last.to }) : r.last.outcome === 'kept' ? t('focustab.rf_last_kept', { time: clock(r.last.at_unix), to: r.last.to }) : null)
  let cls = 'quiet', label: string | null = null, big: string | null = null, sub: string | null = null, action: ReactNode = null
  if (r.state === 'off') big = t('focustab.rf_line_off')
  else if (r.state === 'idle') big = soft ? t('focustab.rf_line_idle_softer', { pct: r.softer_pct }) : t('focustab.rf_line_idle_interval', { min: r.interval_min })
  else if (r.state === 'held') {
    cls = 'hold'; label = t('focustab.rf_held')
    big = r.next_unix ? t('focustab.rf_held_big', { time: clock(r.next_unix) }) : null
    sub = r.hold ? t(`focustab.rf_hold_${r.hold}`) : null
  } else if (r.state === 'stopped') {
    cls = 'warn'; label = t('focustab.rf_stopped'); big = t('focustab.rf_stopped_big'); sub = t('focustab.rf_stopped_sub')
    action = <button type="button" onClick={() => run(() => api('PUT', '/focuser/autofocus/during-recording', { try_now: true }))}>{t('focustab.rf_try_now')}</button>
  } else {
    label = t('focustab.rf_next')
    if (soft) {
      big = t('focustab.rf_softer_big', { pct: r.softer_pct })
      sub = r.softer_now_pct != null ? t('focustab.rf_softer_now', { now: r.softer_now_pct }) : t('focustab.rf_softer_watching')
    } else if (r.next_unix) {
      big = t('focustab.rf_next_at', { time: clock(r.next_unix), min: Math.max(0, Math.round((r.next_unix * 1000 - Date.now()) / 60000)) })
      sub = t('focustab.rf_next_sub')
    }
  }
  if (r.state === 'waiting' || r.state === 'stopped') sub = [sub, last].filter(Boolean).join(' ') || null
  return (
    <div className={`fo-refocus ${cls}`} data-testid="refocus-line" data-state={r.state} role="status" aria-live="polite">
      <div className="fo-rf-text">
        {label && <small className="fo-rf-label">{label}</small>}
        {big && <b className="fo-rf-big">{big}</b>}
        {sub && <span className="hint-text">{sub}</span>}
      </div>
      {action}
    </div>
  )
}

/** How a run ended, said where the decision is made: what it found, how far it moved, the score before and after, Save and Undo. */
function ResultBlock({ af, f, run }: { af: Autofocus; f: NonNullable<Status['focuser']>; run: ReturnType<typeof useAction>['run'] }) {
  const where = f.position
  const title = af.state === 'done'
    ? (af.mode === 'refocus' ? t('focustab.result_refocused', { position: where }) : t('focustab.result_found', { position: where }))
    : af.state === 'kept' ? t('focustab.result_kept', { start: af.start })
    : af.state === 'stopped' ? t('focustab.result_stopped')
    : t('focustab.result_failed')
  return (
    <div className={`fo-result af-${af.state}`} role="status" aria-live="polite" data-testid="af-result">
      {af.state === 'done'
        ? <p className="fo-run-title"><b>{tr(af.message_key, af.message_params, af.message)}</b>{af.after_flip && <> {t('focuserpanel.after_the_flip')}</>}</p>
        : <>
          <p className="fo-run-title"><b>{title}</b>{af.after_flip && <> {t('focuserpanel.after_the_flip')}</>}</p>
          <p className="fo-result-msg">{tr(af.message_key, af.message_params, af.message)}</p>
        </>}
      <AfCurve af={af} />
      {af.state === 'done' && (
        <div className="btnrow tight">
          {f.setup && <button type="button" className="grow" disabled={f.moving} onClick={() => run(() => api('POST', '/focuser/save-position'))}>{t('focustab.save_for', { setup: f.setup })}</button>}
          {f.undo_to != null && <button type="button" className="quiet grow" data-testid="af-undo" disabled={f.moving} onClick={() => run(() => api('POST', '/focuser/autofocus/undo'))}>{t('focustab.undo_back_to', { position: f.undo_to })}</button>}
        </div>
      )}
    </div>
  )
}
