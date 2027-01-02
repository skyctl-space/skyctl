import { useEffect, useState } from 'react'
import { api, Status } from '../api'
import { useCard } from '../pictureCard'
import { ErrorLine, NumInput, Switch, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { InlineConfirm } from './InlineConfirm'
import { t as tx, fmtNumber } from '../i18n'

const STEPS = [-90, -10, -1, 1, 10, 90] as const

const norm = (d: number) => ((d % 360) + 360) % 360
const fmt = (d: number) => `${norm(d).toFixed(1)}°`

/** The compass: 0 at the top, clockwise, the needle at the sky angle. Pressing it puts the angle under the pointer into the Go to field. */
function Dial({ sky, onPick }: { sky: number; onPick: (deg: number) => void }) {
  const ticks = Array.from({ length: 12 }, (_, i) => i * 30)
  const pick = (e: React.MouseEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect()
    const dx = e.clientX - (r.left + r.width / 2), dy = e.clientY - (r.top + r.height / 2)
    if (dx === 0 && dy === 0) return
    onPick(Math.round(norm((Math.atan2(dx, -dy) * 180) / Math.PI)))
  }
  return (
    <svg className="rot-dial" viewBox="-60 -60 120 120" role="img" aria-label={tx('rotatorcard.rotator_dial_at_sky', { sky: fmt(sky) })} onClick={pick}>
      <circle r="54" className="rot-ring" />
      {ticks.map((t) => (
        <g key={t} transform={`rotate(${t})`}>
          <line y1="-54" y2={t % 90 === 0 ? -44 : -49} className="rot-tick" />
          {t % 90 === 0 && <text y="-34" textAnchor="middle" className="rot-num" transform={tx('rotatorcard.rotate_value_0_34', { value: -t })}>{t}</text>}
        </g>
      ))}
      <g transform={`rotate(${norm(sky)})`}>
        <path d="M0 -46 L6 0 L-6 0 Z" className="rot-needle" />
        <path d="M0 40 L4 0 L-4 0 Z" className="rot-tail" />
      </g>
      <circle r="4" className="rot-hub" />
    </svg>
  )
}

/**
 * The rotator (ZWO CAA) on the stage: the sky angle on a dial and as a number, step buttons, Go to angle, Halt, the direction and the sky angle the
 * picture is at now. Its rail button exists only while a rotator is connected; the connection itself is on the Camera tab. The rotator does not turn
 * while a recording runs (it would spoil the frames), and says why; Halt always works.
 */
export function RotatorCard({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('rotator')
  const { run } = useAction()
  const r = status?.rotator ?? null
  // a rotator that is gone takes its card with it (and the card does not come back by itself when it does)
  useEffect(() => { if (open && !r) closeIt() }, [open, r]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!open || !r) return null
  const halt = r.moving ? <button type="button" className="danger solve-stop" onClick={() => run(() => api('POST', '/rotator/halt'))}>{tx('rotatorcard.halt')}</button> : null
  return (
    <PictureCard id="rotator" home="left" title={r.label ?? tx('rotatorcard.rotator')} label={tx('rotatorcard.rotator')} testId="rotator-card" onClose={closeIt} extra={halt}>
      <RotatorBody status={status!} />
    </PictureCard>
  )
}

/**
 * The dial, the steps, Go to angle, Halt, direction and sky angle of the connected rotator: in the card above and in the deep-sky panel.
 * `ask`: a turn is confirmed in place first (the deep-sky screen); Halt never asks.
 */
export function RotatorBody({ status, ask }: { status: Status; ask?: boolean }) {
  const { err, run } = useAction()
  const r = status.rotator ?? null
  const [to, setTo] = useState('')
  const [sync, setSync] = useState('')
  const [pending, setPending] = useState<{ by: number } | { sky: number } | null>(null)
  if (!r) return null
  const turn = (body: { by: number } | { sky: number }) => (ask ? setPending(body) : void run(() => api('POST', '/rotator/move', body)))
  const recording = !!status && status.capture.state !== 'idle'
  const from = r.target_deg ?? r.angle_deg
  const off = recording ? tx('rotatorcard.the_rotator_does_not_turn') : r.hand_control ? tx('rotatorcard.the_rotator_is_being_turned') : r.stuck ? tx('rotatorcard.the_rotator_has_not_said') : null
  const reachable = (by: number) => from + by >= r.min_deg - 0.05 && from + by <= r.max_deg + 0.05
  const toNum = parseFloat(to)
  const target = r.target_deg != null ? norm(r.target_deg + r.offset_deg) : null
  return (
    <>
      <div className="rot-top">
        <Dial sky={r.sky_pa_deg} onPick={(d) => setTo(String(d))} />
        <output className="rot-read" aria-live="polite" data-testid="rotator-angle">
          <b>{fmt(r.sky_pa_deg)}</b>
          <span className="muted">{' '}{tx('rotatorcard.sky_angle')}</span>
          <span className="muted rot-sub">{r.moving ? <>{tx('rotatorcard.turning')}{target != null ? <>{' '}{tx('rotatorcard.to_target', { target: fmt(target) })}</> : ''}…</> : <>{tx('rotatorcard.rotator_angle_deg', { angle_deg: fmt(r.angle_deg) })}</>}</span>
        </output>
      </div>
      <div className="rot-steps" role="group" aria-label={tx('rotatorcard.turn_by')}>
        {STEPS.map((s) => (
          <button key={s} type="button" disabled={!!off || !reachable(s)} aria-label={tx('rotatorcard.turn_by_seconds_degrees', { seconds: s })} onClick={() => turn({ by: s })}>{s < 0 ? '−' : '+'}{Math.abs(s)}</button>
        ))}
      </div>
      <form className="rot-go" onSubmit={(e) => { e.preventDefault(); if (Number.isFinite(toNum)) turn({ sky: norm(toNum) }) }}>
        <label htmlFor="rot-to">{tx('rotatorcard.angle_degrees')}</label>
        <NumInput id="rot-to" inputMode="decimal" step={0.1} min={0} max={360} value={to} placeholder={fmtNumber(r.sky_pa_deg, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} onValue={setTo} />
        <button type="submit" className="primary" disabled={!!off || !Number.isFinite(toNum)}>{tx('rotatorcard.go_to_angle')}</button>
        <button type="button" className="danger" disabled={!r.moving} onClick={() => run(() => api('POST', '/rotator/halt'))}>{tx('rotatorcard.halt')}</button>
      </form>
      {off && <p className="gate-why hint-text" role="note">{off}</p>}
      {pending && !off && (
        <InlineConfirm label={tx('confirm.rotate_label')} action={tx('confirm.rotate_do')} onCancel={() => setPending(null)}
          text={'by' in pending ? tx('confirm.rotate_by', { degrees: pending.by }) : tx('confirm.rotate_to', { angle: fmt(pending.sky) })}
          onConfirm={() => { const body = pending; setPending(null); void run(() => api('POST', '/rotator/move', body)) }} />
      )}
      {r.reverse != null && <Switch checked={r.reverse} disabled={r.moving} label={tx('rotatorcard.reverse_direction')} hint={tx('rotatorcard.check_which_way_the_picture')} onChange={(v) => run(() => api('PUT', '/rotator/settings', { reverse: v }))} />}
      <details className="rot-sync">
        <summary>{tx('rotatorcard.set_sky_angle')}</summary>
        <form onSubmit={(e) => { e.preventDefault(); const v = parseFloat(sync); if (Number.isFinite(v)) run(async () => { await api('POST', '/rotator/sync', { sky: norm(v) }); setSync('') }) }}>
          <p className="hint-text">{tx('rotatorcard.tell_the_app_which_sky')}</p>
          <label htmlFor="rot-sync">{tx('rotatorcard.sky_angle_now_degrees')}</label>
          <div className="btnrow tight">
            <NumInput id="rot-sync" inputMode="decimal" step={0.1} min={0} max={360} value={sync} onValue={setSync} />
            <button type="submit" disabled={r.moving || !Number.isFinite(parseFloat(sync))}>{tx('rotatorcard.set_sky_angle_2')}</button>
          </div>
        </form>
      </details>
      <ErrorLine error={err} />
    </>
  )
}
