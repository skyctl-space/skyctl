import { useEffect, useId, useRef, useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, useAction } from './ui'
import { profileOf, ProfileId } from '../profile'
import { useSetting } from '../settings'
import { Term } from './Term'
import { t } from '../i18n'

/** What the server set for a level (PUT /guiding/aggressiveness answers with it); the mapping lives there only (crates/tracking/src/aggressiveness.rs). */
type Numbers = { window_s: number; deadband_px: number; gain: number; fast_above_px: number }
type Remembered = { level: number; nums: Numbers } | null

/** The numbers of the server's default parameters: where the sliders stand when nothing was chosen. */
const DEFAULT_NUMS: Numbers = { window_s: 10, deadband_px: 3, gain: 0.7, fast_above_px: 20 }
/** The level of the "Windy night" button (`WIND_PRESET_LEVEL` in the tracking crate). */
export const WIND_LEVEL = 15
/** Where the slider starts: the middle, and for the Moon its end (the Moon's preset is the firmest there is). */
export const defaultLevel = (p: ProfileId) => (p === 'moon' ? 100 : 50)

const same = (a: Numbers, b: Numbers) => a.window_s === b.window_s && Math.abs(a.deadband_px - b.deadband_px) < 0.01 && Math.abs(a.gain - b.gain) < 0.005 && a.fast_above_px === b.fast_above_px

/** Why the slider is greyed, or null. Every tracker (disc edge, full disc, planet, feature) and every mount feeds the one guider, so it applies to all of them. */
export function aggressivenessOff(status: Status | null): string | null {
  if (!status?.mount) return t('aggr.off_no_mount')
  if (status.guiding?.state === 'calibrating') return t('aggr.off_calibrating')
  return null
}

const zone = (level: number, prof: ProfileId) => (prof === 'moon' ? (level >= 90 ? 'aggr.zone_standard' : level <= 30 ? 'aggr.zone_gentle' : 'aggr.zone_balanced') : level <= 30 ? 'aggr.zone_gentle' : level >= 70 ? 'aggr.zone_firm' : 'aggr.zone_balanced')

/** The closed Guiding settings row's words: the level in words, then the averaging window and the dead band ("Balanced · 10 s · 3 px"), or null before the guider's numbers are known. */
export function useGuidingSummary(status: Status | null): string | null {
  const prof = profileOf(status)
  const [mem] = useSetting<Remembered>(`guiding.aggressiveness.${prof}`, null)
  const gp = status?.guide_params
  if (!gp) return null
  const nums: Numbers = { window_s: gp.window_s, deadband_px: gp.deadband_px, gain: gp.gain, fast_above_px: gp.fast_above_px }
  const word = !same(nums, mem?.nums ?? DEFAULT_NUMS) ? t('aggr.custom') : t(zone(mem?.level ?? defaultLevel(prof), prof))
  return t('tracktab.guiding_settings_summary', { level: word, window_s: gp.window_s, deadband_px: gp.deadband_px })
}

/** One slider, gentle to firm, for how hard the guider chases the position. It takes effect at once, also while guiding, and is remembered per profile. */
export function Aggressiveness({ status }: { status: Status | null }) {
  const prof = profileOf(status)
  const id = useId()
  const [mem, setMem] = useSetting<Remembered>(`guiding.aggressiveness.${prof}`, null)
  const [draft, setDraft] = useState<number | null>(null)
  const { err, run } = useAction()
  const timer = useRef<ReturnType<typeof setTimeout>>()
  const lastProf = useRef(prof)
  const off = aggressivenessOff(status)
  const gp = status?.guide_params
  const level = draft ?? mem?.level ?? defaultLevel(prof)

  const apply = (l: number) => run(async () => {
    const r = await api<Numbers>('PUT', '/guiding/aggressiveness', { level: l })
    setMem({ level: l, nums: { window_s: r.window_s, deadband_px: r.deadband_px, gain: r.gain, fast_above_px: r.fast_above_px } })
    setDraft(null)
  })
  const choose = (l: number) => { setDraft(l); clearTimeout(timer.current); timer.current = setTimeout(() => { void apply(l) }, 350) }
  useEffect(() => () => clearTimeout(timer.current), [])
  // another profile: its own remembered level goes to the guider (the numbers are the box's, one set), if a slider was ever used
  useEffect(() => {
    if (lastProf.current === prof) return
    lastProf.current = prof
    setDraft(null)
    if (!off && mem) void apply(mem.level)
  }, [prof]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!gp) return null

  const nums: Numbers = { window_s: gp.window_s, deadband_px: gp.deadband_px, gain: gp.gain, fast_above_px: gp.fast_above_px }
  const custom = !same(nums, mem?.nums ?? DEFAULT_NUMS)
  const moon = prof === 'moon'
  return (
    <div className="ctl aggr" data-testid="aggressiveness">
      <div className="ctl-head">
        <span className="ctl-name"><label htmlFor={id}>{t('aggr.label')}</label><Term id="aggressiveness"><></></Term></span>
        <output htmlFor={id} className="ctl-val aggr-val" data-testid="aggr-zone">{custom && draft == null ? t('aggr.custom') : t(zone(level, prof))}</output>
      </div>
      <input id={id} type="range" min={0} max={100} step={5} value={level} disabled={!!off} aria-describedby={`${id}-note`} aria-valuetext={t(zone(level, prof))} onChange={(e) => choose(parseFloat(e.target.value))} />
      <div className="aggr-ends hint-text" aria-hidden="true"><span>{t('aggr.end_gentle')}</span><span>{moon ? t('aggr.end_standard') : t('aggr.end_firm')}</span></div>
      <div className="btnrow tight">
        <button type="button" className="small" disabled={!!off} aria-pressed={level === WIND_LEVEL && !custom} onClick={() => { setDraft(WIND_LEVEL); clearTimeout(timer.current); void apply(WIND_LEVEL) }}>{t('aggr.windy')}</button>
      </div>
      <div className="hint-text" id={`${id}-note`} data-testid="aggr-note">
        {off ? <>{t('aggr.not_available_here', { why: off })}</> : custom && draft == null ? t('aggr.custom_note') : t('aggr.note')}
        {!off && moon && <>{' '}{t('aggr.moon_note')}</>}
        {!off && prof === 'planet' && <>{' '}{t('aggr.planet_note')}</>}
      </div>
      <details className="aggr-nums">
        <summary>{t('aggr.numbers')}</summary>
        <dl data-testid="aggr-numbers">
          <dt>{t('guidesettings.averaging_window')}</dt><dd>{gp.window_s} s</dd>
          <dt>{t('guidesettings.dead_band')}</dt><dd>{gp.deadband_px} px</dd>
          <dt>{t('guidesettings.correction_per_pulse')}</dt><dd>{Math.round(gp.gain * 100)} %</dd>
          <dt>{t('guidesettings.fast_above')}</dt><dd>{gp.fast_above_px} px</dd>
        </dl>
        <div className="hint-text">{t('aggr.speeds_unchanged', { speed: gp.speed, fast_speed: gp.fast_speed })}</div>
      </details>
      <ErrorLine error={err} />
    </div>
  )
}
