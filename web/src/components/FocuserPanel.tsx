import { useEffect, useState } from 'react'
import { api, Autofocus, Status } from '../api'
import { Disclosure, ErrorLine, Field, Segmented, Switch, useAction } from './ui'
import { t, rich, tr } from '../i18n'
import { StarCurve } from './StarCurve'
import { hasStars } from './StarSize'
import { StillButton } from './StillButton'

interface Found { driver: string; id: string; name: string }

/** The step sizes of the - and + buttons. Steps are the focuser's own unit: what one step is in microns depends on the focus tube and the gearing. */
const STEPS = ['10', '50', '200', '1000'] as const
/** The autofocus range: how far either side of where the focuser is it looks. */
const RANGES = ['200', '400', '800', '1600'] as const

/**
 * The electronic focuser (ZWO EAF) on the Focus tab: where it is, small moves, a position to go to, stop, the position that was in focus with the
 * active optical setup, and the settings it keeps (maximum, backlash, direction, beep). It never moves by itself, and it does not move while a
 * recording runs (the focus would change under the frames): the controls are greyed with the reason written under them.
 */
export function FocuserPanel({ status, part }: { status: Status | null; /** 'advanced': the saved position, go to and the settings only (the deep-sky Focuser Inspector's Advanced fold) */ part?: 'pad' | 'rest' | 'advanced' }) {
  const f = status?.focuser ?? null
  const { err, run } = useAction()
  const recording = !!status && status.capture.state !== 'idle'
  const [step, setStep] = useState<(typeof STEPS)[number]>('50')
  const [goto, setGoto] = useState('')
  const [range, setRange] = useState<(typeof RANGES)[number]>('400')
  const [finer, setFiner] = useState(true)
  const [list, setList] = useState<Found[]>([])
  const [sel, setSel] = useState('')
  const [zeroAsk, setZeroAsk] = useState(false)
  const [maxStep, setMaxStep] = useState('')
  const [backlash, setBacklash] = useState('')
  // the settings boxes follow the focuser until they are edited
  useEffect(() => { if (f) { setMaxStep(String(f.max_step)); setBacklash(String(f.backlash)) } }, [f?.max_step, f?.backlash]) // eslint-disable-line react-hooks/exhaustive-deps

  // what was found, listed as soon as there is no focuser (like the camera): a real one is chosen first, the simulator is there to try the screen
  const rescan = () => run(async () => {
    const l = await api<Found[]>('GET', '/focusers')
    setList(l)
    setSel((cur) => (cur && l.some((d) => `${d.driver}|${d.id}` === cur) ? cur : l.length ? (([d]) => `${d.driver}|${d.id}`)([l.find((d) => d.driver !== 'simulator') ?? l[0]]) : ''))
  })
  const missing = !f
  useEffect(() => { if (missing) rescan() }, [missing]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!f) {
    return (
      <div>
        <p className="hint-text">{t('focuserpanel.no_focuser_is_connected_a')}</p>
        <div className="field">
          <label htmlFor="foc-pick">{t('focuserpanel.available_focusers')}</label>
          <select id="foc-pick" value={sel} onChange={(e) => setSel(e.target.value)}>
            {list.length === 0 && <option value="">{t('focuserpanel.no_focusers_found')}</option>}
            {list.map((d) => <option key={d.driver + d.id} value={`${d.driver}|${d.id}`}>{d.name} [{d.driver}]</option>)}
            {status?.eaf_needs_macos != null && <option value="eaf-unavailable" disabled>ZWO EAF [eaf]</option>}
          </select>
          {status?.eaf_needs_macos != null && <p className="hint-text">{t('focuserpanel.zwo_eaf_needs_macos', { version: status.eaf_needs_macos })}</p>}
        </div>
        <div className="btnrow">
          <button type="button" onClick={rescan}>{t('focuserpanel.rescan')}</button>
          <button type="button" className="primary grow" disabled={!sel} onClick={() => { const [driver, id] = sel.split('|'); run(() => api('POST', '/focuser/open', { driver, id })) }}>{t('focuserpanel.connect_focuser')}</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }

  const off = recording ? t('focuserpanel.the_focuser_does_not_move') : f.hand_control ? t('focuserpanel.the_focuser_is_being_turned') : null
  const move = (body: { to?: number; by?: number }) => run(() => api('POST', '/focuser/move', body))
  const n = parseInt(step, 10)
  const pct = f.max_step > 0 ? Math.min(100, (f.position / f.max_step) * 100) : 0
  const goTo = goto.trim() === '' ? null : Number(goto)
  const goOk = goTo != null && Number.isInteger(goTo) && goTo >= 0 && goTo <= f.max_step
  const differs = f.setup_position != null && f.setup_position !== f.position
  const settings = (
    <>
        <div className="grid2">
          <Field label={t('focuserpanel.maximum_position')} hint={t('focuserpanel.up_to_hardware_max_step', { hardware_max_step: f.hardware_max_step })}>{(id) => <input id={id} type="number" inputMode="numeric" min={1} max={f.hardware_max_step} value={maxStep} onChange={(e) => setMaxStep(e.target.value)} />}</Field>
          <Field label={t('focuserpanel.backlash')} hint={t('focuserpanel.extra_steps_when_the_direction')}>{(id) => <input id={id} type="number" inputMode="numeric" min={0} max={999} value={backlash} onChange={(e) => setBacklash(e.target.value)} />}</Field>
        </div>
        <button type="button" className="wide" disabled={maxStep === String(f.max_step) && backlash === String(f.backlash)} onClick={() => run(() => api('PUT', '/focuser/settings', { max_step: parseInt(maxStep, 10), backlash: parseInt(backlash, 10) }))}>{t('focuserpanel.apply_maximum_and_backlash')}</button>
        <Switch label={t('focuserpanel.reverse_direction')} checked={f.reverse} onChange={(v) => run(() => api('PUT', '/focuser/settings', { reverse: v }))} hint={t('focuserpanel.swaps_which_way_moves')} />
        <Switch label={t('focuserpanel.beep_when_it_moves')} checked={f.beep} onChange={(v) => run(() => api('PUT', '/focuser/settings', { beep: v }))} hint={t('focuserpanel.the_focuser_s_own_beeper')} />
        {zeroAsk
          ? (
            <div role="group" aria-label={t('focuserpanel.set_zero_ask_label')} className="focuser-zero-ask">
              <p className="hint-text">{t('focuserpanel.call_the_present_position_position', { position: f.position })}</p>
              <div className="btnrow tight">
                <button type="button" className="grow" onClick={() => setZeroAsk(false)}>{t('focuserpanel.set_zero_cancel')}</button>
                <button type="button" className="primary grow" disabled={!!off || f.moving} onClick={() => { setZeroAsk(false); run(() => api('PUT', '/focuser/settings', { position: 0 })) }}>{t('focuserpanel.set_zero_yes')}</button>
              </div>
            </div>
          )
          : <button type="button" className="wide" disabled={!!off || f.moving} onClick={() => setZeroAsk(true)}>{t('focuserpanel.set_the_present_position_as')}</button>}
    </>
  )
  return (
    <div className="focuser">
      {f.driver === 'gemini' && <p className="hint-text" role="note">{t('focuserpanel.this_driver_for_the_gemini')}</p>}
      {(part === undefined || part === 'pad') && (
    <>
      <div className="focuser-pos" role="group" aria-label={t('focuserpanel.focuser_position')}>
        <output aria-live="polite">{rich('focuserpanel.position_of_max_step', { position: f.position, max_step: f.max_step })}{f.moving ? <span className="muted">{' '}{t('focuserpanel.moving')}{f.target != null ? t('focuserpanel.to_target', { target: f.target }) : ''}…</span> : null}</output>
        <div className="focuser-bar" aria-hidden="true"><div style={{ width: `${pct}%` }} /></div>
        {f.temperature_c != null && <p className="hint-text focuser-temp">{t('focuserpanel.temp_at_focuser', { temp: f.temperature_c.toFixed(1) })}</p>}
      </div>
      <Segmented label={t('focuserpanel.step')} value={step} onChange={setStep} options={STEPS.map((s) => ({ id: s, label: s }))} />
      <div className="btnrow tight">
        <button type="button" className="grow" disabled={!!off || f.position <= 0} aria-describedby={off ? 'focuser-why' : undefined} aria-label={t('focuserpanel.move_number_steps_down', { number: n })} onClick={() => move({ by: -n })}>− {n}</button>
        <button type="button" className="grow" disabled={!!off || f.position >= f.max_step} aria-describedby={off ? 'focuser-why' : undefined} aria-label={t('focuserpanel.move_number_steps_up', { number: n })} onClick={() => move({ by: n })}>+ {n}</button>
        <button type="button" className="danger" onClick={() => run(() => api('POST', '/focuser/halt'))}>{t('focuserpanel.stop')}</button>
      </div>
      {off && <p className="gate-why hint-text" id="focuser-why" role="note">{off}</p>}
      <ErrorLine error={err} />
    </>
      )}
      {part !== 'pad' && (
    <>
      {part !== 'advanced' && (
      <div className="focuser-af">
        <h4>{t('focuserpanel.autofocus')}</h4>
        {(() => {
          const stars = hasStars(status)
          const sf = status?.star_focus ?? null
          const af = f.autofocus
          const running = stars ? sf?.phase === 'running' : af?.state === 'running'
          const camera = !!status?.camera
          const still = !!status?.camera?.manual_exposure
          const why = recording ? t('focuserpanel.autofocus_does_not_run_while') : !camera ? t('focuserpanel.autofocus_judges_the_picture_open') : stars && !still ? t('focuserpanel.star_autofocus_needs_still') : off
          const start = () => stars
            ? run(() => api('POST', '/night/autofocus', { span: 2 * parseInt(range, 10), then_finer: finer }))
            : run(() => api('POST', '/focuser/autofocus', { span: parseInt(range, 10) }))
          const stop = () => run(() => api('POST', stars ? '/night/autofocus/stop' : '/focuser/autofocus/stop'))
          return (
            <>
              <Segmented label={t('focuserpanel.look_this_far_either_side')} value={range} onChange={setRange} disabled={running} options={RANGES.map((s) => ({ id: s, label: `±${s}` }))} />
              {stars && <Switch label={t('focuserpanel.then_a_finer_pass')} checked={finer} disabled={running} onChange={setFiner} hint={t('focuserpanel.then_a_finer_pass_hint')} />}
              <div className="btnrow tight">
                {running
                  ? <button type="button" className="danger grow" onClick={stop}>{t('focuserpanel.stop_autofocus')}</button>
                  : <button type="button" className="grow" data-testid="autofocus-start" disabled={!!why} aria-describedby={why ? 'af-why' : undefined} onClick={start}>{stars ? t('focuserpanel.start_autofocus_on_stars') : t('focuserpanel.start_autofocus')}</button>}
              </div>
              {why && !running && <p className="gate-why hint-text" id="af-why" role="note">{why}</p>}
              {stars && !still && camera && !recording && !running && <StillButton status={status} />}
              {!why && !(stars ? sf : af) && <p className="hint-text">{stars ? t('focuserpanel.star_autofocus_hint') : t('focuserpanel.it_moves_the_focuser_through')}</p>}
              {stars && sf && (
                <div role="status" aria-live="polite" data-testid="star-autofocus">
                  {sf.phase === 'running'
                    ? <p><b>{t('focuserpanel.star_autofocus_progress', { pass: sf.pass, passes: sf.passes, done: sf.points.length, total: sf.planned })}</b></p>
                    : <p className={sf.phase === 'failed' ? 'solve-fail' : 'hint-text'} data-testid="star-autofocus-result">{tr(sf.message_key, sf.message_params, sf.message)}</p>}
                  <StarCurve points={sf.points} best={sf.best} />
                </div>
              )}
              {!stars && af && <AutofocusResult af={af} />}
              {!stars && af?.state === 'done' && !running && (
                <button type="button" className="wide" disabled={!!why} onClick={() => run(() => api('POST', '/focuser/autofocus', { span: 100, points: 9, bursts: 6 }))}>{t('focuserpanel.finer_pass_100_around_here')}</button>
              )}
            </>
          )
        })()}
      </div>
      )}
      {part === 'advanced' && off && <p className="gate-why hint-text" id="focuser-why" role="note">{off}</p>}
      <div className="focuser-setup">
        <p className="hint-text" id="focuser-setup-why">
          {f.setup ? <>{rich('focuserpanel.optical_setup_setup', { setup: f.setup })}{' '}{f.setup_position != null ? <>{rich('focuserpanel.in_focus_at_setup_position', { setup_position: f.setup_position })}{differs ? <>{t('focuserpanel.the_focuser_is_at_position', { position: f.position })}</> : <>{t('focuserpanel.as_now')}</>}</> : t('focuserpanel.no_focus_position_saved_yet')}.</> : t('focuserpanel.no_optical_setup_is_active')}
        </p>
        <div className="btnrow tight">
          <button type="button" className="grow" disabled={!f.setup || f.moving} title={f.setup ? undefined : t('focuserpanel.choose_or_save_an_optical')} onClick={() => run(() => api('POST', '/focuser/save-position'))}>{t('focuserpanel.save_position_for_this_setup')}</button>
          <button type="button" className="grow" disabled={!!off || f.setup_position == null || !differs} aria-describedby={off ? 'focuser-why' : f.setup_position == null || !differs ? 'focuser-setup-why' : undefined} onClick={() => move({ to: f.setup_position! })}>{t('focuserpanel.go_to')}{' '}{f.setup_position ?? t('focuserpanel.saved_word')}</button>
        </div>
      </div>
      <div className="btnrow tight">
        <Field label={t('focuserpanel.go_to_position')}>{(id) => <input id={id} type="number" inputMode="numeric" min={0} max={f.max_step} value={goto} placeholder={String(f.position)} onChange={(e) => setGoto(e.target.value)} />}</Field>
        <button type="button" disabled={!!off || !goOk} aria-describedby={off ? 'focuser-why' : !goOk ? 'focuser-go-why' : undefined} onClick={() => goOk && move({ to: goTo! }).then(() => setGoto(''))}>{t('focuserpanel.go')}</button>
      </div>
      {!off && !goOk && <p className="gate-why hint-text" id="focuser-go-why" role="note">{t('focuserpanel.type_a_position', { max_step: f.max_step })}</p>}
      {part === 'advanced' ? settings : <Disclosure title={t('focuserpanel.focuser_settings')} summary={t('focuserpanel.maximum_max_step_backlash_backlash', { max_step: f.max_step, backlash: f.backlash, reverse: f.reverse ? t('focuserpanel.reversed') : '', beep: f.beep ? '' : t('focuserpanel.quiet') })}>{settings}</Disclosure>}
      {part !== 'advanced' && (
      <div className="btnrow tight">
        <button type="button" className="quiet" onClick={() => run(() => api('POST', '/focuser/close'))}>{t('focuserpanel.disconnect')}</button>
      </div>
      )}
      <ErrorLine error={err} />
    </>
      )}
    </div>
  )
}

/** The sweep so far or as it ended: a line of what it is doing, and the score at each position with the chosen one marked. */
function AutofocusResult({ af }: { af: Autofocus }) {
  const pts = af.points
  const W = 300, H = 90, P = 8
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1])
  const x0 = Math.min(...xs, af.best ?? Infinity), x1 = Math.max(...xs, af.best ?? -Infinity)
  const y1 = Math.max(...ys, 1e-9)
  const X = (x: number) => P + (x1 > x0 ? ((x - x0) / (x1 - x0)) * (W - 2 * P) : (W - 2 * P) / 2)
  const Y = (y: number) => H - P - (y / y1) * (H - 2 * P)
  return (
    <div className={`af-result af-${af.state}`} role="status" aria-live="polite">
      <p><b>{af.state === 'running' ? t('focuserpanel.autofocus_point_step_of_of', { step: Math.min(af.step + 1, af.of), of: af.of }) : af.state === 'done' ? t('focuserpanel.autofocus_done') : af.state === 'stopped' ? t('focuserpanel.autofocus_stopped') : af.state === 'kept' ? t('focuserpanel.autofocus_kept') : t('focuserpanel.autofocus_failed')}</b>{af.after_flip && <> {t('focuserpanel.after_the_flip')}</>}</p>
      <p className="hint-text">{tr(af.message_key, af.message_params, af.message)}</p>
      {pts.length > 1 && (
        <svg viewBox={`0 0 ${W} ${H}`} className="af-curve" role="img" aria-label={af.best != null ? t('focuserpanel.af_curve_label_best', { n: pts.length, best: af.best }) : t('focuserpanel.af_curve_label', { n: pts.length })}>
          <polyline points={pts.map((p) => `${X(p[0])},${Y(p[1])}`).join(' ')} fill="none" stroke="currentColor" strokeWidth="1.5" />
          {pts.map((p, i) => <circle key={i} cx={X(p[0])} cy={Y(p[1])} r="2.5" fill="currentColor" />)}
          {af.best != null && <line x1={X(af.best)} x2={X(af.best)} y1={P} y2={H - P} stroke="var(--accent)" strokeWidth="2" />}
        </svg>
      )}
    </div>
  )
}
