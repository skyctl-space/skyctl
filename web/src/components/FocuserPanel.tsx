import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Field, Segmented, Switch, useAction } from './ui'
import { t, rich } from '../i18n'

interface Found { driver: string; id: string; name: string }

/** The step sizes of the - and + buttons. Steps are the focuser's own unit: what one step is in microns depends on the focus tube and the gearing. */
const STEPS = ['10', '50', '200', '1000'] as const

/**
 * The electronic focuser (ZWO EAF) on the Focus tab: where it is, small moves, a position to go to, stop, the position that was in focus with the
 * active optical setup, and the settings it keeps (maximum, backlash, direction, beep). It never moves by itself, and it does not move while a
 * recording runs (the focus would change under the frames): the controls are greyed with the reason written under them.
 */
export function FocuserPanel({ status, part }: { status: Status | null; /** `pad`: where it is and the step buttons (the deep-sky Focus screen's; the solar Focus tab has its own in `FocusOps`); `saved`: the saved position and Go to; `device`: the settings and Disconnect (the Focus tab's Setup rows); `advanced`: the saved position, Go to and the settings (the deep-sky Focuser Inspector's Advanced fold); none: the connect form */ part?: 'pad' | 'saved' | 'device' | 'advanced' }) {
  const f = status?.focuser ?? null
  const { err, run } = useAction()
  const recording = !!status && status.capture.state !== 'idle'
  const [step, setStep] = useState<(typeof STEPS)[number]>('50')
  const [goto, setGoto] = useState('')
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
      {part === 'pad' && (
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
        </>
      )}
      {part === 'advanced' && off && <p className="gate-why hint-text" id="focuser-why" role="note">{off}</p>}
      {(part === 'saved' || part === 'advanced') && (
        <>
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
        </>
      )}
      {(part === 'advanced' || part === 'device') && settings}
      {part === 'device' && (
        <div className="btnrow tight">
          <button type="button" className="quiet" onClick={() => run(() => api('POST', '/focuser/close'))}>{t('focuserpanel.disconnect')}</button>
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
