import { ReactNode, useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { Field, useAction, ErrorLine } from './ui'
import { Modal } from './Modal'
import { Library, LibraryFile, LibraryView, PlanChoice, useLibrary } from './CalibrationModal'
import { baseName, darkDeltaText, Choice, choices, durationText, Kind, listText, planOf, StateId, Step, summary, wordText } from '../calline'
import { useCalLine } from '../useCalLine'
import { LaneList, lacksDark, useLaneList, msText } from '../laneDarks'
import { LaneRows, SeriesProgress, seriesOf, TakeSeries } from './LaneDarks'
import { useSetting } from '../settings'
import { ExposureSelect } from '../deepsky/capture/Exposure'
import { usePlans } from '../deepsky/plan/api'
import { GainCheck } from './GainCheck'
import { FrameCount, useFrameCount } from './FrameCount'
import { defaultDarkFrames, FLAT_FRAMES, rawFrameBytes, takeSeconds } from '../calframes'
import { noun, ProfileId } from '../profile'
import { fmtNumber, t } from '../i18n'

/** The state words, drawn with a shape as well as a word (never colour alone). The keys are quoted here so that `check-i18n` sees them. */
const STATE_KEY: Record<StateId, string> = {
  no_camera: 'calline.state_no_camera', ready: 'calline.state_ready', chosen: 'calline.state_chosen', todo: 'calline.state_todo', no_longer_fits: 'calline.state_no_longer_fits', taking: 'calline.state_taking',
  saving: 'calline.state_saving', skipped: 'calline.state_skipped', after_flat: 'calline.state_after_flat', not_needed: 'calline.state_not_needed',
}
const NAME_KEY: Record<Kind, string> = { flat: 'calline.step_flat', flat_dark: 'calline.step_flat_dark', dark: 'calline.step_dark' }
const TERM_KEY: Record<Kind, string> = { flat: 'term.flat', flat_dark: 'term.flat_dark', dark: 'term.dark' }
const WHAT_FLAT: Record<ProfileId, string> = { sun_white: 'calline.what_flat_sun_white', sun_ha: 'calline.what_flat_sun_ha', moon: 'calline.what_flat_moon', planet: 'calline.what_flat_planet', deep_sky: 'calline.what_flat_deep_sky', other: 'calline.what_flat_other' }
const SKIP_KEY: Record<Kind, string> = { flat: 'calline.skip_flat', flat_dark: 'calline.skip_flat_dark', dark: 'calline.skip_dark' }
const CHOOSE_TITLE: Record<Kind, string> = { flat: 'calline.choose_title_flat', flat_dark: 'calline.choose_title_flat_dark', dark: 'calline.choose_title_dark' }
const START_KEY: Record<Kind, string> = { flat: 'calline.start_flat', flat_dark: 'calline.start_flat_dark', dark: 'calline.start_dark' }

const ms = (us: number) => t('calline.value_ms', { ms: fmtNumber(us / 1000, { maximumFractionDigits: us < 10000 ? 2 : 0 }) })
const ctl = (status: Status | null, id: string) => status?.camera?.controls.find((c) => c.id === id)?.value
/** The shape of a state: check, triangle, ring, dash, open arc. */
function Mark({ state }: { state: StateId }) {
  const p = { viewBox: '0 0 16 16', width: 16, height: 16, 'aria-hidden': true, focusable: false, className: `cb-mark ${state}` } as const
  switch (state) {
    case 'ready': case 'chosen': return <svg {...p}><circle cx="8" cy="8" r="7" fill="currentColor" /><path d="M4.6 8.2l2.4 2.4 4.4-5" fill="none" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" /></svg>
    case 'no_longer_fits': return <svg {...p}><path d="M8 1.5L15 14H1z" fill="currentColor" strokeLinejoin="round" stroke="currentColor" strokeWidth="1.2" /><path d="M8 6v4M8 11.6v.4" stroke="var(--mark-ink, #0e0c0b)" strokeWidth="1.8" strokeLinecap="round" /></svg>
    case 'taking': case 'saving': return <svg {...p}><path d="M8 2a6 6 0 1 1-6 6" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
    case 'skipped': case 'not_needed': return <svg {...p}><path d="M3 8h10" stroke="currentColor" strokeWidth="2" strokeLinecap="round" /></svg>
    case 'after_flat': return <svg {...p}><circle cx="8" cy="8" r="6.2" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M8 4.6V8l2.4 1.4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" /></svg>
    default: return <svg {...p}><circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeWidth="1.8" strokeDasharray="3 2.4" /></svg>
  }
}
const Lock = () => <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true" focusable="false" className="cb-lock"><rect x="3" y="7" width="10" height="7" rx="1.5" fill="currentColor" /><path d="M5.2 7V5.2a2.8 2.8 0 0 1 5.6 0V7" fill="none" stroke="currentColor" strokeWidth="1.6" /></svg>

/** What a step shows under its name: what it will apply, or why not. One whole sentence per case. */
function WillUse({ s, lib, status }: { s: Step; lib: Library | null; status: Status | null }) {
  const f = s.entry
  const name = f ? baseName(f.file) : ''
  const date = f?.written_utc ? f.written_utc.slice(0, 10) : ''
  const frames = f?.frames ?? 0
  if ((s.state === 'ready' || s.state === 'chosen') && f) {
    const then = f.settings.temp_c, now = lib?.settings?.temp_c
    return (
      <>
        <p className="cb-use">{t(s.busy === 'recording' ? 'calline.in_use' : 'calline.will_use', { name, date, count: frames })}</p>
        {s.match === 'temperature' && then != null && now != null && (status?.camera && !status.camera.cooler?.available
          // an uncooled sensor warms while it records: the difference is stated, in the green of "applied"
          ? <p className="hint-text ok" data-testid="dark-temp-note">{t('calline.temperature_applied_uncooled', { then: fmtNumber(Math.round(then)), now: fmtNumber(Math.round(now)), difference: darkDeltaText(Math.round(now) - Math.round(then)) })}</p>
          : <p className="hint-text">{t('calline.temperature_applied', { then: fmtNumber(Math.round(then)), now: fmtNumber(Math.round(now)) })}</p>)}
        {s.match === 'short' && lib?.dark?.exposure_us != null && lib.settings?.exposure_us != null && <p className="hint-text" data-testid="dark-short-note">{t('lanedarks.why_short', { used: msText(lib.dark.exposure_us), wanted: msText(lib.settings.exposure_us) })}</p>}
        {s.kind === 'dark' && lib?.settings?.roi && <p className="hint-text">{t('calline.region_note', { width: lib.settings.roi[2], height: lib.settings.roi[3], x: lib.settings.roi[0], y: lib.settings.roi[1] })}</p>}
      </>
    )
  }
  if (s.state === 'no_longer_fits' && f) {
    return (
      <>
        <p className="cb-use">{t('calline.was', { name, date })}</p>
        <p className="hint-text">{s.cure ? t('calline.no_longer_fits_reason', { setting: wordText(s.cure.word), then: settingValue(s.cure.word, s.cure.value), now: settingValue(s.cure.word, nowValue(s.cure.word, lib)) }) : t('calline.no_longer_fits_many', { list: listText(s.differs.map(wordText)) })}</p>
      </>
    )
  }
  if (s.state === 'skipped') {
    // the plan says none: the recorder and the stacker apply no {kind} (their note says "skipped by choice")
    const key = s.defaulted && s.kind === 'flat' ? 'calline.skip_flat_planet' : SKIP_KEY[s.kind]
    return (
      <>
        <p className="cb-use">{t(key)}</p>
        <p className="hint-text">{t(s.stillApplied ? 'calline.skip_default_still_applied' : 'calline.skip_raw')}</p>
      </>
    )
  }
  if (s.state === 'after_flat') return <p className="cb-use">{t('calline.why_needs_flat')}</p>
  if (s.state === 'not_needed') return <p className="cb-use">{t(s.why === 'dark_covers_it' ? 'calline.why_dark_covers_it' : 'calline.why_no_flat_used')}</p>
  if (s.state === 'no_camera') return <p className="cb-use">{t(status?.box?.mode === 'deepsky' ? 'calline.why_no_camera_ds' : 'calline.why_no_camera')}</p>
  if (s.notOnDrive) return <p className="cb-use">{t(s.kind === 'flat' ? 'calline.flat_not_on_drive' : 'calline.dark_not_on_drive')}</p>
  return <p className="cb-use">{t('calline.will_use_nothing')}</p>
}
const settingValue = (word: string, v: number | null) => (v == null ? '?' : word === 'exposure' ? ms(v) : fmtNumber(Math.round(v)))
const nowValue = (word: string, lib: Library | null) => (word === 'gain' ? lib?.settings?.gain : word === 'offset' ? lib?.settings?.offset : lib?.settings?.exposure_us) ?? null

function WhatToDo({ s, profile, flat, lib }: { s: Step; profile: ProfileId; flat: LibraryFile | null; lib: Library | null }) {
  if (s.kind === 'flat') return <p className="hint-text">{t(WHAT_FLAT[profile])}</p>
  if (s.kind === 'flat_dark') return <p className="hint-text">{flat?.flat_exposure_us != null ? t('calline.what_flat_dark', { exposure: ms(flat.flat_exposure_us) }) : t('calline.what_flat_dark_unknown')}</p>
  const k = lib?.settings
  return k && k.exposure_us != null ? <p className="hint-text">{t('calline.what_dark', { exposure: ms(k.exposure_us), gain: k.gain != null ? fmtNumber(Math.round(k.gain)) : '?' })}</p> : null
}

/** The exposures of the active plan's frames (seconds), the longest first; none when `on` is false. */
function usePlanExposures(on: boolean): number[] {
  const { doc } = usePlans()
  if (!on || !doc) return []
  const all = doc.form.targets.filter((x) => x.enabled !== false).flatMap((x) => (x.blocks ?? []).filter((b) => b.enabled !== false).map((b) => b.exposure_s))
  return [...new Set(all)].sort((a, b) => b - a)
}

/** Taking it: what to do with your hands, the gauge (flats), how many frames and how long, then Start. */
function Take({ s, status, profile, flat, onClose }: { s: Step; status: Status | null; profile: ProfileId; flat: LibraryFile | null; onClose: () => void }) {
  const [level, setLevel] = useSetting('capture.flat_level', '50')
  const { err, busy, run } = useAction()
  const kind = s.kind
  // deep sky darks are taken at the plan's exposure (the frames they calibrate), not at whatever the camera was left at; another length can be chosen
  const planned = usePlanExposures(kind === 'dark' && profile === 'deep_sky')
  const [pick, setPick] = useState<number | 'camera' | null>(null)
  const planS = pick === 'camera' ? null : pick ?? planned[0] ?? null
  const exp = kind === 'flat_dark' ? flat?.flat_exposure_us ?? null : planS != null ? planS * 1e6 : (ctl(status, 'exposure_us') as number | undefined) ?? null
  // how many frames: the person's number, else (darks) what follows the exposure
  const cam = status?.camera
  const auto = kind === 'flat' ? { count: FLAT_FRAMES, capped: false } : defaultDarkFrames(exp, rawFrameBytes(cam))
  const chosen = { flat: useFrameCount('capture.flat_frames', FLAT_FRAMES), flat_dark: useFrameCount('capture.flat_dark_frames', auto.count), dark: useFrameCount('capture.dark_frames', auto.count) }
  const frames = chosen[kind]
  const count = frames.count
  const isDefault = count === auto.count
  const seconds = exp != null ? takeSeconds(count, exp, exp === ctl(status, 'exposure_us') ? cam?.fps ?? null : null) : null
  const mean = status?.camera?.mean ?? 0
  const target = Math.min(90, Math.max(10, parseFloat(level) || 50))
  const sun = profile === 'sun_white' || profile === 'sun_ha'
  // long darks: the exposure is chosen here, not on another screen (it sets the camera's exposure, as the live view's control does)
  const choose = kind === 'dark' && (profile === 'deep_sky' || profile === 'other')
  const gain = ctl(status, 'gain'), offset = ctl(status, 'offset')
  const start = () => run(async () => {
    if (kind === 'flat') await api('POST', '/capture/flats', { frames: count, level: target / 100 })
    else if (kind === 'flat_dark') await api('POST', '/capture/flat-darks', { frames: count })
    else {
      if (planS != null) await api('PUT', '/camera/control', { id: 'exposure_us', value: Math.round(planS * 1e6) })
      await api('POST', '/capture/darks', { frames: count })
    }
    onClose()
  })
  return (
    <div className="cb-detail-in" data-testid={`take-${kind}`}>
      <ol className="cb-hands">
        {kind === 'flat' ? (
          <>
            <li>{t('calline.flat_steps_1', { target: noun(profile) })}</li>
            <li>{t(sun ? 'calline.flat_steps_2_sun' : 'calline.flat_steps_2_night')}</li>
            <li>{t('calline.flat_steps_3')}</li>
          </>
        ) : (
          <>
            <li>{t('calline.dark_steps_1')}</li>
            <li>{kind === 'flat_dark' ? t('calline.flat_dark_steps_2', { exposure: exp != null ? ms(exp) : '?' }) : t(choose ? 'calline.dark_steps_2_choose' : 'calline.dark_steps_2')}</li>
          </>
        )}
      </ol>
      {kind === 'dark' && (
        <div className="cb-dark-settings" data-testid="dark-settings">
          {planned.length > 0 && (
            <Field label={t('calline.dark_for_plan')}>{(id) => (
              <select id={id} data-testid="dark-plan-exposure" value={planS ?? 'camera'} disabled={busy} onChange={(e) => setPick(e.target.value === 'camera' ? 'camera' : Number(e.target.value))}>
                {planned.map((v) => <option key={v} value={v}>{t('calline.dark_plan_seconds', { seconds: fmtNumber(v) })}</option>)}
                <option value="camera">{t('calline.dark_other_length')}</option>
              </select>
            )}</Field>
          )}
          {choose && planS == null && <Field label={t('calline.dark_exposure')}>{(id) => <ExposureSelect status={status} id={id} label={t('calline.dark_exposure')} disabled={busy} run={run} />}</Field>}
          {gain != null && !status?.camera?.gain_unchecked && <p className="hint-text" data-testid="dark-gain">{offset != null ? t('calline.dark_gain_offset', { gain: fmtNumber(Math.round(gain)), offset: fmtNumber(Math.round(offset)) }) : t('calline.dark_gain_only', { gain: fmtNumber(Math.round(gain)) })}</p>}
          <GainCheck status={status} />
        </div>
      )}
      {kind === 'flat' && (
        <div className="cb-gauge">
          <progress max={100} value={Math.round(mean * 100)} aria-label={t('calline.flat_level', { mean: Math.round(mean * 100), level: Math.round(target) })} />
          <div className="hint-text" role="status">{t('calline.flat_level', { mean: Math.round(mean * 100), level: Math.round(target) })}</div>
        </div>
      )}
      <FrameCount label={kind === 'flat' ? t('flats.flat_frames') : kind === 'flat_dark' ? t('flats.flat_dark_frames') : t('darks.dark_frames')} frames={frames} byExposure={kind !== 'flat'} capped={auto.capped && isDefault} />
      <p className="hint-text" data-testid="take-note">{kind === 'flat' ? t('calline.flat_note', { count }) : t('calline.dark_note', { count, duration: seconds != null ? durationText(seconds) : '?' })}</p>
      <p className="hint-text">{t('calline.keep_note')}</p>
      {kind === 'flat' && (
        <details className="cb-more">
          <summary>{t('calline.more_options')}</summary>
          <Field label={t('flats.target_level')}>{(id) => <input id={id} inputMode="numeric" value={level} onChange={(e) => setLevel(e.target.value)} />}</Field>
        </details>
      )}
      <div className="btnrow tight">
        <button type="button" className="grow" onClick={onClose}>{t('calline.cancel')}</button>
        <button type="button" className="primary grow" disabled={busy} onClick={start}>{t(START_KEY[kind])}</button>
      </div>
      <ErrorLine error={err} />
    </div>
  )
}

/** A run of this kind: the progress with its numbers, the stage, and Stop (that says first what it keeps). */
function Progress({ s, status }: { s: Step; status: Status | null }) {
  const { err, busy, run } = useAction()
  const c = status?.capture.calibration
  const total = c?.total ?? 0
  const done = c?.done ?? 0
  const finding = c?.state === 'finding_exposure'
  const exp = (ctl(status, 'exposure_us') as number | undefined) ?? 0
  const left = exp ? durationText(((Math.max(0, total - done)) * exp) / 1e6) : '?'
  const text = finding ? t('calline.stage_finding_exposure') : t('calline.progress', { done, count: total, exposure: exp ? ms(exp) : '?', left })
  return (
    <div className="cb-detail-in" data-testid={`run-${s.kind}`}>
      <progress max={Math.max(total, 1)} value={done} aria-label={text} />
      <p className="hint-text" role="status">{text}</p>
      <ul className="cb-stages">
        <li className={s.state === 'saving' ? 'done' : 'now'}>{finding ? t('calline.stage_finding_exposure') : t('calline.stage_taking')}</li>
        <li className={s.state === 'saving' ? 'now' : ''}>{t('calline.stage_saving')}</li>
      </ul>
      <p className="hint-text">{t('calline.hold_settings')}</p>
      <p className="hint-text">{t('calline.stop_keeps')}</p>
      <div className="btnrow tight"><button type="button" className="danger grow" disabled={busy || s.state === 'saving'} onClick={() => run(() => api('POST', '/capture/stop', {}))}>{t('calline.stop')}</button></div>
      <ErrorLine error={err} />
    </div>
  )
}

/** Choose: the masters that fit these settings first, with why; the others greyed with what differs. A choice is the plan: the recorder applies that master while it fits. */
function Choose({ s, lib, flatFile, settings, plan, setPlan, onClose }: { s: Step; lib: Library | null; flatFile: string | null; settings: string; plan: PlanChoice; setPlan: (c: PlanChoice) => void; onClose: () => void }) {
  const rows = choices(lib, s.kind, flatFile)
  const fits = rows.filter((r) => r.fits), no = rows.filter((r) => !r.fits)
  const pick = rows.find((r) => r.automatic)
  const today = pick
    ? t(s.kind === 'flat' ? 'calline.auto_flat_today' : 'calline.auto_dark_today', { name: baseName(pick.file.file), date: pick.file.written_utc?.slice(0, 10) ?? '' })
    : t('calline.auto_none')
  const mine = typeof plan === 'object' ? plan.file : null
  const pick_ = (c: PlanChoice) => { setPlan(c); onClose() }
  const item = (r: Choice, ok: boolean) => (
    <li key={r.file.file} role="radio" aria-checked={mine === r.file.file} aria-disabled={ok ? undefined : 'true'} className={`cb-opt${ok ? '' : ' off'}${mine === r.file.file ? ' on' : ''}`}
      {...(ok ? { tabIndex: 0, onClick: () => pick_({ file: r.file.file }), onKeyDown: (e: React.KeyboardEvent) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick_({ file: r.file.file }) } } } : {})}>
      <b>{baseName(r.file.file)}</b> <span className="hint-text">{r.file.written_utc?.slice(0, 10)}{r.file.frames != null ? ` · ${t('calline.frames_count', { count: r.file.frames })}` : ''}</span>
      {ok
        ? <div className="cb-checks">{r.checks.map((c) => <span key={c.word} className="cb-check">{t('calline.fits_item', { what: wordText(c.word), value: c.text })}</span>)}</div>
        : <div className="hint-text">{t('calline.no_fit_reason', { list: listText(r.differs.map(wordText)) })}</div>}
    </li>
  )
  return (
    <div className="cb-detail-in" data-testid={`choose-${s.kind}`}>
      <h4 className="cb-h">{t(CHOOSE_TITLE[s.kind])}</h4>
      <p className="hint-text">{t('calline.choose_intro', { settings })}</p>
      <ul role="radiogroup" aria-label={t(CHOOSE_TITLE[s.kind])} className="cb-opts">
        <li role="radio" aria-checked={plan === 'auto'} className="cb-opt auto" tabIndex={0} onClick={() => pick_('auto')} onKeyDown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick_('auto') } }}>
          <b>{t('calline.auto_title')}</b>
          <div className="hint-text">{today}</div>
        </li>
      </ul>
      {fits.length > 0 && <><h4 className="cb-h">{t('calline.fits_group', { count: fits.length })}</h4><ul className="cb-opts" role="radiogroup" aria-label={t('calline.fits_group', { count: fits.length })}>{fits.map((r) => item(r, true))}</ul></>}
      {no.length > 0 && <><h4 className="cb-h">{t('calline.no_fit_group', { count: no.length })}</h4><ul className="cb-opts" role="radiogroup" aria-label={t('calline.no_fit_group', { count: no.length })}>{no.map((r) => item(r, false))}</ul></>}
      <p className="hint-text">{t('calline.choose_note')}</p>
      <div className="btnrow tight"><button type="button" className="grow" onClick={onClose}>{t('calline.back')}</button></div>
    </div>
  )
}

/** When a panel or the progress of a box appears, bring it into view inside the sheet's own scroller (the page never scrolls, ADR 0022), put the keyboard on its first control and flash it once, so a press never looks like it did nothing. */
function useReveal<T extends HTMLElement>(on: boolean) {
  const ref = useRef<T>(null)
  useEffect(() => {
    const el = ref.current
    if (!on || !el) return
    const calm = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false
    el.scrollIntoView({ block: 'nearest', behavior: calm ? 'auto' : 'smooth' })
    const first = el.querySelector<HTMLElement>('input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled]), [tabindex="0"]')
    ;(first ?? el).focus({ preventScroll: true })
    if (!calm) { el.classList.add('cb-flash'); const id = window.setTimeout(() => el.classList.remove('cb-flash'), 1300); return () => window.clearTimeout(id) }
  }, [on])
  return ref
}

/** The panel under a box (Take new or Choose). */
function Detail({ kind, children }: { kind: Kind; children: ReactNode }) {
  const ref = useReveal<HTMLDivElement>(true)
  return <div className="cb-detail" data-detail={kind} ref={ref}>{children}</div>
}

type Panel = { kind: Kind; mode: 'take' | 'choose' }

/** One box of the line: number, name, state (a shape and a word), what it will apply, and Take new, Choose, Skip. */
function StepBox({ s, n, lib, status, profile, flat, lanes, panel, setPanel, skip, putBack, children }: {
  /** A recording with lanes: the Dark step lists them (null otherwise). */
  lanes?: LaneList | null
  s: Step; n: number; lib: Library | null; status: Status | null; profile: ProfileId; flat: LibraryFile | null
  panel: Panel | null; setPanel: (p: Panel | null) => void; skip: (k: Kind, skipped: boolean) => void; putBack: (s: Step) => void; children?: ReactNode
}) {
  // the lanes of the recording replace the one exposure of the Dark step; a skipped dark stays a skipped step
  const list = s.kind === 'dark' && s.state !== 'skipped' && s.state !== 'no_camera' ? lanes ?? null : null
  const lacking = list ? list.rows.filter(lacksDark).length : 0
  const listState = list ? (lacking ? 'part' : 'ready') : null
  const series = s.kind === 'dark' && !!status?.capture.calibration?.series
  const mine = panel?.kind === s.kind ? panel.mode : null
  const hasMasters = (lib?.files ?? []).some((f) => (s.kind === 'flat' ? f.kind === 'flat' : f.kind === 'dark'))
  const running = s.state === 'taking' || s.state === 'saving'
  const waiting = s.state === 'after_flat' || s.state === 'not_needed' || s.state === 'no_camera'
  const word = list && !series && !(s.state === 'taking' || s.state === 'saving')
    ? (lacking ? t('lanedarks.ready_of', { ready: list.rows.length - lacking, count: list.rows.length }) : t(STATE_KEY.ready))
    : t(STATE_KEY[s.state])
  const name = t(NAME_KEY[s.kind])
  const kindWord = t(TERM_KEY[s.kind])
  // why an action is greyed, written under the buttons (never only a tooltip)
  const whyTake = s.state === 'no_camera' ? t(status?.box?.mode === 'deepsky' ? 'calline.why_no_camera_ds' : 'calline.why_no_camera') : s.busy === 'recording' ? t('calline.why_recording_take') : s.busy === 'run' ? t('calline.why_wait_run', { kind: kindWord }) : s.state === 'after_flat' ? t('calline.why_needs_flat') : null
  const whyLock = s.busy === 'recording' ? t('calline.why_recording_locked') : s.busy === 'run' ? t('calline.why_wait_run', { kind: kindWord }) : null
  const whyChoose = whyLock ?? (waiting ? whyTake : !hasMasters ? t('calline.why_library_empty') : null)
  const takeOff = !!whyTake || waiting
  const chooseOff = !!whyChoose || waiting
  const skipOff = !!whyLock || s.state === 'no_camera' || s.state === 'not_needed' || s.state === 'after_flat'
  const why = whyTake ?? whyChoose
  const whyId = `cal-why-${s.kind}`
  const planetDefault = profile === 'planet' && s.kind === 'flat' && s.state === 'skipped' && s.defaulted
  const progressRef = useReveal<HTMLDivElement>(running)
  const primary = list ? lacking > 0 : s.state === 'todo' || s.state === 'no_longer_fits'
  return (
    <div className={`cb cb-${running || !listState ? s.state : listState}${list ? ' cb-lanes' : ''}`} style={{ ['--col' as string]: n }} data-step={s.kind} data-state={running || !listState ? s.state : listState}>
      <section className="cb-main" aria-label={t('calline.step_label', { n, name, state: word })}>
        <header className="cb-head">
          <span className="cb-n" aria-hidden="true">{n}</span>
          <h3 className="cb-name">{name}</h3>
          <span className="cb-state" data-testid={`state-${s.kind}`}><Mark state={running || !listState ? s.state : listState === 'ready' ? 'ready' : 'no_longer_fits'} /><span>{word}</span>{s.busy === 'recording' && <span className="cb-locked"><Lock /><span className="sr-only">{t('calline.state_locked')}</span></span>}</span>
        </header>
        {series ? null : list ? (
          (
            <>
              <p className="hint-text">{t(list.running ? 'lanedarks.for_running' : list.recipe === 'prominence' ? 'lanedarks.for_prominence' : 'lanedarks.for_hdr')}</p>
              <LaneRows list={list} />
            </>
          )
        ) : (
          <>
            <WhatToDo s={s} profile={profile} flat={flat} lib={lib} />
            <WillUse s={s} lib={lib} status={status} />
          </>
        )}
        {s.kind === 'flat' && lanes && <p className="hint-text" data-testid="flat-every-lane">{t('lanedarks.flat_every_lane')}</p>}
        {s.cure && !list && s.state === 'no_longer_fits' && !s.busy && (
          <div className="btnrow tight"><button type="button" className="grow" onClick={() => putBack(s)} data-testid={`putback-${s.kind}`}>{t('calline.put_back', { setting: wordText(s.cure.word), value: settingValue(s.cure.word, s.cure.value) })}</button></div>
        )}
        {!running && (
          <div className="cb-actions" role="group" aria-label={name}>
            <button type="button" className={`cb-take${primary && !takeOff ? ' primary' : ''}`} disabled={takeOff} aria-describedby={why ? whyId : undefined} aria-expanded={mine === 'take'} onClick={() => setPanel(mine === 'take' ? null : { kind: s.kind, mode: 'take' })}>{list && lacking ? t('lanedarks.take_missing', { count: seriesOf(list.rows, false).length }) : t('calline.take_new')}</button>
            <button type="button" className="cb-choose" disabled={chooseOff} aria-describedby={why ? whyId : undefined} aria-expanded={mine === 'choose'} onClick={() => setPanel(mine === 'choose' ? null : { kind: s.kind, mode: 'choose' })}>{t('calline.choose')}</button>
            <button type="button" className="cb-skip" disabled={skipOff} aria-describedby={whyLock ? whyId : undefined} onClick={() => { setPanel(null); skip(s.kind, s.state !== 'skipped' || s.stillApplied) }}>{s.state === 'skipped' && !s.stillApplied ? (planetDefault ? t('calline.take_flat_after_all') : t('calline.change')) : t('calline.skip')}</button>
          </div>
        )}
        {why && !running && <p className="hint-text cb-why" id={whyId}>{why}</p>}
        {running && <div className="cb-progress-in" ref={progressRef} tabIndex={-1}>{series ? <SeriesProgress status={status} /> : <Progress s={s} status={status} />}</div>}
      </section>
      {children}
    </div>
  )
}

/** The sheet "Darks and flats": a line of three boxes (Flat, Flat dark, Dark) in the order you do them at the telescope; the Library is its second level. */
export function DarksFlatsSheet({ status, onClose }: { status: Status | null; onClose: () => void }) {
  const [level, setLevel] = useState<'line' | 'library'>('line')
  return (
    <Modal title={level === 'line' ? t('calline.title') : t('calibrationmodal.flats_and_darks')} onClose={onClose} className="calline-modal">
      <div className="modal-view"><DarksFlatsBody status={status} level={level} setLevel={setLevel} onDone={onClose} /></div>
    </Modal>
  )
}

/** The three boxes and the library level, the sheet's content: the sheet wraps it in a dialog, the deep-sky Calibration library panel shows it in place (`onDone` is the sheet's Done button, which a panel does not have). */
export function DarksFlatsBody({ status, level, setLevel, onDone }: { status: Status | null; level: 'line' | 'library'; setLevel: (l: 'line' | 'library') => void; onDone?: () => void }) {
  const [reload, setReload] = useState(0)
  const [panel, setPanel] = useState<Panel | null>(null)
  const lib = useLibrary(status, true, reload)
  const line = useCalLine(status, lib)
  const { steps, profile } = line
  const lanes = useLaneList(status, profile, lib)
  const sum = summary(steps, line.recording)
  const covered = lanes ? lanes.rows.filter((r) => !lacksDark(r)).length : 0
  const flatReady = steps.some((x) => x.kind === 'flat' && (x.state === 'ready' || x.state === 'chosen'))
  const laneSummary = lanes && !line.recording && steps.some((x) => x.kind === 'dark' && x.state !== 'skipped')
    ? t(flatReady ? 'lanedarks.summary_flat' : 'lanedarks.summary', { ready: covered, count: lanes.rows.length })
    : null
  const flatStep = steps.find((s) => s.kind === 'flat')!
  const flatUsed = flatStep.state === 'ready' || flatStep.state === 'chosen'
  const flatFile = flatUsed ? flatStep.file : null
  const flatEntry = flatUsed ? flatStep.entry : null
  const plan = planOf(lib)
  const running = steps.some((s) => s.state === 'taking' || s.state === 'saving')
  const { err, run } = useAction()
  // a recording or a run closes the panels: they are about starting something
  useEffect(() => { if (line.recording || running) setPanel(null) }, [line.recording, running])
  const k = lib?.settings
  const cam = status?.camera
  const settings = cam && k
    ? t('calline.for_settings', { camera: cam.name, exposure: k.exposure_us != null ? ms(k.exposure_us) : '?', gain: k.gain != null ? fmtNumber(Math.round(k.gain)) : '?', width: cam.width, height: cam.height, bin: k.binning ?? 1, bits: cam.bits })
    : ''
  const putBack = (s: Step) => { if (s.cure) run(() => api('PUT', '/camera/control', { id: s.cure!.control, value: s.cure!.value })) }
  return (
    <>
        <div className="modal-body">
          {level === 'library' ? (
            <>
              <button type="button" className="quiet back" onClick={() => setLevel('line')}>{t('calline.back_to_line')}</button>
              <LibraryView status={status} lib={lib} onChanged={() => setReload((n) => n + 1)} />
            </>
          ) : (
            <>
              {settings && <p className="hint-text cal-for" data-testid="calline-for">{settings}</p>}
              <p className="calline-summary" role="status" data-testid="calline-summary">{laneSummary ?? t(sum.key, sum.params)}</p>
              {line.recording && <div className="locked-line" role="status">{t('calline.why_recording_locked')}</div>}
              <div className="calline-steps" data-testid="calline-steps">
                {steps.map((s, i) => (
                  <StepBox key={s.kind} s={s} n={i + 1} lib={lib} status={status} profile={profile} flat={flatEntry} lanes={lanes} panel={panel} setPanel={setPanel} skip={(k, on) => line.setPlan(k, on ? 'skip' : 'auto')} putBack={putBack}>
                    {panel?.kind === s.kind && (
                      <Detail kind={s.kind}>
                        {panel.mode === 'take'
                          ? (s.kind === 'dark' && lanes ? <TakeSeries status={status} list={lanes} onClose={() => setPanel(null)} /> : <Take s={s} status={status} profile={profile} flat={flatEntry} onClose={() => setPanel(null)} />)
                          : <Choose s={s} lib={lib} flatFile={flatFile} settings={settings} plan={plan[s.kind]} setPlan={(c) => line.setPlan(s.kind, c)} onClose={() => setPanel(null)} />}
                      </Detail>
                    )}
                  </StepBox>
                ))}
              </div>
              <ErrorLine error={err} />
              {status?.camera?.bayer && <p className="hint-text">{t('calline.colour_mosaic')}</p>}
              {status?.filter_wheel?.filter && <p className="hint-text">{t('calline.through_filter', { filter: status.filter_wheel.filter })}</p>}
              <p className="hint-text">{t(status?.box?.mode === 'deepsky' ? 'calline.tracking_note_ds' : 'calline.tracking_note')}</p>
            </>
          )}
        </div>
        <div className="modal-foot">
          <div className="btnrow tight">
            {level === 'line' && <button type="button" className="grow" onClick={() => setLevel('library')} data-testid="calline-library">{t('calline.library')}</button>}
            {onDone && <button type="button" className="primary grow" onClick={onDone}>{t('calline.done')}</button>}
          </div>
        </div>
    </>
  )
}
