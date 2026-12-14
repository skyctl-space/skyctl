import { useEffect, useState } from 'react'
import { api, reportError, Status } from '../api'
import { Disclosure, ErrorLine, Field, Segmented, Switch, useAction } from './ui'
import { useLibrary } from './CalibrationModal'
import { t as tx, rich } from '../i18n'

export interface StackEntry {
  source: string
  output: string
  path: string
  thumb: string
  mtime: number
  frames: number
  kept: number
  signal: number
  aps?: number
  notes: string[]
  exposure_us: number | null
  dark_applied: boolean
  flat_applied: boolean
}
export interface StackConfig {
  enabled: boolean
  policy: 'when_idle' | 'between_bursts' | 'always'
  min_gap_s: number
  keep_percent: number
  multipoint: boolean
  threads: number
  float: boolean
  flat: string | null
  darks: string[]
  include_unmarked: boolean
  disc_mask: boolean
  disc_scale: number
}
interface Calibration { path: string; kind: 'dark' | 'flat'; frames: number; exposure_us: number | null; gain: number | null }
export interface StackInfo {
  service: string
  restart?: { attempts: number; error: string }
  status: { state: string; reason: string; current: string | null; pending: number; done: number; last_error: string | null } | null
  config: StackConfig
  stacks: StackEntry[]
  total: number
  calibration: Calibration[]
}

/** The stacker's state, polled while the page is open. */
export function useStackInfo(ms = 5000): [StackInfo | null, () => void] {
  const [info, setInfo] = useState<StackInfo | null>(null)
  const [tick, setTick] = useState(0)
  useEffect(() => {
    let live = true
    const load = () => api<StackInfo>('GET', '/stack').then((i) => live && setInfo(i)).catch((e) => reportError(e, tx('stacking.reading_the_stacker_s_state')))
    load()
    const t = setInterval(load, ms)
    return () => { live = false; clearInterval(t) }
  }, [ms, tick])
  return [info, () => setTick((n) => n + 1)]
}

export function stackSummary(i: StackInfo | null): string {
  if (!i) return ''
  if (i.service !== 'active') return i.total ? tx('stacking.total_stacks_not_running', { total: i.total }) : tx('stacking.not_running')
  const s = i.status
  if (!s || !i.config.enabled) return tx('stacking.switched_off')
  if (s.state === 'working') return tx('stacking.stacking_pending_waiting', { pending: s.pending })
  if (s.state === 'paused') return tx('stacking.paused_pending_waiting', { pending: s.pending })
  return tx('stacking.total_stacks', { total: i.total })
}

const POLICIES = [
  { id: 'when_idle', label: 'When idle' },
  { id: 'between_bursts', label: 'Between bursts' },
  { id: 'always', label: 'Always' },
] as const
const POLICY_HINT: Record<string, string> = {
  when_idle: 'Stacks only while nothing is recording. The safest.',
  between_bursts: 'Also stacks in the gaps of a recording that waits for its next burst (when the gap is long enough). Never while frames are being written.',
  always: 'Stacks whenever there is work, even during a recording. It runs at the lowest priority, but it can still slow the writes.',
}

const label = (c: Calibration) => `${c.path.split('/').slice(-1)[0].replace(/(_master\.fits|\.ser)$/, '')} · ${c.frames} frames${c.exposure_us ? tx('stacking.exposure_us_ms', { exposure_us: (c.exposure_us / 1000).toFixed(c.exposure_us < 10000 ? 1 : 0) }) : ''}${c.gain != null ? tx('stacking.gain_gain', { gain: c.gain }) : ''}`

export function Stacking({ info, status, reload, onOpenFiles }: { info: StackInfo | null; status: Status | null; reload: () => void; onOpenFiles: () => void }) {
  const { err, busy, run } = useAction()
  const [keep, setKeep] = useState('')
  useEffect(() => { if (info) setKeep(String(info.config.keep_percent)) }, [info?.config.keep_percent]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!info) return <div className="hint-text">{tx('stacking.loading')}</div>
  const c = info.config
  const save = (patch: Partial<StackConfig>) => run(async () => { await api('PUT', '/stack/config', patch); reload() })
  const s = info.status
  return (
    <div className="stacking">
      {info.service === 'active' ? (
        <div className="hint-text" role="status">
          {s?.state === 'working' ? <>{rich('stacking.stacking_current_pending_waiting', { current: s.current, pending: s.pending })}</> : s?.state === 'paused' ? <>{tx('stacking.paused_reason_pending_waiting', { reason: s.reason, pending: s.pending })}</> : s?.state === 'disabled' ? tx('stacking.switched_off_below') : tx('stacking.nothing_to_stack_right_now')}
          {s?.last_error && <span className="err"> {' '}{tx('stacking.last_problem_last_error', { last_error: s.last_error })}</span>}
        </div>
      ) : (
        <div className="hint-text" role="status">
          {tx('stacking.the_stacker_is_not_running')}{info.service === 'failed' ? tx('stacking.it_stopped_with_an_error') : ''}{tx('stacking.rustflare_starts_it_again_by')}{info.restart?.attempts ? ` (tried ${info.restart.attempts} time${info.restart.attempts === 1 ? '' : 's'})` : ''}{tx('stacking.until_it_is_back_bursts')}{info.restart?.error && <span className="err"> {' '}{tx('stacking.the_restart_failed_error_restarting', { error: info.restart.error })}</span>}
        </div>
      )}
      <div className="hint-text">
        {info.total ? tx('stacking.total_stacks_so_far', { total: info.total }) : tx('stacking.no_stacks_yet')} {' '}{rich('stacking.they_are_saved_as_fits')}</div>
      <button type="button" className="wide" onClick={onOpenFiles}>{tx('stacking.open_the_stacks_in_files')}</button>
      <CalibrationCard info={info} status={status} save={save} busy={busy} />
      <Disclosure title={tx('stacking.stacker_settings')} summary={`${c.keep_percent} % kept · ${c.policy === 'when_idle' ? tx('stacking.when_idle') : c.policy === 'always' ? 'always' : tx('stacking.between_bursts')}${c.enabled ? '' : tx('stacking.off')}`}>
      <Switch label={tx('stacking.stack_finished_recordings')} checked={c.enabled} disabled={busy} onChange={(v) => save({ enabled: v })} />
      <Field label={tx('stacking.when')} hint={POLICY_HINT[c.policy]}>
        {() => <Segmented label={tx('stacking.when_to_stack')} value={c.policy} options={POLICIES.map((p) => ({ id: p.id, label: p.label }))} disabled={busy} onChange={(v) => save({ policy: v })} />}
      </Field>
      <Field label={tx('stacking.keep_best_stacked_from_a')} hint={tx('stacking.the_best_of_each_recording')}>
        {(id) => <input id={id} type="number" inputMode="numeric" min={1} max={100} step={5} value={keep} onChange={(e) => setKeep(e.target.value)} onBlur={() => { const n = parseFloat(keep); if (n >= 1 && n <= 100 && n !== c.keep_percent) save({ keep_percent: n }) }} />}
      </Field>
      <Switch label={tx('stacking.multi_point_alignment')} hint={tx('stacking.a_shift_for_each_patch')} checked={c.multipoint} disabled={busy} onChange={(v) => save({ multipoint: v })} />
      <Switch label={tx('stacking.black_disc_on_prominence_stacks')} hint={tx('stacking.prominence_lanes_recorded_with_the')} checked={c.disc_mask} disabled={busy} onChange={(v) => save({ disc_mask: v })} />
      {c.disc_mask && (
        <Field label={tx('stacking.black_disc_size_of_the')} hint={tx('stacking.slightly_over_100_hides_the')}>
          {(id) => <input id={id} type="number" inputMode="numeric" min={90} max={120} step={1} defaultValue={Math.round(c.disc_scale * 100)} key={c.disc_scale} onBlur={(e) => { const n = parseFloat(e.target.value); if (n >= 90 && n <= 120 && Math.abs(n / 100 - c.disc_scale) > 1e-6) save({ disc_scale: n / 100 }) }} />}
        </Field>
      )}
      <Switch label={tx('stacking.also_stack_older_recordings')} hint={tx('stacking.recordings_on_the_drive_that')} checked={c.include_unmarked} disabled={busy} onChange={(v) => save({ include_unmarked: v })} />
        <ErrorLine error={err} />
      </Disclosure>
    </div>
  )
}

const baseName = (p: string) => p.split('/').slice(-1)[0].replace(/(_master\.fits|\.ser)$/, '')

/**
 * What calibrates a stack, read-only: the library decides (the same matcher the recorder uses, a nearest match is never applied), what
 * the last stack used and why, and a collapsed fixed dark or flat that is only a fallback.
 */
function CalibrationCard({ info, status, save, busy }: { info: StackInfo; status: Status | null; save: (p: Partial<StackConfig>) => void; busy: boolean }) {
  const lib = useLibrary(status)
  const c = info.config
  const last = info.stacks[0]
  const flats = info.calibration.filter((x) => x.kind === 'flat')
  const darks = info.calibration.filter((x) => x.kind === 'dark')
  const fixed = !!c.flat || c.darks.length > 0
  const state = (p: { file: string | null; match: string; differs: string[] } | null | undefined) =>
    !p ? '' : p.file ? (p.match === 'exact' ? tx('stacking.file_matches', { file: baseName(p.file) }) : tx('stacking.file_only_a_near_match', { file: baseName(p.file), differs: p.differs.join(', ') })) : tx('stacking.none_in_this_camera_s')
  return (
    <div className="cal-card" data-tour="stack-calibration">
      <h3 className="cal-h">{tx('stacking.calibration')}</h3>
      <div className="hint-text">{tx('stacking.the_library_decides_each_burst')}</div>
      <dl className="cal-dl">
        <dt>{tx('stacking.dark_now')}</dt><dd>{lib ? state(lib.dark) : status?.camera ? tx('stacking.reading') : tx('stacking.open_a_camera_to_see')}</dd>
        <dt>{tx('stacking.flat_now')}</dt><dd>{lib ? state(lib.flat) : status?.camera ? tx('stacking.reading') : tx('stacking.open_a_camera_to_see')}</dd>
        <dt>{tx('stacking.last_stack')}</dt>
        <dd>
          {last ? (
            <>
              {last.source.split('/').slice(-1)[0]}: {last.dark_applied ? tx('stacking.dark_applied') : tx('stacking.no_dark')} · {last.flat_applied ? tx('stacking.flat_applied') : tx('stacking.no_flat')}
              {last.notes.length > 0 && <ul className="cal-notes">{last.notes.map((n, i) => <li key={i}>{n}</li>)}</ul>}
            </>
          ) : tx('stacking.no_stack_yet')}
        </dd>
      </dl>
      <Disclosure title={tx('stacking.fixed_dark_or_flat')} summary={fixed ? tx('stacking.on_a_fallback_is_set') : tx('stacking.off_the_library_decides')}>
        <p className="hint-text">{tx('stacking.used_only_for_recordings_with')}</p>
        {fixed && <div className="warn" role="status">{tx('stacking.a_fixed')}{' '}{[c.flat && 'flat', c.darks.length && 'dark'].filter(Boolean).join(' and ')} {' '}{tx('stacking.is_set')}</div>}
        <Field label={tx('stacking.flat')} hint={flats.length ? tx('stacking.a_raw_flat_field_recording') : tx('stacking.no_flat_recordings_on_this')}>
          {(id) => (
            <select id={id} value={c.flat ?? ''} disabled={busy} onChange={(e) => save({ flat: e.target.value || null })}>
              <option value="">{tx('stacking.none')}</option>
              {flats.map((f) => <option key={f.path} value={f.path}>{label(f)}</option>)}
            </select>
          )}
        </Field>
        {darks.length > 0 && (
          <Field label={tx('stacking.darks')} hint={tx('stacking.tick_the_ones_to_use')}>
            {() => (
              <div className="checks">
                {darks.map((d) => (
                  <label key={d.path} className="check">
                    <input type="checkbox" checked={c.darks.includes(d.path)} disabled={busy} onChange={(e) => save({ darks: e.target.checked ? [...c.darks, d.path] : c.darks.filter((x) => x !== d.path) })} />
                    <span>{label(d)}</span>
                  </label>
                ))}
              </div>
            )}
          </Field>
        )}
        {fixed && <button type="button" className="quiet" disabled={busy} onClick={() => save({ flat: null, darks: [] })}>{tx('stacking.clear_the_fixed_dark_and')}</button>}
      </Disclosure>
    </div>
  )
}
