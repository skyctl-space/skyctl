import { useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Segmented, useAction } from './ui'
import { t as tx } from '../i18n'

type Mode = 'total' | 'annular' | 'partial'
const TOTALITY = ['60', '120', '240', '360'] as const
const DEPTH = ['10', '30', '60', '90'] as const
const SPEED = ['1', '5', '10', '30', '60'] as const

/** The simulator's geometry: the Moon covers the whole Sun for this share of the time from first to last contact (see `eclipse_rehearsal` in the engine). */
const SPAN = 0.1 / 2.1
const SPAN_ANNULAR = 0.05 / 1.95 // the Moon (0.95 of the Sun's radius) is wholly inside the Sun for this share
const LEAD = 20, TAIL = 40, PARTIAL_S = 1800

const mmss = (s: number) => `${Math.floor(s / 60)}:${String(Math.round(s % 60)).padStart(2, '0')}`
const PHASE: Record<string, string> = { get lead() { return tx('rehearsalpanel.before_first_contact') }, get partial() { return tx('rehearsalpanel.partial_phase_the_moon_is') }, get totality() { return tx('rehearsalpanel.totality') }, get annular() { return tx('rehearsalpanel.annular_the_moon_is_inside') }, get partial_out() { return tx('rehearsalpanel.partial_phase_the_moon_is_2') }, get tail() { return tx('rehearsalpanel.the_moon_has_gone_the') } }

/**
 * Rehearse an eclipse: the simulated Moon crosses the simulated Sun at the pace of a real eclipse, or faster, and the real tracker, guider, Moon model,
 * chip, checklist and debug trace all run on it as they would on the day. The Moon moves at one pace from first to last contact, as the real one does,
 * so a long totality has long partial phases around it, and the speed shortens the whole of it.
 */
export function RehearsalPanel({ status }: { status: Status | null }) {
  const { err, run } = useAction()
  const [mode, setMode] = useState<Mode>('total')
  const [tot, setTot] = useState<(typeof TOTALITY)[number]>('240')
  const [depth, setDepth] = useState<(typeof DEPTH)[number]>('30')
  const [speed, setSpeed] = useState<(typeof SPEED)[number]>('10')
  const r = status?.rehearsal
  const sim = status?.camera?.driver === 'simulator'
  const why = !status?.camera ? tx('rehearsalpanel.open_the_simulated_solar_camera') : !sim ? tx('rehearsalpanel.a_rehearsal_drives_the_simulated') : null
  const sp = parseInt(speed, 10)
  const scenario = mode === 'total' ? parseInt(tot, 10) / SPAN : mode === 'annular' ? parseInt(tot, 10) / SPAN_ANNULAR : PARTIAL_S
  const wall = LEAD + scenario / sp + TAIL
  const start = () => run(() => api('POST', '/eclipse/rehearsal', { action: 'start', mode, totality_s: parseInt(tot, 10), depth_pct: parseInt(depth, 10), speed: sp }))
  return (
    <div className="rehearsal">
      <h3>{tx('rehearsalpanel.rehearse_an_eclipse')}</h3>
      {r ? (
        <div role="status" aria-live="polite">
          <p><b>{PHASE[r.phase] ?? r.phase}</b> · {r.mode === 'total' ? tx('rehearsalpanel.a_total_eclipse_totality_s', { totality_s: Math.round((r.totality_s ?? 0) / 60 * 10) / 10 }) : r.mode === 'annular' ? tx('rehearsalpanel.an_annular_eclipse_totality_s', { totality_s: Math.round((r.totality_s ?? 0) / 60 * 10) / 10 }) : tx('rehearsalpanel.a_partial_eclipse_depth_pct', { depth_pct: r.depth_pct })} {' '}{tx('rehearsalpanel.speed_value_left', { speed: r.speed, value: mmss(Math.max(0, r.wall_total_s - r.wall_elapsed_s)) })}</p>
          <div className="focuser-bar" aria-hidden="true"><div style={{ width: `${Math.min(100, (r.wall_elapsed_s / r.wall_total_s) * 100)}%` }} /></div>
          <button type="button" className="wide danger" onClick={() => run(() => api('POST', '/eclipse/rehearsal', { action: 'stop' }))}>{tx('rehearsalpanel.stop_the_rehearsal')}</button>
        </div>
      ) : (
        <>
          <Segmented<Mode> label={tx('rehearsalpanel.kind_of_eclipse')} value={mode} onChange={setMode} disabled={!!why} options={[{ id: 'total', label: tx('rehearsalpanel.total') }, { id: 'annular', label: tx('rehearsalpanel.annular') }, { id: 'partial', label: tx('rehearsalpanel.partial') }]} />
          {mode !== 'partial'
            ? <Segmented label={mode === 'annular' ? tx('rehearsalpanel.the_ring_lasts') : tx('rehearsalpanel.totality_lasts')} value={tot} onChange={setTot} disabled={!!why} options={TOTALITY.map((t) => ({ id: t, label: tx('rehearsalpanel.value_min', { value: parseInt(t, 10) / 60 }) }))} />
            : <Segmented label={tx('rehearsalpanel.covers_at_the_middle')} value={depth} onChange={setDepth} disabled={!!why} options={DEPTH.map((d) => ({ id: d, label: `${d}%` }))} />}
          <Segmented label={tx('rehearsalpanel.speed')} value={speed} onChange={setSpeed} disabled={!!why} options={SPEED.map((x) => ({ id: x, label: `${x}×` }))} />
          <p className="hint-text">{tx('rehearsalpanel.it_takes_about_wall_min', { wall: Math.round(wall / 60) })}{mode !== 'partial' ? `: the Moon moves at one pace, as the real one does, so ${parseInt(tot, 10) / 60} min of ${mode === 'annular' ? 'ring' : 'totality'} has about ${Math.round(scenario / 60)} min between first and last contact` : ''}{tx('rehearsalpanel.the_chip_the_checklist_and')}</p>
          <button type="button" className="wide" disabled={!!why} aria-describedby={why ? 'reh-why' : undefined} onClick={start}>{tx('rehearsalpanel.start_the_rehearsal')}</button>
          {why && <p className="gate-why hint-text" id="reh-why" role="note">{why}</p>}
        </>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
