import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { Disclosure, ErrorLine, useAction } from './ui'
import { t, tr } from '../i18n'
import { PolarBullseye, type Bullseye } from './PolarBullseye'

type Note = { key: string; params: Record<string, string>; text: string }
type Step = { ra_hours: number; dec_deg: number; ra_j2000_hours: number; dec_j2000_deg: number; altitude_deg: number; hour_angle_deg: number }
type Plan = { ok: boolean; step_deg?: number; refusal: Note | null; warnings: Note[]; steps: Step[] }
type Fix = { ra_j2000_hours: number; dec_j2000_deg: number; at_unix: number }
type PolarError = { axis_alt_deg: number; axis_az_deg: number; total_arcmin: number; move_alt_arcmin: number; move_az_arcmin: number }
type Measurement = { error: PolarError; fit_rms_arcmin: number; reference: Fix; points: number; bullseye: Bullseye }
type Live = { error: PolarError; bullseye: Bullseye; at: number }

const hm = (h: number) => { const m = Math.round(h * 60) % 1440; return `${String(Math.floor(m / 60)).padStart(2, '0')}h ${String(m % 60).padStart(2, '0')}m` }
const arc = (a: number) => Math.abs(a).toFixed(1)
/** Within this many arcminutes the axis counts as aligned (a few arcminutes is what a measurement from plate solves can tell). */
const ALIGNED_ARCMIN = 3

/** A live value older than this many seconds is dimmed with its age (a screw was turned and no solve has come since). */
const STALE_S = 30
/** The live updates stop after this long without a change of the error of at least `CHANGE_ARCMIN`. */
const IDLE_STOP_S = 15 * 60
const CHANGE_ARCMIN = 0.5

/** What to turn, as sentences: one key per case (the word order differs between languages). */
export function Advice({ e }: { e: PolarError }) {
  return (
    <ul className="polar-advice" data-testid="polar-advice">
      <li>{e.move_alt_arcmin >= 0 ? t('polaralign.raise_axis', { arcmin: arc(e.move_alt_arcmin) }) : t('polaralign.lower_axis', { arcmin: arc(e.move_alt_arcmin) })}</li>
      <li>{e.move_az_arcmin >= 0 ? t('polaralign.move_east', { arcmin: arc(e.move_az_arcmin) }) : t('polaralign.move_west', { arcmin: arc(e.move_az_arcmin) })}</li>
      <li><b>{e.total_arcmin <= ALIGNED_ARCMIN ? t('polaralign.aligned', { arcmin: e.total_arcmin.toFixed(1) }) : t('polaralign.total', { arcmin: e.total_arcmin.toFixed(1) })}</b></li>
    </ul>
  )
}

/**
 * Polar alignment from plate solves (docs/project/deep-sky/polar-alignment.md): solve at three or four positions of the right-ascension axis, read the
 * error of the axis on the bullseye, turn the altitude and azimuth knobs while the page solves again and again, and watch the dot go to the centre. The
 * page only asks the server for arithmetic; the mount moves only when the person presses a Go to and confirms it, or turns it by hand ("Who turns").
 */
export function PolarAlign({ status, bare = false }: { status: Status; bare?: boolean }) {
  const m = status.mount
  const [open, setOpen] = useState(bare)
  const [plan, setPlan] = useState<Plan | null>(null)
  const [who, setWho] = useState<'box' | 'hand'>('box')
  const [kept, setKept] = useState<Fix[]>([])
  const [meas, setMeas] = useState<Measurement | null>(null)
  const [live, setLive] = useState<Live | null>(null)
  const [updates, setUpdates] = useState(true)
  const [round, setRound] = useState(0)
  const [now, setNow] = useState(() => Date.now() / 1000)
  const [ask, setAsk] = useState<number | null>(null)
  const [waiting, setWaiting] = useState<null | 'point' | 'adjust'>(null)
  const startedAt = useRef(0)
  const [exposingFor, setExposingFor] = useState(false)
  const framesBefore = useRef(0)
  const prevRing = useRef<number | undefined>(undefined)
  const pending = useRef<number | null>(null) // a jump of over 30 arcminutes is shown only when the next solve agrees
  const lastChange = useRef(Date.now() / 1000)
  const { err, busy, run } = useAction()
  const solve = status.solve
  const solving = solve?.phase === 'solving'

  useEffect(() => {
    if (!open) return
    api<Plan>('GET', '/polar/plan').then(setPlan, () => setPlan(null))
  }, [open, m?.pointing ? Math.round(m.pointing.ra_hours * 10) : null, status.solver?.field_arcmin, !!status.site])

  // the age of the live value is drawn from a clock that ticks only while there is one
  useEffect(() => {
    if (!live) return
    const id = window.setInterval(() => setNow(Date.now() / 1000), 5000)
    return () => window.clearInterval(id)
  }, [!!live])

  // a solve that ends after the button was pressed is the one asked for; the picture was handed to the solver `seconds` before it ended
  useEffect(() => {
    if (!waiting || !solve || solve.phase === 'solving' || solve.at_unix < startedAt.current) return
    const kind = waiting
    setWaiting(null)
    // a failed solve of the live loop is normal (a picture taken while a knob is turned is trailed): the loop goes on
    if (solve.phase !== 'solved' || solve.ra_j2000_hours == null || solve.dec_j2000_deg == null) { if (kind === 'adjust') setRound((r) => r + 1); return }
    const fix: Fix = { ra_j2000_hours: solve.ra_j2000_hours, dec_j2000_deg: solve.dec_j2000_deg, at_unix: solve.at_unix - (solve.seconds ?? 0) }
    void run(async () => {
      if (kind === 'point') {
        const next = [...kept, fix]
        setKept(next)
        setLive(null)
        if (next.length >= total) {
          const r = await api<Measurement>('POST', '/polar/measure', { points: next })
          prevRing.current = r.bullseye.ring_arcmin
          lastChange.current = Date.now() / 1000
          setMeas(r)
        }
      } else if (meas) {
        try {
          const a = await api<{ error: PolarError; bullseye: Bullseye }>('POST', '/polar/adjust', { axis_alt_deg: meas.error.axis_alt_deg, axis_az_deg: meas.error.axis_az_deg, reference: meas.reference, point: fix, tracking: !!m?.tracking, previous_ring_arcmin: prevRing.current })
          const before = live?.error.total_arcmin ?? meas.error.total_arcmin
          const jump = Math.abs(a.error.total_arcmin - before) > 30
          if (jump && !(pending.current != null && Math.abs(pending.current - a.error.total_arcmin) < 5)) { pending.current = a.error.total_arcmin; return }
          pending.current = null
          if (Math.abs(a.error.total_arcmin - before) >= CHANGE_ARCMIN) lastChange.current = Date.now() / 1000
          prevRing.current = a.bullseye.ring_arcmin
          setLive({ error: a.error, bullseye: a.bullseye, at: Date.now() / 1000 })
        } finally { setRound((r) => r + 1) }
      }
    })
  }, [solve?.phase, solve?.at_unix])

  const reset = () => { setKept([]); setMeas(null); setLive(null); setAsk(null); setUpdates(true); prevRing.current = undefined; pending.current = null }
  const solveNow = async (kind: 'point' | 'adjust') => { startedAt.current = Date.now() / 1000 - 1; setWaiting(kind); await api('POST', '/solve', {}) }
  // the live loop needs a new picture each time: in long exposure mode it takes one itself and solves it when it is done
  const startSolve = (kind: 'point' | 'adjust') => run(async () => {
    if (kind === 'adjust' && status.camera?.manual_exposure) { framesBefore.current = status.camera.frames ?? 0; await api('POST', '/camera/expose'); setExposingFor(true); return }
    await solveNow(kind)
  })
  useEffect(() => {
    if (!exposingFor || !status.camera || status.camera.exposing || (status.camera.frames ?? 0) <= framesBefore.current) return
    setExposingFor(false)
    void run(() => solveNow('adjust'))
  }, [status.camera?.frames, status.camera?.exposing, exposingFor])
  const video = status.camera?.manual_exposure === false
  const noPicture = status.camera?.manual_exposure === true && status.camera.picture_ready === false
  const why = !m && who === 'box' ? t('polaralign.connect_the_mount') : !status.camera ? t('polaralign.open_the_camera') : !status.solver?.ready ? (status.solver?.reason ?? t('polaralign.solver_not_ready')) : video ? t('polaralign.use_still_mode') : noPicture ? t('polaralign.press_expose_first') : !status.site ? t('polaralign.no_site') : who === 'box' && plan?.refusal ? tr(plan.refusal.key, plan.refusal.params, plan.refusal.text) : null
  const total = who === 'hand' ? 3 : plan?.steps.length ?? 4
  const shown = live?.error ?? meas?.error ?? null
  const bull = live?.bullseye ?? meas?.bullseye ?? null
  const summary = shown ? t('polaralign.summary_error', { arcmin: shown.total_arcmin.toFixed(1) }) : kept.length ? t('polaralign.summary_kept', { kept: kept.length, total }) : t('polaralign.summary_idle')
  const age = live ? Math.max(0, Math.round(now - live.at)) : 0
  const stale = !!live && age > STALE_S
  const idleStopped = !!meas && now - lastChange.current > IDLE_STOP_S
  const stepDeg = Math.round(plan?.step_deg ?? 20)

  // the live loop: after a measurement, and after every adjust solve (whether it worked or not), solve again while updates are on
  useEffect(() => {
    if (!meas || !updates || waiting || exposingFor || solving || busy || why || idleStopped) return
    const id = window.setTimeout(() => void startSolve('adjust'), 1500)
    return () => window.clearTimeout(id)
  }, [!!meas, updates, round, !!waiting, exposingFor, solving, busy, !!why, idleStopped])

  const body = (
      <div data-testid="polar-panel">
        <p className="hint-text">{t('polaralign.how')}</p>
        {!meas && (
          <div className="btnrow tight" role="group" aria-label={t('polaralign.who_turns')}>
            <button type="button" className={`grow${who === 'box' ? ' on' : ''}`} aria-pressed={who === 'box'} disabled={kept.length > 0} onClick={() => setWho('box')}>{t('polaralign.who_box')}</button>
            <button type="button" className={`grow${who === 'hand' ? ' on' : ''}`} aria-pressed={who === 'hand'} disabled={kept.length > 0} onClick={() => setWho('hand')}>{t('polaralign.who_hand')}</button>
          </div>
        )}
        {plan?.warnings.map((w) => <p key={w.key} className="warn" role="note">{tr(w.key, w.params, w.text)}</p>)}
        {why && <p className="gate-why hint-text" id="why-polar" role="note">{why}</p>}
        {who === 'hand' && !meas && <p className="hint-text" data-testid="polar-hand-note">{t('polaralign.hand_note')}</p>}
        {(who === 'hand' || plan?.ok) && !meas && (
          <ol className="polar-steps">
            {Array.from({ length: total }, (_, i) => plan?.steps[i]).map((s, i) => (
              <li key={i}>
                <span>{i === 0 ? t('polaralign.step_here', { n: i + 1 }) : who === 'hand' ? t('polaralign.step_hand', { n: i + 1, deg: stepDeg }) : t('polaralign.step_goto', { n: i + 1, ra: hm(s?.ra_hours ?? 0) })}{kept.length > i ? ' ✓' : ''}</span>
                {who === 'box' && s && i > 0 && i === kept.length && ask !== i && <button type="button" className="small" disabled={busy || !!status.goto || !!m?.slewing} onClick={() => setAsk(i)}>{t('polaralign.go_there')}</button>}
                {who === 'box' && s && ask === i && (
                  <div className="confirm" role="alertdialog" aria-label={t('polaralign.go_there')}>
                    <p>{t('polaralign.goto_confirm', { n: i + 1 })}</p>
                    <div className="btnrow tight">
                      <button type="button" className="grow" onClick={() => setAsk(null)}>{t('polaralign.cancel')}</button>
                      <button type="button" className="danger grow" disabled={busy} onClick={() => void run(async () => { await api('POST', '/mount/goto', { coords: { ra_hours: s.ra_j2000_hours, dec_deg: s.dec_j2000_deg, epoch: 'j2000' }, name: t('polaralign.position_name', { n: i + 1 }), confirm: true }); setAsk(null) })}>{t('polaralign.go_there')}</button>
                    </div>
                  </div>
                )}
              </li>
            ))}
          </ol>
        )}
        {!meas && (
          <button type="button" className="wide" disabled={busy || solving || !!why || kept.length >= total} aria-describedby={why ? 'why-polar' : undefined} onClick={() => void startSolve('point')}>
            {solving && waiting ? t('polaralign.solving') : t('polaralign.solve_keep', { n: Math.min(kept.length + 1, total) })}
          </button>
        )}
        {bull && <PolarBullseye b={bull} goodArcmin={ALIGNED_ARCMIN} stale={stale} />}
        {shown && <Advice e={shown} />}
        {meas && (
          <>
            <p className="hint-text">{live ? t('polaralign.live_hint') : t('polaralign.adjust_hint')}</p>
            {live && <p className={`hint-text${stale ? ' stale' : ''}`} data-testid="polar-age">{stale ? t('polaralign.value_old', { s: age }) : t('polaralign.value_age', { s: age })}</p>}
            {idleStopped && <p className="hint-text" role="note" data-testid="polar-idle">{t('polaralign.updates_stopped')}</p>}
            <div className="btnrow tight">
              <button type="button" className="grow" aria-pressed={!updates} onClick={() => { setUpdates((u) => !u); lastChange.current = Date.now() / 1000 }}>{updates && !idleStopped ? t('polaralign.pause_updates') : t('polaralign.resume_updates')}</button>
              <button type="button" className="grow" disabled={busy || solving || !!why} onClick={() => void startSolve('adjust')}>{(solving && waiting) || exposingFor ? t('polaralign.solving') : t('polaralign.solve_again')}</button>
              <button type="button" className="grow" onClick={reset}>{t('polaralign.start_over')}</button>
            </div>
          </>
        )}
        {!meas && kept.length > 0 && <button type="button" className="small" onClick={reset}>{t('polaralign.start_over')}</button>}
        {solve?.phase === 'failed' && !waiting && kept.length > 0 && !meas && <p className="solve-fail" role="alert">{tr(solve.message_key, solve.message_params, solve.message)}</p>}
        <ErrorLine error={err} />
      </div>
  )
  return bare ? body : <Disclosure title={t('polaralign.title')} summary={summary} open={open} onToggle={setOpen}>{body}</Disclosure>
}
