import { ReactNode } from 'react'
import { api, Status, CALIBRATION_FAILED, isCalibrationFailure } from '../api'
import { Disclosure, Empty, Section, Segmented, ToneIcon, useAction } from './ui'
import { useHold } from '../hold'
import { noun, profileOf, why } from '../profile'
import { useSetting } from '../settings'
import { GuideSettings } from './GuideSettings'
import { t as tx, rich } from '../i18n'

type Mode = 'limb' | 'anchor' | 'sun_disc' | 'planet'
const MODES: { id: Mode; label: string; help: string }[] = [
  { id: 'limb', label: 'Disc edge', help: 'Fits the visible edge (limb): works when only part of the disc is in frame, typical for H-alpha. Needs some limb in view.' },
  { id: 'anchor', label: 'Feature', help: 'Follow a sunspot, filament or plage. Use this when the field is entirely on the disc, with no limb in view.' },
  { id: 'sun_disc', label: 'Full disc', help: 'Centroid of the whole disc. Only when the whole disc is in frame.' },
  { id: 'planet', label: 'Planet centroid', help: 'Follows the brightest small disc on a dark sky. Put the planet in the frame with the slew pad, then start.' },
]

/** The mode help in the words of the profile: the texts are written for the Sun. */
function modeHelp(t: string, p: ReturnType<typeof profileOf>): string {
  if (p === 'moon') return t.replace(tx('tracktab.visible_solar_edge_limb'), tx('tracktab.bright_edge_of_the_moon')).replace(tx('tracktab.a_sunspot_filament_or_plage'), tx('tracktab.a_crater_or_the_edge')).replace(tx('tracktab.typical_for_h_alpha'), '')
  if (p === 'planet') return t.replace(tx('tracktab.a_sunspot_filament_or_plage'), tx('tracktab.a_bright_spot_on_the'))
  if (p === 'other') return t.replace(tx('tracktab.visible_solar_edge_limb'), tx('tracktab.visible_edge')).replace(tx('tracktab.a_sunspot_filament_or_plage'), tx('tracktab.a_feature'))
  return t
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
          <p className="hint-text">{modeHelp(MODES.find((m) => m.id === mode)?.help ?? '', profileOf(status))}</p>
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
            <Step done={false} warn title={tx('tracktab.mount_solar_tracking')} state="off" action={<button type="button" className="small primary" onClick={() => run(() => api('POST', '/mount/tracking', { enabled: true }))}>{tx('tracktab.turn_on_solar_tracking')}</button>}>
              <div className="hint-text">{tx('tracktab.calibration_and_guiding_need_the')}</div>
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
            {calFailed && <div className="err" role="alert">{CALIBRATION_FAILED}</div>}
            {calibrating && <div className="hint-text" role="status">{tx('tracktab.the_mount_is_moving_each')}</div>}
            {calWhy && <div className="gate-why hint-text" id="why-cal">{calWhy}</div>}
            {g?.calibration_from && <div className="hint-text" role="note">{tx('tracktab.this_calibration_is_from_calibration', { calibration_from: g.calibration_from })}</div>}
            <div className="hint-text">{calibrated ? tx('tracktab.calibrated_mount_directions_ra_moves', { primary_dir: angle(g!.calibration!.primary_dir), secondary_dir: angle(g!.calibration!.secondary_dir) }) : tx('tracktab.teaches_rustflare_which_way_each')}</div>
          </Step>
          <Step tour="hold" done={guiding && hold.ok} warn={guiding && hold.warn} bad={guiding && hold.bad} title={tx('tracktab.hold_position')} state={guiding ? <><ToneIcon tone={hold.ok ? 'ok' : hold.bad ? 'bad' : 'warn'} size={12} /> {hold.ok ? tx('tracktab.holding') : hold.state === 'off_target' ? tx('tracktab.off_target') : hold.state === 'dead_reckoning' ? tx('tracktab.dead_reckoning') : hold.state === 'paused' ? tx('tracktab.paused') : tx('tracktab.target_lost')} · <b className="bignum">{g?.error_px?.toFixed(1) ?? '–'}</b> px</> : tx('tracktab.not_holding')}>
            {guiding && hold.state === 'off_target' && (
              <div className="err" role="alert">
                {tx('tracktab.off_target_by_offby_px', { offBy })}<div className="btnrow tight"><button type="button" className="small" onClick={() => run(async () => { await api('POST', '/guiding/stop'); await api('POST', '/guiding/calibrate') })}>{tx('tracktab.stop_guiding_and_recalibrate')}</button></div>
              </div>
            )}
            {guiding && g?.pulses_capturing != null && ((g.pulses_capturing + (g.pulses_between ?? 0) + (g.pulses_held ?? 0) + (g.pulses_forced ?? 0)) > 0 || g.correction_held) && (
              <div className="hint-text" role="status" data-testid="pulse-counts">
                {tx('tracktab.since_the_recording_started_pulses', { pulses_capturing: g.pulses_capturing })}{' '}{g.pulses_capturing === 1 ? 'pulse' : 'pulses'} {' '}{tx('tracktab.while_frames_were_captured_pulses', { pulses_between: g.pulses_between ?? 0 })}{g.pulses_held ? tx('tracktab.pulses_held_held_until_a', { pulses_held: g.pulses_held }) : ''}.
                {g.correction_held && tx('tracktab.a_correction_is_waiting_for')}
              </div>
            )}
            {guiding && !!g?.pulses_forced && <div className="err" role="status" data-testid="pulse-forced">{tx('tracktab.a_correction_was_sent_during', { pulses_forced: g.pulses_forced, last_forced: g.last_forced })}</div>}
            {guiding ? (
              <button type="button" className="danger wide big" onClick={() => run(() => api('POST', '/guiding/stop'))}>{tx('tracktab.stop_guiding')}</button>
            ) : (
              <button type="button" className={`wide big ${ready ? 'primary' : ''}`} disabled={!ready} onClick={() => run(() => api('POST', '/guiding/start', { center: false }))}>{tx('tracktab.hold_position')}</button>
            )}
          </Step>
        </ol>
        {!guiding && !ready && <p className="hint-text">{tx('tracktab.hold_position_needs_mount_solar')}{mountTracking ? 'on' : 'off'}{tx('tracktab.and_a_calibration')}{calibrated ? 'done' : tx('tracktab.not_done_yet')}){t.lost ? tx('tracktab.and_a_target_in_view') : ''}{tx('tracktab.until_then_centre_by_hand')}</p>}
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
