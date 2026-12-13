import { useEffect, useState } from 'react'
import { api, Autofocus, Status } from '../api'
import { Disclosure, ErrorLine, Field, Segmented, Switch, useAction } from './ui'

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
export function FocuserPanel({ status }: { status: Status | null }) {
  const f = status?.focuser ?? null
  const { err, run } = useAction()
  const recording = !!status && status.capture.state !== 'idle'
  const [step, setStep] = useState<(typeof STEPS)[number]>('50')
  const [goto, setGoto] = useState('')
  const [range, setRange] = useState<(typeof RANGES)[number]>('400')
  const [list, setList] = useState<Found[]>([])
  const [sel, setSel] = useState('')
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
        <p className="hint-text">No focuser is connected. A ZWO EAF on the camera's USB hub is found by itself when it is plugged in; if it is not, press Rescan.</p>
        <div className="field">
          <label htmlFor="foc-pick">Focuser</label>
          <select id="foc-pick" value={sel} onChange={(e) => setSel(e.target.value)}>
            {list.length === 0 && <option value="">no focusers found</option>}
            {list.map((d) => <option key={d.driver + d.id} value={`${d.driver}|${d.id}`}>{d.name} [{d.driver}]</option>)}
          </select>
        </div>
        <div className="btnrow">
          <button type="button" onClick={rescan}>Rescan</button>
          <button type="button" className="primary grow" disabled={!sel} onClick={() => { const [driver, id] = sel.split('|'); run(() => api('POST', '/focuser/open', { driver, id })) }}>Connect focuser</button>
        </div>
        <ErrorLine error={err} />
      </div>
    )
  }

  const off = recording ? 'The focuser does not move while a recording runs: it would spoil the frames being taken. Stop the recording first.' : f.hand_control ? 'The focuser is being turned with its hand controller.' : null
  const move = (body: { to?: number; by?: number }) => run(() => api('POST', '/focuser/move', body))
  const n = parseInt(step, 10)
  const pct = f.max_step > 0 ? Math.min(100, (f.position / f.max_step) * 100) : 0
  const goTo = goto.trim() === '' ? null : Number(goto)
  const goOk = goTo != null && Number.isInteger(goTo) && goTo >= 0 && goTo <= f.max_step
  const differs = f.setup_position != null && f.setup_position !== f.position
  return (
    <div className="focuser">
      {f.driver === 'gemini' && <p className="hint-text" role="note">This driver for the Gemini focuser has been tried on one unit only (firmware 338). Try a small move up and back first, with the draw tube free, and tell us how it went (issue #185 on GitHub).</p>}
      <div className="focuser-pos" role="group" aria-label="Focuser position">
        <output aria-live="polite"><b>{f.position}</b> of {f.max_step}{f.moving ? <span className="muted"> · moving{f.target != null ? ` to ${f.target}` : ''}…</span> : null}</output>
        <div className="focuser-bar" aria-hidden="true"><div style={{ width: `${pct}%` }} /></div>
      </div>
      <Segmented label="Step" value={step} onChange={setStep} options={STEPS.map((s) => ({ id: s, label: s }))} />
      <div className="btnrow tight">
        <button type="button" className="grow" disabled={!!off || f.position <= 0} aria-describedby={off ? 'focuser-why' : undefined} aria-label={`Move ${n} steps down`} onClick={() => move({ by: -n })}>− {n}</button>
        <button type="button" className="grow" disabled={!!off || f.position >= f.max_step} aria-describedby={off ? 'focuser-why' : undefined} aria-label={`Move ${n} steps up`} onClick={() => move({ by: n })}>+ {n}</button>
        <button type="button" className="danger" disabled={!f.moving} onClick={() => run(() => api('POST', '/focuser/halt'))}>Stop</button>
      </div>
      <div className="btnrow tight">
        <Field label="Go to position">{(id) => <input id={id} type="number" inputMode="numeric" min={0} max={f.max_step} value={goto} placeholder={String(f.position)} onChange={(e) => setGoto(e.target.value)} />}</Field>
        <button type="button" disabled={!!off || !goOk} aria-describedby={off ? 'focuser-why' : undefined} onClick={() => goOk && move({ to: goTo! }).then(() => setGoto(''))}>Go</button>
      </div>
      {off && <p className="gate-why hint-text" id="focuser-why" role="note">{off}</p>}
      <div className="focuser-setup">
        <p className="hint-text">
          {f.setup ? <>Optical setup <b>{f.setup}</b>: {f.setup_position != null ? <>in focus at <b>{f.setup_position}</b>{differs ? <>, the focuser is at {f.position}</> : <>, as now</>}</> : 'no focus position saved yet'}.</> : 'No optical setup is active: choose or save one (More, Optical setup) to remember a focus position for it.'}
        </p>
        <div className="btnrow tight">
          <button type="button" className="grow" disabled={!f.setup || f.moving} title={f.setup ? undefined : 'Choose or save an optical setup first'} onClick={() => run(() => api('POST', '/focuser/save-position'))}>Save position for this setup</button>
          <button type="button" className="grow" disabled={!!off || f.setup_position == null || !differs} aria-describedby={off ? 'focuser-why' : undefined} onClick={() => move({ to: f.setup_position! })}>Go to {f.setup_position ?? 'saved'}</button>
        </div>
      </div>
      <div className="focuser-af">
        <h4>Autofocus</h4>
        {(() => {
          const af = f.autofocus
          const running = af?.state === 'running'
          const camera = !!status?.camera
          const why = recording ? 'Autofocus does not run while a recording runs.' : !camera ? 'Autofocus judges the picture: open the camera first.' : off
          return (
            <>
              <Segmented label="Look this far either side" value={range} onChange={setRange} disabled={running} options={RANGES.map((s) => ({ id: s, label: `±${s}` }))} />
              <div className="btnrow tight">
                {running
                  ? <button type="button" className="danger grow" onClick={() => run(() => api('POST', '/focuser/autofocus/stop'))}>Stop autofocus</button>
                  : <button type="button" className="grow" disabled={!!why} aria-describedby={why ? 'af-why' : undefined} onClick={() => run(() => api('POST', '/focuser/autofocus', { span: parseInt(range, 10) }))}>Start autofocus</button>}
              </div>
              {why && !running && <p className="gate-why hint-text" id="af-why" role="note">{why}</p>}
              {!why && !af && <p className="hint-text">It moves the focuser through nine positions, scores the picture at each (the focus assist's score), and goes to the sharpest, always arriving from below. Have the Sun or planet in view, tracking, and the exposure right.</p>}
              {af && <AutofocusResult af={af} />}
              {af?.state === 'done' && !running && (
                <button type="button" className="wide" disabled={!!why} onClick={() => run(() => api('POST', '/focuser/autofocus', { span: 100, points: 9, bursts: 6 }))}>Finer pass: ±100 around here, more averaging</button>
              )}
            </>
          )
        })()}
      </div>
      <Disclosure title="Focuser settings" summary={`maximum ${f.max_step}, backlash ${f.backlash}${f.reverse ? ', reversed' : ''}${f.beep ? '' : ', quiet'}`}>
        <div className="grid2">
          <Field label="Maximum position" hint={`Up to ${f.hardware_max_step}. The focuser will not be sent further.`}>{(id) => <input id={id} type="number" inputMode="numeric" min={1} max={f.hardware_max_step} value={maxStep} onChange={(e) => setMaxStep(e.target.value)} />}</Field>
          <Field label="Backlash" hint="Extra steps when the direction changes (0 to 999).">{(id) => <input id={id} type="number" inputMode="numeric" min={0} max={999} value={backlash} onChange={(e) => setBacklash(e.target.value)} />}</Field>
        </div>
        <button type="button" className="wide" disabled={maxStep === String(f.max_step) && backlash === String(f.backlash)} onClick={() => run(() => api('PUT', '/focuser/settings', { max_step: parseInt(maxStep, 10), backlash: parseInt(backlash, 10) }))}>Apply maximum and backlash</button>
        <Switch label="Reverse direction" checked={f.reverse} onChange={(v) => run(() => api('PUT', '/focuser/settings', { reverse: v }))} hint="Swaps which way + moves." />
        <Switch label="Beep when it moves" checked={f.beep} onChange={(v) => run(() => api('PUT', '/focuser/settings', { beep: v }))} hint="The focuser's own beeper (on at the factory)." />
        <button type="button" className="wide" disabled={!!off || f.moving} onClick={() => { if (window.confirm(`Call the present position ${f.position} zero? The focuser does not move; every position is counted from here.`)) run(() => api('PUT', '/focuser/settings', { position: 0 })) }}>Set the present position as zero…</button>
      </Disclosure>
      <div className="btnrow tight">
        <button type="button" className="quiet" onClick={() => run(() => api('POST', '/focuser/close'))}>Disconnect</button>
      </div>
      <ErrorLine error={err} />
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
      <p><b>{af.state === 'running' ? `Autofocus, point ${Math.min(af.step + 1, af.of)} of ${af.of}` : af.state === 'done' ? 'Autofocus done' : af.state === 'stopped' ? 'Autofocus stopped' : 'Autofocus failed'}</b></p>
      <p className="hint-text">{af.message}</p>
      {pts.length > 1 && (
        <svg viewBox={`0 0 ${W} ${H}`} className="af-curve" role="img" aria-label={`Sharpness score at ${pts.length} focuser positions${af.best != null ? `, best at ${af.best}` : ''}`}>
          <polyline points={pts.map((p) => `${X(p[0])},${Y(p[1])}`).join(' ')} fill="none" stroke="currentColor" strokeWidth="1.5" />
          {pts.map((p, i) => <circle key={i} cx={X(p[0])} cy={Y(p[1])} r="2.5" fill="currentColor" />)}
          {af.best != null && <line x1={X(af.best)} x2={X(af.best)} y1={P} y2={H - P} stroke="var(--accent)" strokeWidth="2" />}
        </svg>
      )}
    </div>
  )
}
