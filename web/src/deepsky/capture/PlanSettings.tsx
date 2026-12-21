import { useState } from 'react'
import type { Status } from '../../api'
import { Field, Segmented, Switch } from '../../components/ui'
import { Term } from '../../components/Term'
import { t } from '../../i18n'
import { parseClock } from '../plan/api'
import { NumberField } from './NumberField'
import { flipWhy, type Core } from './model'

/** A clock time typed as text (no native picker), applied on Enter or on leaving the field; empty takes it away. */
export function TimeField({ label, value, disabled, testid, hint, onSet }: { label: string; value: string | null; disabled?: boolean; testid?: string; hint?: string; onSet: (hhmm: string | null) => void }) {
  const [bad, setBad] = useState(false)
  const commit = (text: string) => {
    const v = text.trim()
    if (v === '') { setBad(false); if (value) onSet(null); return }
    const hhmm = parseClock(v)
    if (!hhmm) { setBad(true); return }
    setBad(false)
    if (hhmm !== value) onSet(hhmm)
  }
  return (
    <Field label={label} hint={bad ? <span role="alert" className="err">{t('plan.list.bad_time')}</span> : hint}>
      {(id) => <input key={value ?? ''} id={id} type="text" inputMode="numeric" autoComplete="off" maxLength={5} size={5} defaultValue={value ?? ''} disabled={disabled} data-testid={testid} aria-invalid={bad || undefined} placeholder="HH:MM"
        onBlur={(e) => commit(e.currentTarget.value)} onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }} />}
    </Field>
  )
}

/** The start and the end of the selected target (rules in plan-workspace.md): *At once*, *At a time* or *When it rises*; the first of the end rules that comes. */
export function StartEnd({ core, off }: { core: Core; off: boolean }) {
  const tg = core.target
  const rule = tg.start?.rule ?? 'asap'
  const [askTime, setAskTime] = useState(false)
  const shown = rule === 'at_time' || askTime ? 'at_time' : rule
  const end = tg.end ?? {}
  return (
    <div className="tform-night" data-testid="ds-target-rules">
      <Field label={t('deepsky.start_rule')}>
        {(id) => (
          <select id={id} data-testid="ds-start-rule" value={shown} disabled={off} onChange={(e) => {
            const v = e.target.value
            setAskTime(v === 'at_time')
            if (v !== 'at_time') void core.edit((x) => { x.start = { rule: v as 'asap' | 'when_up', at_local: null } })
          }}>
            <option value="asap">{t('deepsky.start_at_once')}</option>
            <option value="at_time">{t('deepsky.start_at_time')}</option>
            <option value="when_up">{t('deepsky.start_when_up')}</option>
          </select>
        )}
      </Field>
      {shown === 'at_time' && <TimeField label={t('deepsky.start_time')} value={tg.start?.rule === 'at_time' ? tg.start.at_local : null} disabled={off} testid="ds-start-time" hint={t('deepsky.start_time_hint')} onSet={(hhmm) => void core.edit((x) => { x.start = hhmm ? { rule: 'at_time', at_local: hhmm } : { rule: 'asap', at_local: null } })}
      />}
      <p className="ds-facts"><Term id="night-ends" /></p>
      <Switch label={t('deepsky.end_done')} checked={end.when_done !== false} disabled={off} onChange={(on) => void core.edit((x) => { x.end = { ...(x.end ?? {}), when_done: on } })} />
      <Switch label={t('deepsky.end_next_start')} hint={t('deepsky.end_next_start_hint')} checked={end.at_next_start !== false} disabled={off} onChange={(on) => void core.edit((x) => { x.end = { ...(x.end ?? {}), at_next_start: on } })} />
      <TimeField label={t('deepsky.end_at')} value={end.at_local ?? null} disabled={off} testid="ds-target-end-at" hint={t('deepsky.target_end_at_hint')} onSet={(hhmm) => void core.edit((x) => { x.end = { ...(x.end ?? {}), at_local: hhmm } })} />
      <Switch label={t('deepsky.end_low')} hint={t('deepsky.end_low_hint')} checked={end.below_alt_deg != null} disabled={off} onChange={(on) => void core.edit((x) => { x.end = { ...(x.end ?? {}), below_alt_deg: on ? 30 : null } })} />
      {end.below_alt_deg != null && <NumberField label={t('deepsky.end_low_deg')} value={end.below_alt_deg} min={0} max={90} disabled={off} onSet={(v) => void core.edit((x) => { x.end = { ...(x.end ?? {}), below_alt_deg: Math.round(v) } })} />}
    </div>
  )
}

/** The plan's own settings, the same for every target: the night's start and end, the cooler, what happens at the end, the flip (a section at the end of the form). */
export function PlanSettings({ status, core, off }: { status: Status | null; core: Core; off: boolean }) {
  const f = core.form
  const m = status?.mount
  const cam = status?.camera
  const fw = flipWhy(status, core.planned)
  return (
    <details className="tform-plan" data-testid="ds-plan-settings" open>
      <summary>{t('deepsky.plan_settings')}</summary>
      <div className="tform-night">
        <p className="hint-text">{t('deepsky.plan_settings_note')}</p>
        <div className="tform-grid">
          <NumberField label={t('deepsky.sun_below')} value={f.start?.when_sun_below_deg ?? -12} min={-30} max={0} disabled={off} onSet={(v) => void core.edit((_, fm) => { fm.start = { ...(fm.start ?? {}), when_sun_below_deg: Math.round(v) } })} />
          <NumberField label={t('deepsky.sun_above')} value={f.end?.when_sun_above_deg ?? -12} min={-30} max={0} disabled={off} onSet={(v) => void core.edit((_, fm) => { fm.end = { ...(fm.end ?? {}), when_sun_above_deg: Math.round(v) } })} />
        </div>
        <TimeField label={t('deepsky.plan_end_at')} value={f.end?.at_local ?? null} disabled={off} testid="ds-end-at" hint={t('deepsky.end_at_hint')} onSet={(hhmm) => void core.edit((_, fm) => { fm.end = { ...(fm.end ?? {}), at_local: hhmm } })} />
        <Switch label={t('deepsky.cooler_off')} hint={t('deepsky.cooler_off_hint')} checked={f.end?.cooler_off === true} disabled={off || !cam?.cooler?.available} onChange={(on) => void core.edit((_, fm) => { fm.end = { ...(fm.end ?? {}), cooler_off: on } })} />
        <Segmented label={t('deepsky.then')} value={(f.end?.then ?? 'none') as 'none' | 'home' | 'park'} options={[{ id: 'none', label: t('deepsky.then_none') }, { id: 'home', label: t('deepsky.then_home') }, { id: 'park', label: t('deepsky.then_park') }]} onChange={(v) => void core.edit((_, fm) => { fm.end = { ...(fm.end ?? {}), then: v } })} disabled={off || !m} />
        <p className="ds-facts"><Term id="night-flip" /></p>
        <NumberField label={t('deepsky.flip_min')} value={f.flip?.after_min ?? 5} min={0} max={15} disabled={off} onSet={(v) => void core.edit((_, fm) => { fm.flip = { ...(fm.flip ?? {}), after_min: Math.round(v) } })} />
        <p className="hint-text" data-testid="ds-flip-note">{fw ?? t('deepsky.flip_hint')}</p>
      </div>
    </details>
  )
}
