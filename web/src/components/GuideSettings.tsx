import { Term } from './Term'
import { useEffect, useId, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Switch, useAction } from './ui'
import { profileOf, why } from '../profile'
import { t } from '../i18n'
import { Aggressiveness } from './Aggressiveness'

type P = NonNullable<Status['guide_params']>

function Num({ label, hint, value, min, max, step, unit, onChange }: { label: string; hint: string; value: number; min: number; max: number; step: number; unit: string; onChange: (v: number) => void }) {
  const id = useId()
  return (
    <div className="ctl">
      <div className="ctl-head"><span className="ctl-name"><label htmlFor={id}>{label}</label>{label === 'Dead band' && <Term id="dead-band"><></></Term>}</span><output htmlFor={id} className="ctl-val">{value}{unit}</output></div>
      <input id={id} type="range" min={min} max={max} step={step} value={value} onChange={(e) => onChange(parseFloat(e.target.value))} />
      <div className="hint-text">{hint}</div>
    </div>
  )
}

/** Guiding tuning. The defaults correct slow drift only; seeing is averaged away, not chased. Applies at once, also while guiding. */
export function GuideSettings({ status }: { status: Status | null }) {
  const cur = status?.guide_params
  const [p, setP] = useState<P | null>(cur ?? null)
  const { err, busy, run } = useAction()
  useEffect(() => { if (cur && !p) setP(cur) }, [cur]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!p) return null
  const pauseWhy = why(profileOf(status), 'pauseGuide')
  const set = (k: keyof P) => (v: number) => setP({ ...p, [k]: v })
  return (
    <div>
      <Aggressiveness status={status} />
      <Num label={t('guidesettings.averaging_window')} hint={t('guidesettings.seeing_is_averaged_over_this')} value={p.window_s} min={2} max={60} step={1} unit=" s" onChange={set('window_s')} />
      <Num label={t('guidesettings.dead_band')} hint={t('guidesettings.averaged_offsets_smaller_than_this')} value={p.deadband_px} min={0} max={30} step={0.5} unit=" px" onChange={set('deadband_px')} />
      <Num label={t('guidesettings.correction_per_pulse')} hint={t('guidesettings.fraction_of_the_error_corrected')} value={Math.round(p.gain * 100)} min={5} max={100} step={5} unit=" %" onChange={(v) => set('gain')(v / 100)} />
      <Num label={t('guidesettings.guide_rate')} hint={t('guidesettings.pulse_speed_multiples_of_sidereal')} value={p.speed} min={0.1} max={0.9} step={0.05} unit="×" onChange={set('speed')} />
      <Num label={t('guidesettings.fast_rate')} hint={t('guidesettings.used_only_while_the_error')} value={p.fast_speed} min={0.1} max={0.9} step={0.05} unit="×" onChange={set('fast_speed')} />
      <Num label={t('guidesettings.fast_above')} hint={t('guidesettings.errors_larger_than_this_use')} value={p.fast_above_px} min={2} max={200} step={1} unit=" px" onChange={set('fast_above_px')} />
      <div className="ctl">
        <label className="ctl-name">
          <input type="checkbox" checked={!!p.pause_while_recording && !pauseWhy} disabled={!!pauseWhy} aria-describedby="why-pause" onChange={(e) => setP({ ...p, pause_while_recording: e.target.checked })} />{' '}{t('guidesettings.pause_corrections_while_recording')}</label>
        <div className="hint-text" id="why-pause">
          {t('guidesettings.corrections_are_sent_between_bursts')}{pauseWhy && <>{' '}{t('guidesettings.not_available_here_pausewhy', { pauseWhy })}</>}
        </div>
      </div>
      <Switch
        checked={!!p.real_pulses}
        label={t('guidesettings.real_pulses')}
        describedBy="why-real"
        hint={<span id="why-real">{t(status?.mount?.link === 'ble' ? 'guidesettings.real_pulses_ble' : 'guidesettings.real_pulses_hint')}</span>}
        onChange={(v) => { setP({ ...p, real_pulses: v }); void run(async () => { await api('PUT', '/guiding/real-pulses', { enabled: v }) }) }}
      />
      <div className="btnrow tight">
        <button type="button" className="grow" disabled={busy} onClick={() => run(async () => { await api('PUT', '/guiding/params', p) })}>{t('guidesettings.save_tuning_applies_when_guiding')}</button>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}
