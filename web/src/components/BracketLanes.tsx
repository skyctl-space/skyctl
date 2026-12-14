import { Status } from '../api'
import { FilterPick } from './FilterPick'
import { Field } from './ui'
import { t } from '../i18n'

/** `filter`: the lane's filter on the wheel; empty or missing leaves the wheel as it is. */
export type Lane = { name: string; exposure_ms: string; gain: string; frames: string; filter?: string }

export const PRESETS: Record<string, Lane[]> = {
  'Partial phase': [{ name: 'short', exposure_ms: '0.2', gain: '', frames: '200' }, { name: 'mid', exposure_ms: '1', gain: '', frames: '200' }],
  'Diamond ring': [{ name: 'e1', exposure_ms: '0.1', gain: '', frames: '100' }, { name: 'e2', exposure_ms: '1', gain: '', frames: '100' }, { name: 'e3', exposure_ms: '10', gain: '', frames: '100' }],
  'Totality': [{ name: 'corona1', exposure_ms: '2', gain: '', frames: '100' }, { name: 'corona2', exposure_ms: '10', gain: '', frames: '100' }, { name: 'corona3', exposure_ms: '40', gain: '', frames: '60' }, { name: 'earthshine', exposure_ms: '200', gain: '', frames: '20' }],
}

export const parseLanes = (json: string): Lane[] => { try { const l = JSON.parse(json); return Array.isArray(l) ? l : PRESETS['Partial phase'] } catch { return PRESETS['Partial phase'] } }

/** The lane list of an HDR recording: presets, then one row per lane (name, exposure, optional gain, frames). */
export function LaneEditor({ lanes, onChange, status }: { lanes: Lane[]; onChange: (l: Lane[]) => void; status: Status | null }) {
  const edit = (i: number, k: keyof Lane, v: string) => onChange(lanes.map((x, j) => (j === i ? { ...x, [k]: v } : x)))
  return (
    <div>
      <div className="btnrow tight" role="group" aria-label={t('bracketlanes.lane_presets')}>
        {Object.keys(PRESETS).map((p) => <button key={p} type="button" className="grow" onClick={() => onChange(PRESETS[p])}>{p}</button>)}
      </div>
      {lanes.map((l, i) => (
        <div className="lane" key={i}>
          <Field label={t('bracketlanes.lane_number_name', { number: i + 1 })}>{(id) => <input id={id} value={l.name} onChange={(e) => edit(i, 'name', e.target.value)} />}</Field>
          <div className="btnrow tight">
            <Field label={t('bracketlanes.exposure_ms')}>{(id) => <input id={id} inputMode="decimal" value={l.exposure_ms} onChange={(e) => edit(i, 'exposure_ms', e.target.value)} />}</Field>
            <Field label={t('bracketlanes.gain_optional')}>{(id) => <input id={id} inputMode="decimal" value={l.gain} onChange={(e) => edit(i, 'gain', e.target.value)} />}</Field>
            <Field label={t('bracketlanes.frames')}>{(id) => <input id={id} inputMode="numeric" value={l.frames} onChange={(e) => edit(i, 'frames', e.target.value)} />}</Field>
          </div>
          <FilterPick status={status} label={t('bracketlanes.lane_number_filter', { number: i + 1 })} value={l.filter ?? ''} onChange={(v) => edit(i, 'filter', v)} />
          {lanes.length > 2 && <button type="button" onClick={() => onChange(lanes.filter((_, j) => j !== i))}>{t('bracketlanes.remove_lane_number', { number: i + 1 })}</button>}
        </div>
      ))}
      <div className="btnrow tight">
        <button type="button" disabled={lanes.length >= 6} onClick={() => onChange([...lanes, { name: `lane${lanes.length + 1}`, exposure_ms: '1', gain: '', frames: '100', filter: lanes[lanes.length - 1]?.filter ?? '' }])}>{t('bracketlanes.add_lane')}</button>
      </div>
    </div>
  )
}
