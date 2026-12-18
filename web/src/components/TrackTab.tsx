import { ReactNode } from 'react'
import { api, Status, calibrationFailed, isCalibrationFailure } from '../api'
import { Disclosure, Empty, Section, Segmented, ToneIcon, useAction } from './ui'
import { useHold } from '../hold'
import { isSun, noun, profileOf, why } from '../profile'
import { useSetting } from '../settings'
import { GuideSettings } from './GuideSettings'
import { Aggressiveness } from './Aggressiveness'
import { Term } from './Term'
import { calQuality } from '../calquality'
import { t as tx, rich } from '../i18n'
import { serverTime } from '../timeofday'

type Mode = 'limb' | 'anchor' | 'sun_disc' | 'planet'
const MODES: { id: Mode; label: string; help: string }[] = [
  { id: 'limb', get label() { return tx('tracktab.disc_edge') }, get help() { return tx('tracktab.fits_the_visible_edge_limb') } },
  { id: 'anchor', get label() { return tx('tracktab.feature') }, get help() { return tx('tracktab.follow_a_sunspot_filament_or') } },
  { id: 'sun_disc', get label() { return tx('tracktab.full_disc') }, get help() { return tx('tracktab.centroid_of_the_whole_disc') } },
  { id: 'planet', get label() { return tx('tracktab.planet_centroid') }, get help() { return tx('tracktab.follows_the_brightest_small_disc') } },
]

/** The mode help in the words of the profile (the texts are written for the Sun; one whole sentence per case, so a translation can word each). */
function modeHelp(id: Mode, p: ReturnType<typeof profileOf>): string {
  if (id === 'limb') return tx(p === 'moon' ? 'tracktab.help_limb_moon' : 'tracktab.help_limb')
  if (id === 'anchor') return tx(p === 'moon' ? 'tracktab.help_anchor_moon' : p === 'planet' ? 'tracktab.help_anchor_planet' : p === 'other' ? 'tracktab.help_anchor_other' : 'tracktab.help_anchor')
  return MODES.find((m) => m.id === id)?.help ?? ''
}

const angle = (v: { x: number; y: number }) => `${((Math.atan2(v.y, v.x) * 180) / Math.PI).toFixed(0)}°`

function Check({ done, bad }: { done: boolean; bad?: boolean }) {
  return (
    <span className={`tick ${done ? 'done' : ''} ${bad ? 'bad' : ''}`} aria-hidden="true">
      {done && <svg viewBox="0 0 12 12" width="12" height="12"><path d="M2.5 6.5l2.5 2.5 4.5-5.5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>}
    </span>
  )
}

function Step({ done, bad, warn, title, state, action, children, tour }: { tour?: string; done: boolean; bad?: boolean; warn?: boolean; title: string; state: ReactNode; action?: ReactNode; children?: ReactNode }) {
  return (
    <li className="step" data-tour={tour}>
      <Check done={done} bad={bad} />
      <div className="step-main">
        <div className="step-head"><b>{title}</b><span className={`step-state ${bad ? 'bad' : warn ? 'warn' : done ? 'ok' : ''}`}>{state}</span></div>
        {children}
        {action}
      </div>
    </li>
  )
}

/** Step 3: choose what to follow, calibrate once, then hold position. */
export function TrackTab({ status, anchorPick, setAnchorPick, next, toCamera }: { status: Status | null; anchorPick: boolean; setAnchorPick: (b: boolean) => void; goto: (t: 'aim') => void; next: () => void; toCamera: () => void }) {
  // what was chosen, or the profile's own default (a setting that was never changed, or one this profile cannot use, follows the profile):
  // Planet centroid for Planet, Feature for Other, Disc edge for the Sun and the Moon
  const [chosen, setMode] = useSetting<Mode | ''>('tracking.mode', '')
  const prof = profileOf(status)
  const sunLike = isSun(prof) // the words say "solar" only for the Sun profiles
  const profileMode: Mode = prof === 'planet' ? 'planet' : prof === 'other' ? 'anchor' : 'limb'
  const offFor = (m: Mode) => (m === 'anchor' ? null : m === 'planet' ? why(prof, 'planetTracker') : why(prof, 'limb'))
  const mode: Mode = chosen && !offFor(chosen) ? chosen : profileMode
  const [radius, setRadius] = useSetting('tracking.radius', '')
  const { err, run } = useAction()
  const t = status?.tracking
  const g = status?.guiding
  const hold = useHold(status)
  const cam = status?.camera
  if (!cam || !status) return <Empty>{tx('tracktab.open_the_camera_first_tracking', { status: noun(profileOf(status)) })}<div className="btnrow"><button type="button" className="primary grow" onClick={toCamera}>{tx('tracktab.open_the_camera_camera_tab')}</button></div></Empty>

  const o = status.optics
  const sun = status.sun
  const mismatch = mode === 'limb' && sun && o.expected_radius_px && Math.abs(sun.radius / o.expected_radius_px - 1) > 0.1
  const start = () => {
    if (mode === 'anchor') return setAnchorPick(!anchorPick)
    return run(() => api('POST', '/tracking/start', { mode, radius: mode === 'limb' && radius ? parseFloat(radius) : undefined }))
  }
  const mountTracking = !!status.mount?.tracking
  const calibrated = !!g?.calibration
  const guiding = g?.state === 'guiding'
  const calibrating = g?.state === 'calibrating'
  const ready = !!t && !t.lost && calibrated && mountTracking && g?.state === 'off'
  // a failed calibration stays visible where it happened, says what to do, and offers the retry
  const calFailed = isCalibrationFailure(status.error) && g?.state === 'off'
  const calWhy = guiding ? tx('tracktab.recalibrate_is_off_while_guiding') : calibrating ? null : !mountTracking ? tx('tracktab.calibrate_is_off_until_the') : null
  const offBy = g?.error_px != null ? Math.round(g.error_px) : null

  if (!t) {
    return (
      <>
        <Section title={tx('tracktab.what_should_it_follow')} error={err}>
          <Segmented label={tx('tracktab.tracking_target')} value={mode} options={MODES.map((m) => ({ id: m.id, label: m.label, off: offFor(m.id) }))} onChange={(m) => { setMode(m); setAnchorPick(false) }} />
          <p className="hint-text">{modeHelp(mode, profileOf(status))}</p>
          {mode === 'limb' && (
            <Disclosure title={tx('tracktab.disc_radius')} summary={radius ? tx('tracktab.radius_px', { radius }) : status.optics.expected_radius_px ? tx('tracktab.expected_radius_px_px_from', { expected_radius_px: status.optics.expected_radius_px.toFixed(0) }) : 'automatic'}>
              <div className="field">
                <label htmlFor="trk-radius">{tx('tracktab.radius_px_leave_blank_to')}</label>
                <input id="trk-radius" inputMode="decimal" value={radius} onChange={(e) => setRadius(e.target.value)} placeholder={status.optics.expected_radius_px ? tx('tracktab.expected_radius_px_from_the', { expected_radius_px: status.optics.expected_radius_px.toFixed(0) }) : tx('tracktab.set_the_optical_setup_or')} />
              </div>
            </Disclosure>
          )}
          {mismatch && <div className="warn">{tx('tracktab.measured_radius_radius_px_differs', { radius: sun!.radius.toFixed(0), expected_radius_px: o.expected_radius_px!.toFixed(0) })}</div>}
          <button type="button" className={`wide ${anchorPick ? '' : 'primary'}`} onClick={start}>
            {mode === 'anchor' ? (anchorPick ? tx('tracktab.cancel_picking') : tx('tracktab.pick_a_feature')) : tx('tracktab.start_tracking')}
          </button>
          {anchorPick && <p className="lead">{tx('tracktab.tap_a_sunspot_filament_or')}</p>}
        </Section>
      </>
    )
  }

  return (
    <>
      <Section error={err}>
        <ol className="steps">
          <Step done title={tx('tracktab.tracking')} bad={t.lost} state={t.lost ? tx('tracktab.target_lost_2') : 'following'}>
            <div className="hint-text">{t.mode} @ {t.x.toFixed(0)}, {t.y.toFixed(0)}{t.radius ? tx('tracktab.r_radius_px', { radius: t.radius.toFixed(0) }) : ''}</div>
          </Step>
          {!mountTracking && (
            <Step done={false} warn title={tx(sunLike ? 'tracktab.mount_solar_tracking' : 'tracktab.mount_tracking')} state="off" action={<button type="button" className="small primary" onClick={() => run(() => api('POST', '/mount/tracking', { enabled: true }))}>{tx(sunLike ? 'tracktab.turn_on_solar_tracking' : 'tracktab.turn_on_tracking')}</button>}>
              <div className="hint-text">{tx(sunLike ? 'tracktab.calibration_and_guiding_need_the' : 'tracktab.calibration_and_guiding_need_tracking')}</div>
            </Step>
          )}
          <Step
            done={calibrated && !calFailed}
            bad={calFailed}
            tour="calibrate"
            title={tx('tracktab.calibrate')}
            state={calibrating ? 'calibrating…' : calFailed ? 'failed' : calibrated ? 'done' : tx('tracktab.needed_once')}
            action={calibrating ? (
              <button type="button" className="small danger" onClick={() => run(() => api('POST', '/guiding/stop'))}>{tx('tracktab.stop_calibration')}</button>
            ) : (
              <button type="button" className={`small ${(!calibrated || calFailed) && mountTracking ? 'primary' : calibrated ? 'quiet' : ''}`} disabled={g?.state !== 'off' || !mountTracking} aria-describedby={calWhy ? 'why-cal' : undefined} onClick={() => run(() => api('POST', '/guiding/calibrate'))}>
                {calFailed ? tx('tracktab.retry') : calibrated ? tx('tracktab.recalibrate') : tx('tracktab.calibrate')}
              </button>
            )}
          >
            {calFailed && <div className="err" role="alert">{calibrationFailed()}</div>}
            {calibrating && <div className="hint-text" role="status">{tx('tracktab.the_mount_is_moving_each')}</div>}
            {calWhy && <div className="gate-why hint-text" id="why-cal">{calWhy}</div>}
            {g?.calibration_from && <div className="hint-text" role="note">{tx('tracktab.this_calibration_is_from_calibration', { calibration_from: serverTime(g.calibration_from) })}</div>}
            {!calibrated && g?.calibration_refused && <div className="hint-text" role="note">{tx('tracktab.calibrate_before_guiding_other_side', { calibration_refused: serverTime(g.calibration_refused) })}</div>}
            <div className="hint-text">{calibrated ? tx('tracktab.calibrated_mount_directions_ra_moves', { primary_dir: angle(g!.calibration!.primary_dir), secondary_dir: angle(g!.calibration!.secondary_dir) }) : tx('tracktab.teaches_skyctl_which_way_each')}</div>
            {calibrated && (() => {
              const q = calQuality(g!.calibration!)
              return (
                <div className={`hint-text cal-q ${q.tone}`} data-testid="cal-quality" data-tone={q.tone}>
                  <ToneIcon tone={q.tone} size={13} />
                  <span>{tx(`tracktab.cal_apart_${q.tone}`, { apart: q.apart.toFixed(1) })}</span>
                  <Term id="axes-apart"><></></Term>
                  {q.speedsUneven && q.ratio != null && <div className="cal-q-speeds" data-testid="cal-speeds">{tx('tracktab.cal_speeds_uneven', { ra: g!.calibration!.rate![0].toFixed(0), dec: g!.calibration!.rate![1].toFixed(0) })}</div>}
                </div>
              )
            })()}
          </Step>
          <Step tour="hold" done={guiding && hold.ok} warn={guiding && hold.warn} bad={guiding && hold.bad} title={tx('tracktab.hold_position')} state={guiding ? <><ToneIcon tone={hold.ok ? 'ok' : hold.bad ? 'bad' : 'warn'} size={12} /> {hold.ok ? tx('tracktab.holding') : hold.state === 'off_target' ? tx('tracktab.off_target') : hold.state === 'dead_reckoning' ? tx('tracktab.dead_reckoning') : hold.state === 'paused' ? tx('tracktab.paused') : tx('tracktab.target_lost')} · <b className="bignum">{g?.error_px?.toFixed(1) ?? '–'}</b> px</> : tx('tracktab.not_holding')}>
            {guiding && hold.state === 'off_target' && (
              <div className="err" role="alert">
                {tx('tracktab.off_target_by_offby_px', { offBy })}<div className="btnrow tight"><button type="button" className="small" onClick={() => run(async () => { await api('POST', '/guiding/stop'); await api('POST', '/guiding/calibrate') })}>{tx('tracktab.stop_guiding_and_recalibrate')}</button></div>
              </div>
            )}
            {guiding && g?.pulses_capturing != null && ((g.pulses_capturing + (g.pulses_between ?? 0) + (g.pulses_held ?? 0) + (g.pulses_forced ?? 0)) > 0 || g.correction_held) && (
              <div className="hint-text" role="status" data-testid="pulse-counts">
                {tx('tracktab.since_the_recording_started_pulses', { pulses_capturing: g.pulses_capturing })}{' '}{g.pulses_capturing === 1 ? 'pulse' : 'pulses'}{' '}{tx('tracktab.while_frames_were_captured_pulses', { pulses_between: g.pulses_between ?? 0 })}{g.pulses_held ? tx('tracktab.pulses_held_held_until_a', { pulses_held: g.pulses_held }) : ''}.
                {g.correction_held && tx('tracktab.a_correction_is_waiting_for')}
              </div>
            )}
            {guiding && !!g?.pulses_forced && <div className="err" role="status" data-testid="pulse-forced">{tx('tracktab.a_correction_was_sent_during', { pulses_forced: g.pulses_forced, last_forced: serverTime(g.last_forced ?? '') })}</div>}
            <Aggressiveness status={status} />
            {guiding ? (
              <button type="button" className="danger wide big" onClick={() => run(() => api('POST', '/guiding/stop'))}>{tx('tracktab.stop_guiding')}</button>
            ) : (
              <button type="button" className={`wide big ${ready ? 'primary' : ''}`} disabled={!ready} onClick={() => run(() => api('POST', '/guiding/start', { center: false }))}>{tx('tracktab.hold_position')}</button>
            )}
          </Step>
        </ol>
        {!guiding && !ready && <p className="hint-text">{tx(`tracktab.hold_needs_${sunLike ? 'solar' : 'plain'}${t.lost ? '_target' : ''}`, { tracking: tx(mountTracking ? 'tracktab.state_on' : 'tracktab.state_off'), calibration: calibrated ? tx('tracktab.state_done') : tx('tracktab.not_done_yet') })}</p>}
      </Section>
      <Disclosure title={tx('tracktab.centre_the_disc_instead')}>
        <p className="hint-text">{rich('tracktab.moves_the_disc_centre_to')}</p>
        <button type="button" className="wide" disabled={!ready} onClick={() => run(() => api('POST', '/guiding/start', { center: true }))}>{tx('tracktab.centre_and_hold')}</button>
      </Disclosure>
      <Disclosure tour="guiding-settings" title={tx('tracktab.guiding_settings')} summary={tx('tracktab.drift_only_not_seeing')}>
        <GuideSettings status={status} />
      </Disclosure>
      <Disclosure title={tx('tracktab.when_to_recalibrate')}>
        <p className="hint-text">{tx('tracktab.redo_it_after_rotating_the')}</p>
      </Disclosure>
      <div className="btnrow end">
        <button type="button" className="quiet" onClick={() => run(() => api('POST', '/tracking/stop'))}>{tx('tracktab.stop_tracking')}</button>
        <button type="button" className="primary" onClick={next}>{tx('tracktab.next_record')}</button>
      </div>
    </>
  )
}
