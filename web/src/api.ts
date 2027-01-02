import type { PhoneBlockedInfo } from './platform'
import { useEffect, useState } from 'react'
import { Params, t, tr } from './i18n'
import { journalClosed, journalMessage, journalOpened } from './journal'
import { requestSignIn, setBoxLocked } from './access/auth'
import { managed, peerSocketUrl } from './fleet/managed'

export interface Control { id: string; label: string; min: number; max: number; step: number; value: number; unit: string | null; log: boolean }
/** A warm-up the person started (ADR 0099): the target rises 1 degree at a time, then the cooler is switched off. */
export interface Warmup { started_unix_ms: number; from_c: number; target_c: number; end_estimate_c: number; minutes: number; then: 'stay' | 'disconnect' | 'shutdown'; by: 'person' | 'plan' | 'shutdown'; remaining_s: number }
/** How the last warm-up ended: `done`, `cancelled` or `stopped`. */
export interface WarmupEnd { ended_by: 'done' | 'cancelled' | 'stopped'; temp_c: number | null; target_c: number | null; at_unix_ms: number; then: string }
export interface Cooler { available: boolean; on: boolean; target_c: number | null; target_min_c: number | null; target_max_c: number | null; power_pct: number | null; temp_c: number | null; fan: boolean | null; heater: boolean | null; warmup?: Warmup | null; warmup_last?: WarmupEnd | null; /** the length chosen last for this camera */ warmup_minutes?: number | null }
export interface Choice { id: string; label: string; options: string[]; value: number }
export interface CameraStatus { driver: string; id: string; name: string; controls: Control[]; choices?: Choice[]; temperature_c: number | null; cooler?: Cooler; width: number; height: number; bits: number; binning?: number; binning_modes?: number[]; frames?: number; manual_exposure?: boolean; exposing?: boolean; picture_ready?: boolean; bayer?: string | null; /** Deep sky: gain or offset was last set under another profile */ gain_unchecked?: boolean; fps: number; mean: number; saturated: number; peak?: number; histogram: number[]; histogram_rgb?: number[][]; saturated_rgb?: number[]; usb?: { speed_mbps: number; slow: boolean }; /** with the camera thread only: the camera has not answered for this many seconds (stuck inside its driver); absent while it answers */ stalled_s?: number }
export interface Tracking { mode: string; x: number; y: number; radius: number | null; lost: boolean }
export interface Calibration { primary_dir: { x: number; y: number }; secondary_dir: { x: number; y: number }; /** image pixels a second at 1x guide rate, per axis */ rate?: number[] }
export interface GuideCameraStatus { connected: boolean; driver: string; id: string; name: string; exposure_s: number; gain: number | null; binning: number; binning_modes: number[]; focal_mm: number | null; /** off-axis guider: `focal_mm` is the setup's */ focal_from_setup?: boolean; pixel_um: number | null; scale_arcsec_px: number | null; width: number | null; height: number | null; loop_running: boolean; frames: number; last_frame_unix: number | null; stars: number | null; stalled_s: number | null; /** the camera reports a region of interest, so boxes can be read */ roi_supported?: boolean; /** while only a box around the star is read: the box and the whole frame it lies in (frame pixels), and the age of the last whole frame */ subframe?: { x: number; y: number; width: number; height: number; full_width: number; full_height: number; full_age_s: number | null } | null; /** boxes are on and the whole frame is read: why */ whole_frame_because?: 'start' | 'lost' | 'picture' | 'lock_moved' | null }
/** The star guider (ADR 0083), present while a guide camera is open or it runs. */
export interface StarGuideStatus {
  state: 'idle' | 'calibrating' | 'selecting' | 'guiding' | 'lost' | 'waiting_camera'
  source: string; stars: number; tracked: number; lost: boolean; unguided: boolean
  error_px: number | null; rms_px: number | null; rms_ra_px: number | null; rms_dec_px: number | null; rms_arcsec: number | null
  frames: number; measured: number; pulses: number; lock: [number, number] | null; marks: [number, number][]; calibrated: boolean
  calibration?: { at_unix: number | null; side: 'east' | 'west' | null; restored: boolean; turned_over: boolean; ra_angle_deg: number; dec_angle_deg: number; ra_rate_px_s: number; dec_rate_px_s: number; dec_deg: number; ra_steps?: number | null; dec_steps?: number | null; /** PHD2's advice about it: guiding works, this is advice (stage 3) */ alert?: { code: 'steps' | 'square' | 'ratio' | 'changed' | 'high'; params: Record<string, string>; details: string } | null } | null
  calibrating?: { leg: string | null; steps: number } | null
  dither?: { count: number; not_settled: number; settling: boolean; at_ra_arcsec: number | null; at_dec_arcsec: number | null; mode?: 'walk' | 'random' | 'spiral'; arcsec?: number | null } | null
  /** The Dec guide mode and backlash compensation, as chosen and as applied. */
  dec?: { mode: DecModeWord; effective_mode: DecModeWord; backlash_ms: number; backlash_set_ms: number; backlash_adjust: boolean; backlash_measured_ms: number | null; drifting_against: boolean }
  /** The Guiding Assistant while it runs: corrections are off. */
  assistant?: { phase: 'measuring' | 'backlash'; elapsed_s: number; seconds: number; backlash: boolean } | null
}
export type DecModeWord = 'both' | 'north_only' | 'south_only' | 'off'
export type GuideAlgoWord = 'hysteresis' | 'resist_switch' | 'low_pass' | 'low_pass_2' | 'z_filter'
export interface GuideAxisDoc { algorithm: GuideAlgoWord; hysteresis: number; aggression: number; slope_weight: number; aggressiveness: number; exp_factor: number; fast_switch: boolean }
export interface GuideSettingsDoc { v: 2; dec_mode: DecModeWord; backlash_ms: number; backlash_adjust: boolean; min_move_px: { ra: number; dec: number }; min_move_auto: { ra: boolean; dec: boolean }; min_move_smart_px: number; scale_arcsec_px: number | null; ra: GuideAxisDoc; dec: GuideAxisDoc; max_ra_ms: number; max_dec_ms: number; max_move_px: number; subframes: boolean; effective_dec_mode: DecModeWord; backlash_in_use_ms: number; measured_backlash_ms: number | null; link_cap_ms: number; can_save: boolean }
export interface AssistNumbers { frames: number; seconds: number; seeing_arcsec: number; hf_ra_arcsec: number; hf_dec_arcsec: number; ra_drift_arcsec_min: number; dec_drift_arcsec_min: number; dec_pull: 'north' | 'south'; ra_peak_arcsec: number; ra_rate_arcsec_s: number; polar_arcmin: number | null; dec_deg: number }
export interface AssistTracePoint { leg: 'start' | 'clear' | 'north' | 'south' | 'return'; dec_arcsec: number }
export interface AssistResult extends AssistNumbers {
  at_unix: number; scale_arcsec_px: number
  backlash: { ms: number; at_least: boolean; arcsec: number } | null
  backlash_note: 'not_asked' | 'stopped' | 'no_motion' | 'south_weak' | 'star_lost' | null
  trace: AssistTracePoint[]; dots: [number, number][]
  /** `min_move_auto` is absent in a result saved before the minimum move had an Auto state. */
  recommended: { min_move_px: { ra: number; dec: number }; min_move_auto?: { ra: boolean; dec: boolean }; dec_mode: DecModeWord; backlash_ms: number }
}
export interface AssistDoc {
  state: 'idle' | 'measuring' | 'backlash' | 'done' | 'failed'
  reason: string | null
  live: { elapsed_s: number; seconds: number; backlash: boolean; samples: [number, number, number][]; numbers: AssistNumbers | null; leg?: AssistTracePoint['leg']; step?: number; steps?: number; trace?: AssistTracePoint[] } | null
  results: AssistResult[]
}
export interface Optics { focal_length_mm: number | null; focal_multiplier: number; effective_focal_mm: number | null; pixel_size_override_um: number | null; pixel_size_um: number | null; pixel_size_source: 'camera' | 'manual' | null; binning: number; scale_arcsec_per_px: number | null; solar_radius_arcsec: number; expected_radius_px: number | null
  /** Measured from the limb; all null/absent until a partial or whole disc has been measured. */
  /** Apparent radius of what the profile images, arcseconds (the Sun's, the Moon's, a planet's globe). */
  target_radius_arcsec?: number | null
  measured_radius_px?: number | null; suggested_effective_focal_mm?: number | null; suggested_multiplier?: number | null; measured_source?: 'stars' | 'disc' | null; measured_scale_arcsec_px?: number | null
  /** The named optical setup in use, and whether the optics or the profile were changed after it was saved. */
  setup?: { active: string | null; modified: boolean } }
export interface StorageInfo { path: string; label: string; mount_point: string | null; fstype: string | null; total: number | null; free: number | null; max_file_bytes: number | null; available: boolean; problem: string | null; internal?: boolean; sd_card?: boolean; fixed?: boolean; folder_used?: number | null; reserve_bytes?: number; link_mbps?: number | null }
export interface SunLocation { pos: { x: number; y: number }; radius: number; partial: boolean; radius_from_optics?: boolean | null; fit_rms?: number | null }
/** A site and a clock: the mount's own or the Pi's. Null fields are unknown (the mount does not say, or no site is saved). */
export interface ClockPlace { latitude_deg: number | null; longitude_east_deg: number | null; unix_secs: number | null; utc_offset_minutes: number | null }
/** What the mount holds as its site and clock against the Pi's (null: this mount cannot report them, or nothing was read yet). */
export interface MountSiteTime {
  read_at_unix: number; mount: ClockPlace; pi: ClockPlace
  /** Mount clock minus the Pi's, seconds. */
  time_diff_s: number | null; place_diff_deg: number | null
  time_ok: boolean | null; place_ok: boolean | null; ok: boolean; why: string
}
export interface CollimCircle { x: number; y: number; r: number }
export interface CollimLetter { id: string; vector: [number, number] | null; mag_pct: number; dir: string[]; learned: boolean; predicted: boolean; turns: number }
export interface Collimation {
  flow: 'measure' | 'teach' | 'live' | 'measure_only' | 'check' | 'done'
  phase: 'finding' | 'defocus' | 'measuring' | 'teaching' | 'live' | 'off_axis' | 'side_check' | 'done' | 'measure_only'
  telescope: string; setup: string | null; adjusts: 'primary' | 'secondary' | 'none'; has_screws: boolean
  windows: number; frames: number
  warn: 'no_star' | 'no_shadow' | 'clipped' | 'soft' | 'defocus_more' | 'defocus_less' | 'ring_size' | null
  ring: { disc: CollimCircle; shadow: CollimCircle; disc_px: number; shadow_px: number; size: 'small' | 'good' | 'large'; band: [number, number]; softness: number; clipped: boolean } | null
  disc_px: number | null
  star: { x: number; y: number; off_px: number; limit_px: number; on_axis: boolean } | null
  offset: { pct: number; dx_pct: number; dy_pct: number; greyed: boolean } | null
  noise_pct: number; goal_pct: number; collimated: boolean
  teach: { step: number; of: number; kind: 'mark' | 'turn' | 'learned'; screw: string | null; quarters: number; watching: boolean; moved_pct: number; small: boolean; before: [number, number] | null; trail: [number, number][] } | null
  learning: { letters: CollimLetter[]; confidence: 'none' | 'learned' | 'good' | 'unsure' | 'teach_again'; reused: boolean; learned_unix: number | null }
  next: { screw: string; quarters: number; clockwise: boolean; tighten: boolean; from_pct: number; expect_pct: number } | null
  last_turn: { screw: string; quarters: number; before_pct: number; after_pct: number; expected_pct: number; verdict: 'as_learned' | 'missed' | 'first_use'; worse: boolean } | null
  history: { pct: number; worse: boolean }[]
  turns: number
  before: { name: string; pct: number; at_unix: number } | null
  after: { name: string; pct: number; at_unix: number } | null
  ring_seq: number; window_px: number; started_unix: number
  /** A Newtonian is taught and corrected on one side of focus and judged on the average of both sides. */
  two_side: boolean
  ref_disc_px: number | null
  side_check: { stage: 'other_side' | 'back' | 'done'; first: [number, number]; second: [number, number] | null; avg_pct: number | null; goal_pct: number } | null
  notice: { key: 'flipped' | 'teach_again' | 'rotated' | 'collimated'; screw: string | null; n: number } | null
}
export interface Startup { enabled: boolean; camera: string | null; mount: string | null; retrying: boolean }
export interface Autofocus { state: 'running' | 'done' | 'failed' | 'stopped' | 'kept'; message: string; message_key?: string; message_params?: Record<string, string>; step: number; of: number; points: [number, number, number][]; best: number | null; start: number; /** `find`, `refocus` or `sweep` */ mode?: string; /** the pass it is in, of how many (a Find focus has two: wide, fine) */ pass?: number; passes?: number; /** where in `points` the pass in progress (or the last one) began */ pass_from?: number; score_before?: number; score_after?: number; after_flip?: boolean }
/** The last focus found with the active optical setup. */
export interface FocusFound { at_unix: number; position: number; score: number; width?: number | null; mode: string }
export interface FocusRefocus { enabled: boolean; trigger: 'interval' | 'softer'; interval_min: number; softer_pct: number; state: 'off' | 'idle' | 'waiting' | 'held' | 'running' | 'stopped'; next_unix?: number; hold?: string; softer_now_pct?: number; failures: number; last?: { at_unix: number; outcome: 'moved' | 'kept' | 'held' | 'failed' | 'stopped'; from: number; to: number } }
export interface FocusRanges { find: number; find_set: boolean; refocus: number; refocus_set: boolean; refocus_learned: boolean; star_span?: number | null }

/** The search round the aim after a flip (while `flip.phase` is "searching"): the whole grid, the look the mount is at, and the numbers that make the grid. */
export interface FlipSearch { look: number; of: number; step_deg: number; radius_deg: number; radius_deg_now: number | null; offsets: [number, number][] }
export interface FlipStatus { can_pause_search?: boolean; phase: string; elapsed_s: number; detail: string; auto?: boolean; guiding_was_on?: boolean; search?: FlipSearch | null; /** where the target is to be framed, and how far it is now (null while out of view) */ target_px?: [number, number] | null; error_px?: number | null; /** the flip waits for the target without moving the mount: why and until when */ waiting?: { reason: 'target_out_of_view' | 'cloud'; deadline_unix: number } | null }
/** The meridian flip of a night target as the plan reports it: its stages, in order, for the timeline. */
export interface NightFlip { phase: 'armed' | 'not_armed' | 'running' | 'done' | 'failed'; stages: { at_unix: number; stage: string; message: string; message_key?: string; message_params?: Record<string, string> }[] }
/** The dither so far: nudges made and skipped, where the mount was moved to from where the plan began (arcseconds of sky). */
export interface NightDither { count: number; skipped: number; offset_ra_arcsec: number; offset_dec_arcsec: number; message: string; message_key?: string; message_params?: Record<string, string> }
/** `GET /api/focus/star-size`: the size of the stars in the latest picture. No numbers when no star could be trusted. */
export type StarSize =
  | { measured: true; stars: number; clipped: number; hfr_px: number; fwhm_px: number; hfr_arcsec?: number; fwhm_arcsec?: number; picture_seq: number }
  | { measured: false; stars: 0; clipped: number; reason: 'no_stars' | 'all_clipped'; message: string; message_key: string; picture_seq: number }

export interface PlanRunStatus {
  run_id: string | null; plan_id: string; plan_name: string
  state: 'starting' | 'cooling' | 'waiting' | 'slewing' | 'centring' | 'rotating' | 'focusing' | 'guiding' | 'imaging' | 'holding' | 'flipping' | 'paused' | 'skipped' | 'finishing' | 'done' | 'ended' | 'stopped' | 'failed'
  /** what the person asked and the box has not done yet (after the frame in progress) */
  pending?: 'pause' | 'skip' | 'end' | null
  target_index: number; targets_total: number; target_id: string | null; target_name: string | null
  /** the panel in hand of a mosaic target (ADR 0092) */
  panel?: { id: string; label: string; n: number; of: number; round?: number; rounds?: number }
  waiting_for?: 'dark' | 'start_time' | 'target_up' | 'moon' | 'retry' | 'plan_start' | 'resume'; waiting_until_unix?: number
  /** the plan's revision now, and the `base_revision` of the next edit of the run */
  revision?: number
  /** ids of the targets an edit cannot touch: the one in hand and every one with a node or a frame in the journal (sorted) */
  locked_targets?: string[]
  /** present while the newest edit is not undone and the plan is still at it: the revision Undo answers to */
  undo_revision?: number
  message: string; message_key?: string; message_params?: Record<string, string>; started_unix: number; ended_unix: number | null
  /** the box saw something go wrong: its code and how long it has lasted (absent when nothing is wrong) */
  unsafe?: { reason: 'engine_stalled' | 'mount_fault' | 'camera_stalled'; seconds?: number }
  /** the frames are taken with no guiding: the guide stars are lost or the guide camera dropped, since when (the box's clock) */
  unguided?: { reason: 'lost' | 'waiting_camera' | 'off'; since_unix: number; seconds: number }
  /** the last frames of a step show (almost) no stars (cloud, dew, a cap on, a lost target): said, never acted on; absent when the stars are back. `message` is the box's sentence in its key */
  hfr_rise?: { frames: number; hfr_px: number; best_px: number; rise_pct: number; message: string; message_key: string; message_params: Record<string, string> }
  no_stars?: { frames: number; earlier_stars: number; message: string; message_key: string; message_params: Record<string, string> }
  /** the run holds still: for what (`start_time`, `target_up`, `dark`, or a paused recording's reason) and until when, when known */
  paused_until?: { reason: string; until_unix?: number }
  /** frames the journal holds per step and filter (`node` is the step's id; the rounds are added together), while the run goes */
  frames?: { node: string; filter: string; done: number }[]
}

/** What the box found after a restart that cut a run (`status.run_recovery`, persistent-run.md). Words (`reason`, `will_move`, `waiting_for`, `cause`) are the server's codes: the page says them in its own language. */
export interface RunRecoveryCheck { name: string; state: 'passed' | 'failed' | 'waiting' | 'not_applicable'; reason?: string }
export interface RunRecovery {
  run_id: string; phase: 'checking' | 'waiting_for_resume' | 'waiting_for' | 'no_executor'; cause: string; gap_s: number | null
  headline: string; headline_key: string; headline_params: Record<string, string>
  cause_key?: string; will_move_keys?: string[]; waiting_for_keys?: string[]
  checks: RunRecoveryCheck[]; will_move: string[]; waiting_for: string[]
  cooler?: { target_c: number; temp_c: number | null }
  /** "Go back to the plan": when the box goes back by itself unless a person says Wait (seconds of the box's clock). */
  grace_until_unix?: number
}

/** A message the server keyed (ADR 0053): the page translates it by `key` and falls back to `text`. */
export interface KeyedNote { key: string; params?: Params; text: string }
/** The error of the mount's polar axis against the TRUE pole: `move_*` is the move to make (positive raises the axis and moves it east). */
export interface PolarErr { axis_alt_deg: number; axis_az_deg: number; total_arcmin: number; move_alt_arcmin: number; move_az_arcmin: number }
/** One saved alignment result (`GET /api/polar/saved`, newest first; the time is UTC, no site coordinates). */
export interface PolarSavedResult { at_unix: number; at_utc: string; alt_arcmin: number; az_arcmin: number; total_arcmin: number; previous_total_arcmin: number | null; kind: 'measured' | 'live' }
export interface PolarSaved { setup: string | null; settings: { direction: 'west' | 'east'; step_deg: number } | null; last: PolarSavedResult | null; results: PolarSavedResult[] }
export type PolarState = 'checking' | 'solving' | 'turning' | 'waiting_for_hand' | 'measuring' | 'adjusting' | 'returning' | 'done' | 'stopped' | 'failed'
/** `status.polar` (docs/reference/api.md): the run's state, the pictures, the turn, the live value and the cross-hair, in numbers and keys. */
export interface PolarRunStatus {
  state: PolarState; mode: 'box' | 'hand'; n: number | null; point: number | null; try: number | null; points_total: number
  settings: { direction: 'west' | 'east'; step_deg: number; counterweight_down: boolean }
  points: { n: number; solved: boolean; stars: number | null; solve_s: number | null; exposure_s: number | null; mid_unix: number; try: number; rotation_deg: number | null }[]
  turn: { direction: 'west' | 'east'; planned_deg: number; turned_deg: number; speed_x: number; limit_s: number; stopping: boolean } | null
  turned_deg: number
  measurement: { error: PolarErr; fit_rms_arcmin: number; circle_radius_deg: number; turn_deg: number; points: number } | null
  live: { error: PolarErr; bullseye: { x_arcmin: number; y_arcmin: number; total_arcmin: number; ring_arcmin: number }; words: { alt: 'raise' | 'lower'; az: 'east' | 'west' }; at_unix: number; frame_mid_unix: number; pending_jump: boolean; skipped: number; updates: 'on' | 'paused' | 'idle_stopped' } | null
  overlay: { frame_seq: number; exposure_n: number; width: number; height: number; star_px: [number, number] | null; target_px: [number, number] | null; inside: boolean; distance_arcmin: number | null; angle_deg: number | null; paused: KeyedNote | null } | null
  previous_total_arcmin: number | null; started_unix: number; reason: KeyedNote | null
}

/** What the library matched for one lane's last stack; `problem` says why the stack is made without it (null: applied, skipped, or nothing expected). */
export interface LanePick { match: string; differs: string[]; exposure_us: number | null; problem: 'differs' | 'missing' | 'pin_not_fitting' | 'pin_missing' | null }
export interface LaneCalibration { lane: string | null; exposure_us: number | null; gain: number | null; dark: LanePick; flat: LanePick }

/** A dual-mode hotspot that is off for now and comes back by itself (the network is on a channel it cannot use, say). */
export interface HotspotWaiting { reason: 'channel' | 'failed' | 'client' | 'restore'; channel: number | null }

export type PowerRole = 'mount' | 'camera' | 'dew_heater' | 'other' | 'none'
export type PowerLock = 'recording' | 'slewing' | 'guiding' | 'flip' | 'run'
export interface PowerPort { id: string; number: number; name: string | null; role: PowerRole; on: boolean; duty: number; level: number; can_dim: boolean; available: boolean; boot_on: boolean; boot_duty: number; locked: PowerLock | null }
export interface PowerOutputs { ports: PowerPort[]; boot_known: boolean }

export interface Status {
  /** The box's switched 12 V outputs (ADR 0095); absent on a computer whose box declares none. */
  power_outputs?: PowerOutputs
  /** What the stacks of the running (or last) recording got from the library, per lane. */
  calibration?: { lanes: LaneCalibration[] }
  /** The computer offers the Deep sky mode (Beta): always true since 2026-12-31, kept so that an older page still reads it. */
  deepsky?: boolean
  /** the fleet is there (always, ADR 0093; older boxes only with a flag): several boxes on one page */
  fleet?: boolean
  /** another box's page started or resumed the running night (ADR 0093, Manage) */
  remote_run?: { origin: string; action: 'start' | 'resume'; at_unix: number }
  /** The software version (a local build adds its commit): shown in the corner of the status bar. */
  version?: string
  /** The search for a target by hand (issue #1333): absent before the first one. */
  hand_search?: { state: 'searching' | 'found' | 'not_found' | 'stopped' | 'failed'; look: number; looks: number; east_arcmin: number; north_arcmin: number } | null
  site?: { latitude: number; longitude: number; /** World Magnetic Model, degrees, magnetic north east of true north positive; null outside the model's years */ magnetic_declination_deg?: number | null } | null
  /** The targets a Sync would refuse now (the mount tracked across the meridian since it was positioned); absent when none. */
  sync_crossed?: { target: string; then_h: number; now_h: number }[]
  sky_targets?: { id: string; name: string; altitude_deg: number; azimuth_deg: number; ra_hours: number; dec_deg: number }[]
  /** In an eclipse: the Moon's disc against the Sun's, in picture pixels (`predicted`: carried on from earlier frames, as in totality). */
  /** What we believe about an eclipse and why: the ephemeris (when the site is set) and the picture. */
  eclipse?: { state: 'possible' | 'partial' | 'annular' | 'carried'; separation_deg: number | null; expected_obscuration: number | null; measured_obscuration: number | null; carried_s: number | null; warning: string | null } | null
  /** Eclipse mode and the automatic eclipse trace. */
  /** A rehearsal of an eclipse on the simulated camera, while one runs. */
  rehearsal?: { mode: 'total' | 'annular' | 'partial'; phase: string; progress: number; wall_elapsed_s: number; wall_total_s: number; speed: number; totality_s: number | null; depth_pct: number | null } | null
  /** Powering the Pi off when a recording finishes by itself: armed, waiting for the mount or the stacking, or counting down. */
  power_off?: { phase: 'armed' | 'waiting_mount' | 'waiting_stacker' | 'countdown'; seconds_left: number | null; message: string } | null
  power_off_available?: boolean
  /** What the computer runs on: the battery, a Raspberry Pi's supply, whether it can sleep, and what SkyCtl does about it. */
  power?: {
    is_pi: boolean
    pi: { input_v: number | null; usb_max_current: boolean | null; undervoltage_now: boolean; undervoltage_since_boot: boolean; throttled_now: boolean; throttled_since_boot: boolean; freq_capped_now: boolean; soft_temp_limit_now: boolean } | null
    battery: { percent: number; charging: boolean; on_ac: boolean; minutes_left: number | null } | null
    can_sleep: boolean
    has_lid: boolean
    settings: { keep_awake: 'recording' | 'always' | 'never'; low_battery_stop: boolean; low_battery_percent: number; low_battery_poweroff: boolean; undervoltage_stop_s: number }
    awake_held: boolean
    awake_error: string | null
    undervoltage_events: number
    lowest_input_v: number | null
    low_battery_action: 'stopped' | 'poweroff' | null
  }
  /** Switch the camera's cooler off when a recording finishes by itself. */
  cooler_off_when_done?: boolean
  /** The person disconnected a camera whose cooler was on and left it so: a warning stays until a camera opens. */
  camera_closed_cooler_on?: { at_unix_ms: number; temp_c: number | null; driver: string } | null
  eclipse_settings?: { mode: 'auto' | 'off' | 'force'; trace: boolean; trace_running: boolean; keyframes: number }
  occluder?: { x: number; y: number; r: number; predicted: boolean } | null
  sky_sun?: { altitude_deg: number; azimuth_deg: number; ra_hours: number; dec_deg: number; hour_angle_h: number; minutes_to_meridian: number } | null
  /** What the profile images (null for Other, and for Planet until a planet was gone to). */
  target?: { id: string; name: string } | null
  /** The body the meridian flip follows, with its own meridian timing and the tracking rate restored after the turn. */
  flip_target?: { id: string; name: string; ra_hours: number; dec_deg: number; hour_angle_h: number; minutes_to_meridian: number; rate: 'solar' | 'lunar' | 'sidereal' } | null
  clock?: { ntp_synchronized: boolean | null }
  goto?: { target: string; phase: string; ra_hours: number; dec_deg: number; from_ra_hours: number | null; from_dec_deg: number | null; distance_deg: number | null; attempt: number; name?: string } | null
  /** Plate solving: the program and index files (what is installed, the user's longest focal length and storage limit, the background download). */
  solver?: {
    program: boolean
    settings: { max_focal_length_mm: number; max_storage_gb: number; sensor_height_mm: number }
    plan: { field_arcmin: number; series: number[]; bytes: number; recommended_series: number[]; recommended_bytes: number; limited: boolean }
    installed: { series: number; files: number; of: number; bytes: number }[]
    field_arcmin: number | null
    ready: boolean
    reason: string | null
    download: { running: boolean; paused: boolean; file: string | null; files_done: number; files_total: number; bytes_done: number; bytes_total: number; error: string | null; finished: boolean }
    dir: string
  }
  /** The polar alignment run on the box (absent while there is none): the page draws it and sends the person's taps, nothing else is kept in the browser. */
  polar?: PolarRunStatus | null
  /** The last plate solve: where the picture points and how far the mount is from that. */
  solve?: { phase: 'solving' | 'solved' | 'failed' | 'cancelled'; message: string; message_key?: string; message_params?: Params; at_unix: number; seconds: number | null; limit_seconds?: number | null; stars: number | null; ra_hours: number | null; dec_deg: number | null; ra_j2000_hours: number | null; dec_j2000_deg: number | null; offset_arcmin: number | null; rotation_deg: number | null; scale_arcsec_px: number | null; synced: boolean; simulated: boolean } | null
  flip?: FlipStatus | null
  /** The flip asks the person what to do after a framing that was not reached (pixels off, across and down, and the seconds left before it goes on by itself). */
  /** The flip stopped and waits for the person (ADR 0079): why, since when, the tracking deadline before the turn-over, and the answers PUT /api/mount/flip/answer takes. */
  flip_help?: { reason: 'search_failed' | 'paused_by_user' | 'not_turned_over' | 'link_lost' | 'cloud_wait'; since_unix: number; deadline_unix: number | null; actions: string[]; recording_paused: boolean } | null
  flip_abortable?: boolean
  flip_ask?: { px: number; dx: number; dy: number; tolerance_px: number; remaining_s: number; deadline_unix?: number; allowed?: string[] } | null
  sun_held?: boolean
  auto_flip?: { enabled: boolean; record_min: number; flip_min: number; stage: 'off' | 'waiting' | 'recorded' | 'flipping' | 'done' | 'late'; message: string; resume_pending: boolean; /** which meridian the flip follows, and the minutes to each (the mount's own and the Sun's); absent from an older server */ clock?: 'mount' | 'sun'; mount_min?: number | null; sun_min?: number | null }
  /** Turning recordings (and optionally the live view) over after a flip that turned the mount over (issue #81). */
  /** Focusing after a meridian flip: the option (on by default), its sweep (steps either side), whether a focuser is connected and whether it runs now. */
  flip_autofocus?: { enabled: boolean; span: number; span_set?: boolean; focuser: boolean; running: boolean }
  flip_rotation?: { rotate_recordings: boolean; rotate_live: boolean; active: boolean; flip_unix: number | null; turned_over_from: string | null }
  last_flip?: unknown
  guide_params?: { window_s: number; deadband_px: number; gain: number; speed: number; fast_speed: number; fast_above_px: number; pause_while_recording?: boolean; real_pulses?: boolean }
  coronagraph?: { enabled: boolean; scale: number }
  /** The filter wheel, when one is open. Slots count from 0; the screen shows them from 1. */
  filter_wheel?: { driver: string; id: string; name: string; identity: string | null; slots: number; slot_choices: number[]; position: number | null; target: number | null; moving: boolean; stuck: boolean; filters: string[]; filter: string | null } | null
  /** The rotator (camera angle adjuster), when one is open. Angles are degrees: `angle_deg` is the rotator's own, `sky_pa_deg` adds the offset the owner synced. */
  rotator?: { driver: string; id: string; name: string; label: string | null; identity: string | null; firmware: string | null; angle_deg: number; sky_pa_deg: number; offset_deg: number; target_deg: number | null; moving: boolean; hand_control: boolean; stuck: boolean; min_deg: number; max_deg: number; reverse: boolean | null } | null
  flat_cover?: { driver: string; id: string; name: string; cap: 'closed' | 'open' | 'moving' | 'stuck' | 'unknown'; target_open: boolean | null; has_light: boolean; light_on: boolean; brightness: number | null; brightness_max: number } | null
  /** The focuser, when one is open. */
  focuser?: { driver: string; id: string; name: string; firmware: string | null; position: number; target: number | null; moving: boolean; hand_control: boolean; temperature_c: number | null; max_step: number; hardware_max_step: number; backlash: number; reverse: boolean; beep: boolean; setup: string | null; setup_position: number | null; autofocus: Autofocus | null; ranges?: FocusRanges; found?: FocusFound; undo_to?: number; refocus?: FocusRefocus } | null
  /** The guide camera (ADR 0083), a second camera that only guides; absent while none is open. */
  guide_camera?: GuideCameraStatus
  /** The star guider; absent while no guide camera is open and it is off. */
  guide?: StarGuideStatus | null
  focus?: { enabled: boolean; live: number | null; lucky: number | null; lucky_err: number | null; best: number | null; best_err: number | null; best_age_s: number | null; history: [number, number, number][]; note: string | null }
  colour?: { mode: string; r: number; b: number; applied: [number, number, number] }
  session_log?: { lost_frames: boolean; lost_saved: number; enabled: boolean; lines: number; frames: number; bytes: number; file: string | null }
  roi?: { x: number; y: number; width: number; height: number; sensor_width: number; sensor_height: number; limits: { step_x: number; step_y: number; step_w: number; step_h: number; min_w: number; min_h: number } } | null
  darks?: { available: boolean; applied: boolean; name: string | null; exposure_us: number | null; gain: number | null; matches_camera: boolean; differs: string[]; /** the sensor temperature the master was taken at (C), absent when unknown */ temp_c?: number; load_error?: string | null; not_on_drive?: boolean }
  flats?: { applied: boolean; available: boolean; name: string | null; differs: string[]; flat_dark?: string | null; load_error?: string | null; not_on_drive?: boolean }
  startup: Startup
  optics: Optics
  camera: CameraStatus | null
  sun: SunLocation | null
  /** What is being imaged: sun_white, sun_ha, moon, planet or other (engine-owned, see profile.ts). */
  profile?: string
  /** What the mount itself reports (read back every ~2 s); everything but info and tracking may be null. */
  mount: { info: string; slew_speeds?: number[]; goto_speed?: { x: number; default: number; max: number; applies: boolean }; auto_sync_site_time?: boolean; can_search_home?: boolean; can_sync?: boolean; can_set_site_time?: boolean; no_guide_pulses?: boolean; rate_on_hand_control?: boolean; site_time_sent_unix?: number | null; tracking: boolean; rate?: 'solar' | 'lunar' | 'sidereal'; rate_record_unix?: number | null; rate_source?: 'read' | 'set' | 'record' | 'unknown'; flip_jump?: { dra_deg: number; ddec_deg: number; n: number; age_s: number } | null; pointing_offset?: { side: 'east' | 'west'; dra_deg: number; ddec_deg: number; age_s: number; derived: boolean; old: boolean } | null; pointing_prompt?: string | null; slewing?: boolean | null; at_home?: boolean | null; park?: 'unparked' | 'parking' | 'parked' | null; park_info?: { kind: 'mount' | 'box'; unavailable: 'alt_az' | null; position: { ha_hours: number; dec_deg: number } | null }; alt_az?: boolean | null; link?: 'usb' | 'ble' | null; link_up?: boolean; guide_pulses_stuck?: number; power_on_doubt?: 'position' | 'home'; site_time?: MountSiteTime | null; pointing?: { ra_hours: number; dec_deg: number; altitude_deg: number | null; azimuth_deg: number | null; hour_angle_h: number | null; minutes_to_meridian: number | null; age_s: number } | null } | null
  tracking: Tracking | null
  guiding: { state: 'off' | 'calibrating' | 'guiding'; calibration: Calibration | null; calibration_from?: string | null; calibration_refused?: string | null; calibration_unchecked?: boolean; target: [number, number] | null; error_px: number | null; held?: boolean; dead_reckoning?: boolean; pulses_capturing?: number; pulses_between?: number; pulses_held?: number; pulses_forced?: number; correction_held?: boolean; last_forced?: string | null; dec_drift_px_min?: number; polar_advice?: boolean }
  capture: {
    state: 'idle' | 'single' | 'sequence' | 'bursts' | 'flats' | 'flushing'
    phase: string; done: number; total: number | null; file: string | null; last_file: string | null
    burst: number | null; bursts_total: number | null; next_in_s: number | null
    /** repeated bursts: the seconds asked for from start to start, and between the last two that started */ interval_s?: number | null; achieved_interval_s?: number | null
    until_stopped?: boolean; running_s?: number; space_left_s?: number; full_stop?: { seconds: number; frames: number; bytes: number; file: string }; home_when_done?: boolean; dropped?: number; paused?: boolean; paused_reason?: string | null; stopped_early?: string | null; frames_lost?: string | null; eta_s?: number | null; /** a dark, flat or flat dark run that is taking frames (null or absent otherwise): which one, the frames done and wanted, and whether it is still finding the flat's exposure */ calibration?: { kind: 'dark' | 'flat' | 'flat_dark'; done: number; total: number; state: 'finding_exposure' | 'taking'; /** set when this dark is one of a series */ series?: { index: number; done_frames: number; total_frames: number; items: { exposure_us: number; gain: number; frames: number }[] } | null } | null; /** the lanes of the running recording */ lanes?: { name: string; exposure_us: number; gain: number | null; filter: string | null }[] | null; /** set while a stop is being carried out: frames still being written and stacks still queued (absent or null: not stopping) */ stopping?: { writing_frames: number | null; stacks_pending: number; since_s: number } | null; direct_io?: { wanted: boolean; active: boolean; problem: string | null }; /** a sequence that was cut off (camera drop, app restart) and carries on by itself: the plan kept on the app's disk, resumes in the last hour, the last one, one that is pending, the setting */ plan?: { kind: 'bursts' | 'lanes'; name: string | null; burst: number; bursts_total: number | null } | null; resumes?: number; last_resume?: { at: number; after: 'camera_drop' | 'restart' | 'flip'; gap_s: number; burst: number } | null; resume_pending?: { after: 'camera_drop' | 'restart'; in_s: number | null; waiting_for: string | null; burst: number; bursts_total: number | null; attempts: number } | null; auto_resume?: { enabled: boolean; window_min: number }; buffer_queued: number; buffer_capacity: number; buffer_mb: number; drive_mb_s?: number | null; drive_link_mbps?: number | null; ram_available_mb: number | null; disk_mb_s: number
  }
  after_burst?: AfterBurst
  memory?: { total_mb: number | null; available_mb: number | null; shmem_mb: number | null; app_rss_mb: number | null; app_pss_mb: number | null; stacker_rss_mb: number | null; stacker_peak_mb: number | null; stacker_private_mb?: number | null; stacker_private_peak_mb?: number | null; ring_mb: number | null; ring_frames: number | null; psi_some_avg10: number | null; /** the most a recording started now may take for its frame buffer (MB): 70 percent of the free memory less the stacker's headroom */ buffer_ceiling_mb?: number | null }
  notices?: Notice[]
  /** Whether the box has a password (`open`: none, everyone is an Admin); `reminder` drives the chip and the gear's dot (ADR 0064). */
  access?: { mode: 'open' | 'password'; reminder: boolean; /** how many OTHER screens have the status open */ watching?: number; /** the box's password file could not be read: it refuses every sign-in and only a reset code recovers it */ locked?: boolean; /** many wrong tries from many addresses: sign-in is paced for everyone who is not signed in yet */ throttled?: boolean; /** the old SKYCTL_PASSWORD line is still in /etc/default/skyctl */ env_password_left?: boolean }
  /** The box's Wi-Fi as the helper's state files say it (absent where Wi-Fi cannot be managed from here): what the status bar and the Settings list need every second (ADR 0081). */
  /** The Secure address (ADR 0085): absent while it is off and was never turned on. No key, no token, no address. */
  secure_address?: { enabled: boolean; state: 'off' | 'registering' | 'waiting_for_clock' | 'ordering' | 'issued' | 'renewing' | 'error' | 'rate_limited'; name: string | null; expires: string | null; production: boolean; last_error: { key: string; text: string } | null; https_port: number | null; retry_at?: string | null } | null
  wifi?: { mode: 'client' | 'hotspot' | 'both' | 'off'; ssid: string | null; hotspot_ssid: string | null; hotspot: { rescue: boolean; seconds_left: number | null; channel?: number | null; rechannelled?: number } | null; hotspot_waiting?: HotspotWaiting | null; trial: { id: string; seconds_left: number; summary: string } | null; last: { kind: string; by: string } | null } | null
  /** A pairing code that is waiting, for the live "Phone connected" on the Add a device page (ADR 0065). */
  pairing?: { id: string; state: 'waiting' | 'used' | 'expired' | 'burned' } | null
  /** The filter plan of a night (several filters in turn): the step it is in and how far it is. */
  /** The re-centre loop on a catalogue object: Go to, solve, sync, Go to again until the picture is centred. */
  recentre?: { phase: 'running' | 'done' | 'stopped' | 'failed'; stage: '' | 'goto' | 'exposing' | 'syncing'; message: string; message_key?: string; message_params?: Record<string, string>; object_id: string; round: number; max_rounds: number; tolerance_arcmin: number; offsets_arcmin: number[]; started_unix: number; ended_unix: number | null } | null
  /** The autofocus on stars: the half-flux radius at each position of the sweep, and where it went. */
  /** The collimation aid while it runs (`engine/collim.rs`): the averaged ring, its two fitted circles, the offset, the learned screws and the next turn. */
  collimation?: Collimation | null
  /** What the active optical setup remembers of collimation (only while none runs). */
  collimation_saved?: { setup: string | null; telescope: string; learned_unix: number | null; last_pct: number | null } | null
  star_focus?: { phase: 'running' | 'done' | 'stopped' | 'failed'; message: string; message_key?: string; message_params?: Record<string, string>; points: [number, number, number][]; planned: number; pass: number; passes: number; best: number | null; best_hfr_px: number | null; fit?: { dropped: number; rms_px: number; slope_px_per_step: number }; recentred: boolean; backlash: number; started_unix: number; ended_unix: number | null } | null
  /** Downloads from the file manager that run or wait; `throttled`: a capture slows them (absent when none). */
  downloads?: { active: number; waiting: number; throttled: boolean }
  /** The executor of a run started from a plan (`POST /api/run`, S6): where it is, what it waits for and until when (the box's clock). `done`, `ended`, `stopped` and `failed` are its last states. */
  plan_run?: PlanRunStatus | null
  /** The last hand run (`Start N frames`), kept until the next one starts. */
  hand_run?: { run_id: string; state: 'running' | 'done'; started_unix: number; ended_unix: number | null } | null
  /** The live stack (EAA): absent until one was started since the box started. */
  live_stack?: LiveStackStatus | null
  /** What the box found and did after a restart that cut a run; absent when none was interrupted. */
  run_recovery?: RunRecovery | null
  /** a restarted run that took itself up again because nothing had to move; stays until another run starts */
  run_carried_on?: { run_id: string; cause: string; cause_key: string; gap_s: number | null; at_unix: number; message: string; message_key: string; message_params: Record<string, string> } | null
  filter_plan?: { phase: 'running' | 'done' | 'stopped' | 'ended' | 'failed'; message: string; message_key?: string; message_params?: Record<string, string>; step: number; steps_total: number; round: number; rounds: number; filter: string | null; frames_done: number; frames_total: number; started_unix: number; ended_unix: number | null; ends_at_unix?: number | null; flip?: NightFlip | null; dither?: NightDither | null } | null
  /** USB trouble that was seen (never predicted): absent until a camera drop or a lost drive happened. */
  usb_trouble?: UsbTrouble | null
  /** The copy or move between drives (ADR 0096): present while it runs, waits for the person, and for about five minutes after it ended. */
  transfer?: import('./filemanager/types').TransferStatus | null
  /** Seconds since the engine last turned, when over 5: a device call is not returning and every value here is old. Absent or null while healthy (ADR 0052). */
  engine_stalled_s?: number | null
  /** The seq of the last journalled event, which server run it belongs to (`epoch`) and the server's clock in Unix ms (ADR 0054). */
  event_head?: number
  epoch?: string
  server_time_unix_ms?: number
  /** The box's own time zone (file and folder names are in its local time, ADR 0031): null where the system does not name it. */
  server_tz?: { name: string; utc_offset_s: number } | null
  /** The system the server runs on (`linux`, `windows`, `macos`). */
  platform?: string
  /** Windows only: a phone or tablet cannot reach the box as things are */
  phone_blocked?: PhoneBlockedInfo | null
  /** The box's id, name and mode (ADR 0060, 0061); set from the settings by the HTTP side. */
  box?: { id: string; name: string; mode: string; /** the Beta notice of Deep sky was accepted on this computer */ deepsky_beta_ack?: boolean } | null
  /** The optical setup in use, the camera and the mount, for the deep-sky top bar. */
  rig?: { setup: string | null; camera: string | null; mount: string | null } | null
  /** Where the first-run setup stands: the next step to show (`name`, `mode`, `location`, `done`). */
  setup?: { step: string } | null
  /** The camera opened but gave no picture several times in a row, so the app stopped reconnecting it; absent until then, cleared by opening the camera again by hand. */
  camera_gave_up?: { last_error: string; tries: number; at: number } | null
  /** A camera on the USB bus that cannot be used because the maker's library is missing or would not load, with what to do. */
  /** macOS only: this Mac is older than the macOS ZWO's EAF library needs (its major number). */
  eaf_needs_macos?: number
  camera_sdk?: { driver: string; vendor: string; product: string; kind: 'missing' | 'cannot_load' | 'no_driver' | 'not_supported' | 'hid_unbound' | 'hid_no_node' | 'hid_no_access'; text: string; detail: string }[]
  /** The ToupTek SDK (libtoupcam) for the About block's acknowledgement: its version (the loaded library's, else the packaged one) and whether it is the bundled copy (ADR 0043, addendum). */
  toupcam_sdk?: { version: string | null; loaded: boolean; bundled: boolean }
  /** The QHY SDK (libqhyccd) for the About block's acknowledgement, the same way (ADR 0055). */
  qhy_sdk?: { version: string | null; loaded: boolean; bundled: boolean }
  error: string | null
  /** the key and parameters of `error` when it has them (ADR 0053) */
  error_key?: string
  error_params?: Params
  seq: number
}
export interface UsbTrouble { camera_drops: number; camera_drops_hour: number; drive_losses: number; drive_losses_hour: number; last_at: number; last_what: string; drive_link_mbps?: number | null; camera_link_mbps?: number | null }
/** Something to know about, shown until dismissed. */
export interface Notice { id: number; level: 'error' | 'warning' | 'info' | 'ok'; text: string; /** the message's stable name and parameters (ADR 0053): the page translates by key and shows `text` otherwise */ key?: string; params?: Params; at: string; acked: boolean }
export type AfterMode = 'video' | 'video_stack' | 'stack_only' | 'best_frames'
/** What happens after each burst, and whether the stacker is there to do it. */
export interface AfterBurst { mode: AfterMode; stack_keep_percent: number; raw_keep_percent: number; margin: number; stacker_connected: boolean; stacking: number; stacked: number; last: string | null; stack_s_per_frame: number; /** seconds the stacker is expected to need for the bursts handed to it (null: none is being stacked) */ stack_left_s?: number | null; /** frames of those bursts */ stack_frames?: number | null }
export interface CameraInfo { driver: string; id: string; name: string }

/** Failures of things the user did (or that should have worked) are shown in the status bar until dismissed; nothing fails quietly. */
let uiError: string | null = null
let uiErrorAt = 0
/** The notice is the calm "the computer is not answering" one (a network failure or the relay's 502): a warning that leaves by itself. */
let uiErrorCalm = false
const uiErrorListeners = new Set<() => void>()
/** The box did not answer: the network failed, or the iOS app's local relay said 502 with `X-SkyCtl-Relay: box-unreachable`. Not a 503 (that is "locked", auth.ts). */
export class BoxNotAnswering extends Error {
  readonly unreachable = true
  constructor() { super(t('api.box_not_answering')) }
}
export const isBoxNotAnswering = (e: unknown): e is BoxNotAnswering => !!e && (e as { unreachable?: boolean }).unreachable === true
/** A request got an answer from the box: the calm notice, if it is on the bar, has done its work. */
export function boxAnswered() {
  if (!uiErrorCalm || uiError === null) return
  uiError = null
  uiErrorCalm = false
  uiErrorListeners.forEach((l) => l())
}
export function reportError(e: unknown, what: string) {
  if (isBoxNotAnswering(e)) {
    // one calm line whatever the operation was: the box being away is not that operation's failure
    const calm = e.message
    if (uiErrorCalm && uiError === calm) return
    uiError = calm; uiErrorCalm = true; uiErrorAt = Date.now()
    uiErrorListeners.forEach((l) => l())
    return
  }
  const msg = t('api.what_failed_error', { what, error: e instanceof Error ? e.message : String(e) })
  if (msg === uiError && Date.now() - uiErrorAt < 30_000) return
  uiError = msg
  uiErrorCalm = false
  uiErrorAt = Date.now()
  uiErrorListeners.forEach((l) => l())
}
export function useUiError(): [string | null, () => void, number, boolean] {
  const [, force] = useState(0)
  useEffect(() => { const l = () => force((n) => n + 1); uiErrorListeners.add(l); return () => { uiErrorListeners.delete(l) } }, [])
  return [uiError, () => { uiError = null; uiErrorCalm = false; uiErrorListeners.forEach((l) => l()) }, uiErrorAt, uiErrorCalm]
}

/**
 * The server's refusals are short ("a capture is running"). The UI adds what to do next, in the words of the tabs, so no refusal is a dead end.
 * Matched on the start of the message (lower case); unknown messages pass through unchanged.
 */
/** What the UI says for a refusal it knows: matched on the server's English (lower case), said by key so it is translated. */
const HINTS: [RegExp, string][] = [
  [/^a capture is running$/, 'hint.capture_running'],
  [/^already calibrating\/guiding$/, 'hint.already_guiding'],
  [/^calibrate first$/, 'hint.calibrate_first'],
  [/^start tracking first$/, 'hint.start_tracking_first'],
  [/^target is lost$/, 'hint.target_lost'],
  [/^no mount connected$/, 'hint.no_mount'],
  [/^no camera open$/, 'hint.no_camera'],
  [/^enable the mount's sky tracking first$/, 'hint.enable_tracking_first'],
  [/^stop guiding before slewing manually$/, 'hint.stop_guiding_first'],
  [/^no frame received yet$/, 'hint.no_frame'],
  [/^not while capturing flats$/, 'hint.not_while_flats'],
  [/^nothing is being captured$/, 'hint.nothing_captured'],
  [/^a goto is running: press stop first$/, 'hint.goto_running'],
]

export function withHint(message: string): string {
  const m = message.trim().toLowerCase()
  const h = HINTS.find(([re]) => re.test(m))
  return h ? t(h[1]) : message
}

/** The text of a calibration failure, said as what to do (the engine's own wording is for the log). */
export const calibrationFailed = () => t('api.calibration_failed')
export const isCalibrationFailure = (e: string | null | undefined) => !!e && /^calibration failed/i.test(e)
/** Engine messages in the status bar, with what to do where the engine only says what happened. */
export function explainStatus(text: string, key?: string | null, params?: Params | null): string {
  // a failure with its numbers and its advice (a key of its own) is shown as it is; the generic text is for the ones that have only a log line
  return isCalibrationFailure(text) && !key?.startsWith('error.calibration_failed_') ? calibrationFailed() : tr(key, params, text)
}

/** How long a call may take when nothing says otherwise: the settings and switches that the engine answers in one turn. */
export const API_TIMEOUT_MS = 20_000
/** The calls that wait for hardware, a drive or a long job (a camera or mount that opens, a focuser, wheel or rotator that moves, a listing or an archive of hundreds of files, a stack, a calibration, a storage scan, the diagnostics): two minutes, never less. See docs/reference/api.md (Timeouts). */
export const API_SLOW_TIMEOUT_MS = 120_000
const SLOW = /^\/(camera\/|cameras|capture\/|mount\/(connect|disconnect|scan|detect|ports|home|search-home|goto|flip|sync|pointing-offset|sync-site-time)|filter-wheel|focuser|rotator|flat-cover|solve|solver\/download|calibration|diag|storage|files|stack|catalog|optics\/setups\/[^/?]+\/apply|session-log|eclipse\/next)/

/** The timeout of a call by its path (after `/api`), unless the caller gives one. */
export function timeoutFor(path: string): number {
  return SLOW.test(path) ? API_SLOW_TIMEOUT_MS : API_TIMEOUT_MS
}

/** A fresh random key for one state-changing request. `crypto.randomUUID` needs a secure page; plain http://<pi>.local is not one, `getRandomValues` is. */
export function newRequestKey(): string {
  const b = new Uint8Array(16)
  crypto.getRandomValues(b)
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('')
}

/**
 * One call of the API. Every POST, PUT and DELETE carries a fresh `Idempotency-Key`, and a call that failed on the network (no answer, not
 * a 4xx or 5xx) is sent once more with the SAME key: the server answers a repeated key with the first answer and does not run the command
 * a second time (ADR 0057), so a retried Go to or Start recording is safe. A request that gets no answer within `timeoutMs` is given up.
 */
export async function api<T = unknown>(method: 'GET' | 'POST' | 'PUT' | 'DELETE', path: string, body?: unknown, timeoutMs: number = timeoutFor(path)): Promise<T> {
  const changes = method !== 'GET'
  let key = changes ? newRequestKey() : null
  const send = async (): Promise<Response> => {
    const ctl = new AbortController()
    const timer = window.setTimeout(() => ctl.abort(), timeoutMs)
    try {
      const headers: Record<string, string> = {}
      if (body !== undefined) headers['content-type'] = 'application/json'
      if (key) headers['Idempotency-Key'] = key
      return await fetch('/api' + path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body), signal: ctl.signal })
    } finally {
      window.clearTimeout(timer)
    }
  }
  let r: Response
  try {
    try {
      r = await send()
    } catch (e) {
      if (!changes || (e as Error).name === 'AbortError') throw e
      r = await send() // a network failure on a state-changing call: once more, with the same key
    }
    // a camera stuck for a moment in its driver answers 503 with Retry-After: an idempotent PUT is sent once more, quietly, after that wait (at most 5 s);
    // a second 503 shows the server's own sentence (`error.camera_busy`), which says to try again in a few seconds
    if (r.status === 503 && method === 'PUT') {
      const wait = Math.min(5, Math.max(1, Number(r.headers.get('Retry-After')) || 3))
      await new Promise((done) => window.setTimeout(done, wait * 1000))
      key = newRequestKey() // the first answer may be remembered under the first key
      r = await send()
    }
  } catch (e) {
    if ((e as Error).name !== 'AbortError') throw new BoxNotAnswering() // the network failed: the box is away, not this call wrong
    throw new Error((e as Error).name === 'AbortError' ? t(changes ? 'api.timed_out' : 'api.read_timed_out', { seconds: Math.round(timeoutMs / 1000) }) : t(changes ? 'api.no_answer' : 'api.read_no_answer'))
  }
  if (r.status === 502 && r.headers.get('X-SkyCtl-Relay') === 'box-unreachable') throw new BoxNotAnswering()
  boxAnswered()
  const j = await r.json().catch(() => ({}))
  if (r.status === 401) {
    // signed out (or the session ended): the sign-in sheet opens over the page, which keeps its place, and this call says why it did not go through
    if ((j as { key?: string }).key === 'error.access.locked') setBoxLocked(true)
    requestSignIn()
    throw new Error(t('access.sign_in_needed'))
  }
  if (r.status === 403) {
    // a paired device or a token reached a route that only an Admin may use (the tag `security`)
    const e = j as { error?: string; key?: string; params?: Params }
    throw new Error(e.key ? tr(e.key, e.params, e.error ?? '') : t('access.admin_needed'))
  }
  if (!r.ok) {
    // the page's own hint for a refusal it knows; else the server's message by its key (ADR 0053), else its English text
    const e = j as { error?: string; key?: string; params?: Params }
    const english = e.error ?? r.statusText
    const hinted = withHint(english)
    // the answer's whole body rides on the error, for a caller that asks again with more (Resume: `will_move`)
    throw Object.assign(new Error(hinted !== english ? hinted : tr(e.key, e.params, english)), { status: r.status, body: j })
  }
  return j as T
}

/** The other box sends an allowlist of its status (`remote_view`): what the screens read without asking first is filled with "nothing". */
function managedStatus(s: Status): Status {
  const blank = { notices: [], sky_targets: [], guiding: { state: 'off' }, capture: { state: 'idle', phase: '', done: 0, total: null, paused: false } }
  return { ...blank, ...s, fleet: true, deepsky: true } as unknown as Status
}

/** Live status over WebSocket with automatic reconnect. */
export function useStatus(): { status: Status | null; connected: boolean } {
  const [status, setStatus] = useState<Status | null>(null)
  const [connected, setConnected] = useState(false)
  useEffect(() => {
    let ws: WebSocket | null = null
    let timer: number | undefined
    let closed = false
    let tries = 0
    let hiddenAt = 0
    // retries back off (1 s, 2 s, 4 s, at most 8 s) while the box does not answer; the first message that arrives starts over
    const again = () => { if (!closed) { const wait = Math.min(8000, (managed ? 3000 : 1000) * 2 ** Math.min(tries, 3)); tries++; timer = window.setTimeout(open, wait) } }
    const connect = (url: string) => {
      const sock = new WebSocket(url)
      ws = sock
      sock.onopen = () => { setConnected(true); journalOpened(sock) }
      sock.onmessage = (e) => {
        tries = 0
        boxAnswered() // the box answers again: the calm "not answering" notice has done its work
        const msg = JSON.parse(e.data)
        if (!journalMessage(msg)) setStatus(managed ? managedStatus(msg) : msg) // events and gaps (only sent after a resume) are not the status
      }
      sock.onclose = () => {
        setConnected(false)
        journalClosed()
        again()
      }
    }
    // the managed box's socket takes a one-use ticket, asked for anew at every connection
    const open = () => {
      if (closed) return
      if (managed) peerSocketUrl(managed).then((url) => { if (!closed) connect(url) }, again)
      else connect(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/ws`)
    }
    // a phone app that was put away (iOS) may hold a socket that is dead and says nothing: coming back, or the network returning, opens a fresh one at once
    const wake = () => {
      if (closed) return
      window.clearTimeout(timer)
      if (ws) { ws.onopen = null; ws.onmessage = null; ws.onclose = null; try { ws.close() } catch { /* already gone */ } ws = null }
      tries = 0
      open()
    }
    const onVisible = () => {
      if (document.visibilityState === 'hidden') { hiddenAt = Date.now(); return }
      if (ws?.readyState === WebSocket.OPEN && Date.now() - hiddenAt < 2000) return
      wake()
    }
    const onPageShow = (e: PageTransitionEvent) => { if (e.persisted) wake() }
    document.addEventListener('visibilitychange', onVisible)
    window.addEventListener('pageshow', onPageShow)
    window.addEventListener('online', wake)
    open()
    return () => {
      closed = true
      document.removeEventListener('visibilitychange', onVisible)
      window.removeEventListener('pageshow', onPageShow)
      window.removeEventListener('online', wake)
      window.clearTimeout(timer)
      // a socket we close ourselves (the box's mode changed the screen) says nothing: its late close would mark the next one's connection lost
      if (ws) { ws.onopen = null; ws.onmessage = null; ws.onclose = null }
      ws?.close()
    }
  }, [])
  return { status, connected }
}

/** `status.live_stack` and `GET /api/live-stack` (the server's `livestack.rs`). */
export type LiveStackStatus = {
  state: 'running' | 'stopped' | 'failed'
  started_unix: number
  frame_s: number
  frames_added: number
  frames_rejected: number
  rejected_few_stars: number
  rejected_star_loss: number
  rejected_no_match: number
  rejected_in_a_row: number
  frames_skipped_tagged?: number
  skip_tagged?: boolean
  reset_suggested: boolean
  total_exposure_s: number
  stars: number
  width: number
  height: number
  stretch: 'auto' | 'gentle' | 'strong'
  colour_mode: 'natural' | 'vivid' | 'mono'
  colour: boolean
  picture_seq: number
  undo_until_unix: number | null
  last_snapshot: string | null
  message: string | null
  /** The catalogue object the stack was started from on the map (the server resolved the id; nothing moved the mount); cleared when the stack starts again. */
  target?: string | null
  target_id?: string | null
  restarts?: number
  /** The last time the stack started again by itself: `moved` (a Go to ended) or `flip` (a meridian flip finished). */
  restarted?: { reason: 'moved' | 'flip'; at_unix: number; frames: number; snapshot: string | null; moved_deg: number | null; target: string | null } | null
}
