import { useState } from 'react'
import type { Status } from '../../api'
import { FilterPick } from '../../components/FilterPick'
import { Field, Switch } from '../../components/ui'
import { Term } from '../../components/Term'
import { t } from '../../i18n'
import type { PlanBlock } from '../plan/api'
import { exposureOf } from './store'
import { NumberField } from './NumberField'
import type { Core } from './model'

/** A number that may be left empty (empty: as the camera is), applied on Enter or on leaving the field. */
function OptNumber({ label, value, min, max, disabled, placeholder, onSet }: { label: string; value: number | null; min: number; max: number; disabled?: boolean; placeholder?: string; onSet: (v: number | null) => void }) {
  const [text, setText] = useState<string | null>(null)
  const apply = () => {
    if (text === null) return
    const s = text.trim().replace(',', '.')
    setText(null)
    if (s === '') { onSet(null); return }
    const v = Number(s)
    if (Number.isFinite(v)) onSet(Math.min(max, Math.max(min, v)))
  }
  return (
    <Field label={label}>
      {(id) => <input id={id} type="text" inputMode="decimal" value={text ?? (value == null ? '' : String(value))} placeholder={placeholder} disabled={disabled} onChange={(e) => setText(e.target.value)} onBlur={apply} onKeyDown={(e) => { if (e.key === 'Enter') apply() }} />}
    </Field>
  )
}

/** The target's blocks, one row each: filter, seconds, frames, gain, on or off (plan-workspace.md, the Target form's changes). Gain is greyed with its reason when the camera has no gain control. */
export function Blocks({ status, core, locked, idle }: { status: Status | null; core: Core; locked: boolean; idle: boolean }) {
  const tg = core.target
  const blocks = tg.blocks ?? []
  const gain = status?.camera?.controls.find((x) => x.id === 'gain')
  const exp = exposureOf(status)
  const camS = exp ? Math.round((exp.value / 1e6) * 1000) / 1000 : 0
  const off = locked || !idle
  const setBlock = (i: number, p: Partial<PlanBlock>) => void core.edit((x) => { const b = x.blocks?.[i]; if (b) Object.assign(b, p) })
  const noGain = !gain ? 'plan-why-no-gain' : undefined
  return (
    <div className="tform-steps" data-testid="ds-steps">
      {blocks.length === 0 && <p className="hint-text" data-testid="ds-no-blocks">{t('deepsky.no_blocks')}</p>}
      {blocks.map((b, i) => (
        <div className="tform-block" key={b.id || i} data-testid="ds-step" data-enabled={b.enabled === false ? 'off' : 'on'}>
          <Switch label={t('deepsky.block_on', { n: i + 1 })} checked={b.enabled !== false} disabled={off} onChange={(on) => setBlock(i, { enabled: on })} />
          <div className="tform-grid">
            <FilterPick status={status} label={t('deepsky.step_filter', { n: i + 1 })} value={b.filter ?? ''} onChange={(filter) => setBlock(i, { filter })} deepSky />
            <NumberField label={t('deepsky.step_seconds', { n: i + 1 })} value={b.exposure_s || camS} min={exp ? exp.min / 1e6 : 0.001} max={3600} disabled={off} onSet={(v) => setBlock(i, { exposure_s: v })} />
            <NumberField label={t('deepsky.step_frames', { n: i + 1 })} value={b.count} min={1} max={100000} disabled={off} onSet={(v) => setBlock(i, { count: Math.round(v) })} />
            <OptNumber label={t('deepsky.block_gain', { n: i + 1 })} value={b.gain ?? null} min={gain?.min ?? 0} max={gain?.max ?? 10000} disabled={off || !gain} placeholder={gain ? String(gain.value) : ''} onSet={(v) => setBlock(i, { gain: v })} />
          </div>
          {!gain && <p className="hint-text" id="plan-why-no-gain" data-why="" aria-describedby={noGain}>{t('plan.why.no_gain')}</p>}
          <button type="button" disabled={off || blocks.length <= 1} aria-label={t('deepsky.step_remove', { n: i + 1 })} onClick={() => void core.edit((x) => { x.blocks = (x.blocks ?? []).filter((_, j) => j !== i) })}>{t('deepsky.step_remove_short')}</button>
        </div>
      ))}
      <div className="btnrow">
        <button type="button" data-testid="ds-add-step" disabled={off || blocks.length >= 12} onClick={() => void core.edit((x) => { x.blocks = [...(x.blocks ?? []), { id: '', enabled: true, filter: '', exposure_s: blocks[blocks.length - 1]?.exposure_s || camS || 120, count: blocks[blocks.length - 1]?.count ?? 20, gain: null }] })}>{t('deepsky.block_add')}</button>
        <span className="ds-facts" data-testid="ds-plan-term"><Term id="filter-plan" /></span>
      </div>
      <NumberField label={t('deepsky.rounds')} value={tg.rounds ?? 1} min={1} max={100} disabled={off} onSet={(v) => void core.edit((x) => { x.rounds = Math.round(v) })} />
      <p className="hint-text">{t(blocks.length > 1 ? 'deepsky.steps_note' : 'deepsky.steps_note_one')}</p>
    </div>
  )
}
