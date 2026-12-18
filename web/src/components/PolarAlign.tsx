import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { Disclosure, ErrorLine, useAction } from './ui'
import { t, tr } from '../i18n'

type Note = { key: string; params: Record<string, string>; text: string }
type Step = { ra_hours: number; dec_deg: number; ra_j2000_hours: number; dec_j2000_deg: number; altitude_deg: number; hour_angle_deg: number }
type Plan = { ok: boolean; refusal: Note | null; warnings: Note[]; steps: Step[] }
type Fix = { ra_j2000_hours: number; dec_j2000_deg: number; at_unix: number }
type PolarError = { axis_alt_deg: number; axis_az_deg: number; total_arcmin: number; move_alt_arcmin: number; move_az_arcmin: number }
type Measurement = { error: PolarError; fit_rms_arcmin: number; reference: Fix; points: number }

const hm = (h: number) => { const m = Math.round(h * 60) % 1440; return `${String(Math.floor(m / 60)).padStart(2, '0')}h ${String(m % 60).padStart(2, '0')}m` }
const arc = (a: number) => Math.abs(a).toFixed(1)
/** Within this many arcminutes the axis counts as aligned (a few arcminutes is what a measurement from plate solves can tell). */
const ALIGNED_ARCMIN = 3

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
 * Polar alignment from plate solves (docs/project/polar-alignment-proposal-2026-12-17.md): solve at four positions of the right-ascension axis, read the
 * error of the axis, turn the altitude and azimuth knobs and solve again to see it fall. The page only asks the server for arithmetic; the mount moves
 * only when the person presses a Go to and confirms it.
 */
export function PolarAlign({ status, bare = false }: { status: Status; bare?: boolean }) {
  const m = status.mount
  const [open, setOpen] = useState(bare)
  const [plan, setPlan] = useState<Plan | null>(null)
  const [kept, setKept] = useState<Fix[]>([])
  const [meas, setMeas] = useState<Measurement | null>(null)
  const [live, setLive] = useState<PolarError | null>(null)
  const [ask, setAsk] = useState<number | null>(null)
  const [waiting, setWaiting] = useState<null | 'point' | 'adjust'>(null)
  const startedAt = useRef(0)
  const { err, busy, run } = useAction()
  const solve = status.solve
  const solving = solve?.phase === 'solving'

  useEffect(() => {
    if (!open) return
    api<Plan>('GET', '/polar/plan').then(setPlan, () => setPlan(null))
  }, [open, m?.pointing ? Math.round(m.pointing.ra_hours * 10) : null, status.solver?.field_arcmin, !!status.site])

  // a solve that ends after the button was pressed is the one asked for; the picture was handed to the solver `seconds` before it ended
  useEffect(() => {
    if (!waiting || !solve || solve.phase === 'solving' || solve.at_unix < startedAt.current) return
    const kind = waiting
    setWaiting(null)
    if (solve.phase !== 'solved' || solve.ra_j2000_hours == null || solve.dec_j2000_deg == null) return
    const fix: Fix = { ra_j2000_hours: solve.ra_j2000_hours, dec_j2000_deg: solve.dec_j2000_deg, at_unix: solve.at_unix - (solve.seconds ?? 0) }
    void run(async () => {
      if (kind === 'point') {
        const next = [...kept, fix]
        setKept(next)
        setLive(null)
        if (next.length >= 3) setMeas(await api<Measurement>('POST', '/polar/measure', { points: next }))
      } else if (meas) {
        const a = await api<{ error: PolarError }>('POST', '/polar/adjust', { axis_alt_deg: meas.error.axis_alt_deg, axis_az_deg: meas.error.axis_az_deg, reference: meas.reference, point: fix, tracking: !!m?.tracking })
        setLive(a.error)
      }
    })
  }, [solve?.phase, solve?.at_unix])

  const reset = () => { setKept([]); setMeas(null); setLive(null); setAsk(null) }
  const startSolve = (kind: 'point' | 'adjust') => run(async () => { startedAt.current = Date.now() / 1000 - 1; setWaiting(kind); await api('POST', '/solve', {}) })
  const video = status.camera?.manual_exposure === false
  const noPicture = status.camera?.manual_exposure === true && status.camera.picture_ready === false
  const why = !m ? t('polaralign.connect_the_mount') : !status.camera ? t('polaralign.open_the_camera') : !status.solver?.ready ? (status.solver?.reason ?? t('polaralign.solver_not_ready')) : video ? t('polaralign.use_still_mode') : noPicture ? t('polaralign.press_expose_first') : plan?.refusal ? tr(plan.refusal.key, plan.refusal.params, plan.refusal.text) : null
  const total = plan?.steps.length ?? 4
  const summary = live ? t('polaralign.summary_error', { arcmin: live.total_arcmin.toFixed(1) }) : meas ? t('polaralign.summary_error', { arcmin: meas.error.total_arcmin.toFixed(1) }) : kept.length ? t('polaralign.summary_kept', { kept: kept.length, total }) : t('polaralign.summary_idle')
  const shown = live ?? meas?.error ?? null

  const body = (
      <div data-testid="polar-panel">
        <p className="hint-text">{t('polaralign.how')}</p>
        {plan?.warnings.map((w) => <p key={w.key} className="warn" role="note">{tr(w.key, w.params, w.text)}</p>)}
        {why && <p className="gate-why hint-text" id="why-polar" role="note">{why}</p>}
        {plan?.ok && (
          <ol className="polar-steps">
            {plan.steps.map((s, i) => (
              <li key={i}>
                <span>{i === 0 ? t('polaralign.step_here', { n: i + 1 }) : t('polaralign.step_goto', { n: i + 1, ra: hm(s.ra_hours) })}{kept.length > i ? ' ✓' : ''}</span>
                {i > 0 && i === kept.length && ask !== i && <button type="button" className="small" disabled={busy || !!status.goto || !!m?.slewing} onClick={() => setAsk(i)}>{t('polaralign.go_there')}</button>}
                {ask === i && (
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
        {shown && <Advice e={shown} />}
        {meas && (
          <>
            <p className="hint-text">{live ? t('polaralign.live_hint') : t('polaralign.adjust_hint')}</p>
            <div className="btnrow tight">
              <button type="button" className="grow" disabled={busy || solving || !!why} onClick={() => void startSolve('adjust')}>{solving && waiting ? t('polaralign.solving') : t('polaralign.solve_again')}</button>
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
