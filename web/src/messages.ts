import { useEffect, useState, useSyncExternalStore } from 'react'
import { explainStatus, LaneCalibration, Status, StorageInfo } from './api'
import { Saved, sizeText } from './saved'
import { fmtNumber, t as tx, tr } from './i18n'
import { listText, wordText } from './calline'
import { inPhoneApp } from './platform'
import { noun, profileOf } from './profile'
import { offFraming } from './flipTimeline'
import { formatTime } from './timeofday'
import { recoveryHeadline } from './deepsky/plan/recovery'
import { grewOf } from './deepsky/limits/grew'
import { isIos, secureAddress } from './boxsettings/secure/api'
import { clockText, roomTone, spanText } from './untilStop'
import { runWords } from './components/FocusOps'
import { placeName, isDeepSky } from './placeName'

/**
 * The status bar's messages: advice or a warning about the equipment or the plan, short enough to read at arm's length, with the long form behind a tap.
 * A chip on the picture is about what you are looking at; a message is about the setup. See docs/project/proposal-record-tab.md.
 */
/** The tone of a message: a server notice keeps the tone of its level (`error` bad, `warning` warn, `info` info, `ok` ok; owner, 2026-12-30). */
export type Severity = 'bad' | 'warn' | 'info' | 'ok'
export type MessageGo = 'storage' | 'stacking' | 'files' | 'camera' | 'calibration' | 'security' | 'box' | 'wifi' | 'secure' | 'monitor' | 'computer'
export interface Message {
  /** Stable and readable (`drive.usb3`), never derived from the wording. */
  id: string
  /** The condition's signature: a dismissed message stays dismissed while id and sig are unchanged, and shows again when the sig changes or the condition ends and returns. */
  sig: string
  severity: Severity
  /** About 40 characters: what is wrong and what to do. */
  text: string
  /** The long form, shown only when the bar is opened. */
  detail?: string
  action?: { label: string; go: MessageGo; path?: string }
  /** Good to know while planning a recording: shown only while the Record tab is open (but a dismissal is kept either way). */
  recordOnly?: boolean
  /** said again by a box that is on screen (the Cooler box): the bar leaves it out while that box is shown (UI review F17) */
  coolerBoxSays?: boolean
  /** Cannot be dismissed: it is true now and says why every value is old (the engine stalled). */
  fixed?: boolean
}

/** What the Record tab's plan found out about the drive (the form lives there): how long the RAM buffer lasts at full camera speed, or null when the plan is fine. */
let plan: { slowDriveSecs: number } | null = null
const listeners = new Set<() => void>()
export function setPlanProblem(next: { slowDriveSecs: number } | null) {
  if ((plan?.slowDriveSecs ?? null) === (next?.slowDriveSecs ?? null)) return
  plan = next
  listeners.forEach((l) => l())
}
export const usePlanProblem = () => useSyncExternalStore((l) => { listeners.add(l); return () => { listeners.delete(l) } }, () => plan)

/** A dark or flat that fitted and no longer does (the line of boxes in Darks and flats works it out): the kinds, the settings that differ, and a signature that changes with them. */
export interface CalProblem { kinds: string[]; words: string[]; sig: string }
let calProblem: CalProblem | null = null
export function setCalProblem(next: CalProblem | null) {
  if ((calProblem?.sig ?? null) === (next?.sig ?? null)) return
  calProblem = next
  listeners.forEach((l) => l())
}
export const useCalProblem = () => useSyncExternalStore((l) => { listeners.add(l); return () => { listeners.delete(l) } }, () => calProblem)

/** A lane of the Record tab's recipe with no dark yet (`laneDarks.ts` works it out before Start). */
export interface PlanLaneProblem { names: string[]; sig: string }
let planLane: PlanLaneProblem | null = null
export function setPlanLaneProblem(next: PlanLaneProblem | null) {
  if ((planLane?.sig ?? null) === (next?.sig ?? null)) return
  planLane = next
  listeners.forEach((l) => l())
}
export const usePlanLaneProblem = () => useSyncExternalStore((l) => { listeners.add(l); return () => { listeners.delete(l) } }, () => planLane)

const RANK: Record<Severity, number> = { bad: 0, warn: 1, info: 2, ok: 3 }

/** One line about a lane whose stacks go without a dark or a flat: what is missing and why. */
function laneLines(l: LaneCalibration): string[] {
  const exposure = fmtNumber((l.exposure_us ?? 0) / 1000, { maximumSignificantDigits: 3 })
  const gain = fmtNumber(l.gain ?? 0, { maximumFractionDigits: 0 })
  const out: string[] = []
  for (const kind of ['dark', 'flat'] as const) {
    const p = l[kind]
    if (!p.problem) continue
    const lane = l.lane ?? ''
    const settings = listText(p.differs.map(wordText))
    // a dark that differs only in its exposure (and temperature) is simply not there for this exposure
    const problem = kind === 'dark' && p.problem === 'differs' && p.differs.every((d) => d === 'exposure' || d === 'temperature') ? 'missing' : p.problem
    const key = `messages.lane_${kind}_${problem}${l.lane === null ? '_nolane' : ''}`
    out.push(tx(key, { lane, settings, exposure, gain }))
  }
  return out
}

/** One message for all the lanes whose stacks are made without a dark or a flat: said once, back only when the set of lanes changes. */
function uncovered(lanes: LaneCalibration[]): Message | null {
  const bad = lanes.filter((l) => l.dark.problem || l.flat.problem)
  if (!bad.length) return null
  const dark = bad.some((l) => l.dark.problem), flat = bad.some((l) => l.flat.problem)
  const what = dark && flat ? 'both' : dark ? 'dark' : 'flat'
  const names = bad.flatMap((l) => (l.lane === null ? [] : [l.lane]))
  const text = names.length === 0 ? tx(`messages.stacks_without_${what}`)
    : names.length === 1 ? tx(`messages.lane_without_${what}`, { lane: names[0] })
      : tx(`messages.lanes_without_${what}`, { lanes: listText(names) })
  const sig = bad.map((l) => `${l.lane ?? ''}:${l.dark.problem ? 'd' : ''}${l.flat.problem ? 'f' : ''}`).sort().join('|')
  return { id: 'calibration.lane_uncovered', sig, severity: 'warn', text, detail: [...bad.flatMap(laneLines), tx('messages.lanes_uncovered_after')].join('\n'), action: { label: tx('messages.darks_and_flats'), go: 'calibration' } }
}

/** All the messages the current state gives rise to, worst first (the order inside a severity is the order below). */
export function messagesFor(status: Status | null, storage: StorageInfo | null, saved: Saved | null, planProblem: { slowDriveSecs: number } | null = null, cal: CalProblem | null = null, planLaneProblem: PlanLaneProblem | null = null): Message[] {
  const out: Message[] = []
  if (!status) return out
  const lost = !!status.tracking?.lost
  const held = !!status.guiding?.held
  const c = status.capture
  const cam = status.camera
  const stalled = status.engine_stalled_s
  if (stalled != null) out.push({ id: 'engine.stalled', sig: 'stalled', severity: 'bad', fixed: true, text: tx('messages.the_engine_has_not_answered', { stalled: Math.round(stalled) }),
    detail: tx('messages.a_device_call_is_not') })
  // set to a mode this box does not offer: it works as a solar box and says why
  // Safari runs this page much slower over plain http (measured 20x): on an iPhone or iPad the Secure address is offered here, loudly; other browsers get only the Settings section
  // (not in the SkyCtl app: it passes the page through the phone itself, where it runs at full speed)
  if (window.location.protocol === 'http:' && isIos() && !inPhoneApp()) {
    const sa = status.secure_address
    const addr = sa?.enabled && sa.state === 'issued' ? secureAddress(sa) : null
    if (addr) out.push({ id: 'safari.secure_open', sig: addr, severity: 'warn', text: tx('messages.secure_open'), detail: tx('messages.secure_open_detail', { address: addr }), action: { label: tx('messages.secure_action'), go: 'secure' } })
    else if (sa?.enabled && sa.state === 'rate_limited') out.push({ id: 'safari.secure_limited', sig: sa.retry_at ?? 'limited', severity: 'info', text: tx('messages.secure_limited'), detail: tx('messages.secure_limited_detail'), action: { label: tx('messages.secure_action'), go: 'secure' } })
    else if (!sa?.enabled) out.push({ id: 'safari.secure_offer', sig: 'off', severity: 'warn', text: tx('messages.secure_offer'), detail: tx('messages.secure_offer_detail'), action: { label: tx('messages.secure_action'), go: 'secure' } })
  }
  // a box with no password: advice, so it can be dismissed; the chip on the picture is what stays
  if (status.access?.mode === 'open' && status.access.reminder !== false) out.push({ id: 'security.no_password', sig: 'open', severity: 'warn', text: tx('access.msg_open'), detail: tx('access.msg_open_detail'), action: { label: tx('access.msg_open_action'), go: 'security' } })
  // sign-in is being throttled (many wrong tries from many places): a signed-in device is not held, and is told why a person at the door is
  if (status.access?.throttled) out.push({ id: 'security.throttled', sig: 'throttled', severity: 'warn', text: tx('access.msg_throttled'), detail: tx('access.msg_throttled_detail'), action: { label: tx('access.msg_open_action'), go: 'security' } })
  if (status.access?.env_password_left) out.push({ id: 'security.env_password_left', sig: 'env', severity: 'info', text: tx('access.msg_env_left'), detail: tx('access.msg_env_left_detail') })
  if (status.error && !(lost && /^tracking lost/i.test(status.error))) out.push({ id: 'error', sig: status.error, severity: 'bad', text: explainStatus(status.error, status.error_key, status.error_params) })
  // a copy or move between drives (ADR 0096; ADR 0078: one sentence, no percentage): good to know while it runs, then a word on how it ended
  const tf = status.transfer
  if (tf) {
    const act = { label: tx('messages.open_in_files'), go: 'files' as const, path: '@transfer' }
    const move = tf.op === 'move'
    if (tf.state === 'running') out.push({ id: 'transfer.running', sig: tf.id, severity: 'info', text: tx(move ? 'messages.transfer_moving' : 'messages.transfer_copying', { to: tf.to_label }), action: act })
    else if (tf.state === 'paused') out.push({ id: 'transfer.paused', sig: `${tf.id}|${tf.reason_key}`, severity: tf.reason_key === 'recording' ? 'info' : 'warn', text: tx(tf.reason_key === 'recording' ? 'messages.transfer_paused_recording' : 'messages.transfer_paused', { drive: tf.to_label }), action: act })
    else if (tf.state === 'interrupted') out.push({ id: 'transfer.interrupted', sig: tf.id, severity: 'warn', text: tx(move ? 'messages.transfer_interrupted_move' : 'messages.transfer_interrupted'), action: act })
    else if (tf.state === 'done') out.push({ id: 'transfer.done', sig: tf.id, severity: 'info', text: tx(move ? 'messages.transfer_done_move' : 'messages.transfer_done', { size: sizeText(tf.bytes_total), to: tf.to_label }), action: act })
    else if (tf.state === 'done_with_problems') out.push({ id: 'transfer.problem', sig: tf.id, severity: 'warn', text: tx('messages.transfer_problem', { to: tf.to_label }), action: act })
  }
  // a camera that is plugged in and cannot be listed for want of its library: the worst kind of silent failure, so it is first
  for (const p of status.camera_sdk ?? []) {
    // ToupTek's cameras and wheels share one library: name what is on the bus
    const what = p.driver === 'efw' || p.driver === 'playerone' ? tx('messages.filter_wheel') : p.driver === 'eaf' ? tx('messages.focuser') : p.driver === 'caa' ? tx('messages.rotator') : p.driver === 'zwo_hid' ? tx('messages.usb_accessory') : p.driver === 'toupcam' ? (/filter ?wheel/i.test(p.product) ? (p.product.split(', ').some((x) => !/filter ?wheel/i.test(x)) ? tx('messages.camera_or_filter_wheel') : tx('messages.filter_wheel')) : 'camera') : 'camera'
    // a ZWO focuser, wheel or rotator whose HID interface the library cannot reach (issue #1204): one sentence per case, the steps in the detail
    const key = { missing: 'messages.vendor_what_found_its_sdk', no_driver: 'messages.vendor_what_found_no_driver', not_supported: 'messages.vendor_what_found_not_supported', hid_unbound: 'messages.vendor_what_found_hid_unbound', hid_no_node: 'messages.vendor_what_found_hid_no_node', hid_no_access: 'messages.vendor_what_found_hid_no_access', cannot_load: 'messages.vendor_what_found_its_sdk_2' }[p.kind] ?? 'messages.vendor_what_found_its_sdk_2'
    out.push({ id: `sdk.${p.driver}`, sig: `${p.kind}|${p.product}`, severity: 'bad', text: tx(key, { vendor: p.vendor, what }), detail: p.detail, action: { label: tx('messages.camera'), go: 'camera' } })
  }
  if (status.auto_flip?.message && (status.auto_flip.stage === 'flipping' || status.auto_flip.stage === 'done')) out.push({ id: 'flip', sig: status.auto_flip.stage, severity: 'warn', text: status.auto_flip.message }) // an active flip explains everything else
  const off = offFraming(status)
  if (off) out.push({ id: 'flip.off_framing', sig: String(off.finished), severity: 'warn', text: tx('messages.flip_off_framing', { px: off.px }), detail: tx('messages.flip_off_framing_detail', { body: noun(profileOf(status)) }) })
  if (c.until_stopped && roomTone(c.space_left_s)) out.push({ id: 'drive.filling', sig: roomTone(c.space_left_s)!, severity: roomTone(c.space_left_s)!, text: tx('untilstop.msg_filling', { span: spanText(c.space_left_s!) }) })
  // the drive filled up and ended a recording until Stop: not a fault, but the person must know the recording is over
  const fs = c.full_stop
  if (fs) out.push({ id: 'recording.full', sig: fs.file, severity: 'warn', text: tx('untilstop.msg_full'), detail: tx('untilstop.msg_full_detail', { time: clockText(fs.seconds), file: fs.file }), action: { label: tx('messages.open_in_files'), go: 'files', path: fs.file.slice(0, Math.max(0, fs.file.lastIndexOf('/'))) } })
  if (c.stopped_early) out.push({ id: 'recording.early', sig: c.stopped_early, severity: 'bad', text: c.stopped_early })
  if (c.frames_lost) out.push({ id: 'frames.lost', sig: c.frames_lost, severity: 'bad', text: c.frames_lost })
  const p = profileOf(status)
  const who = p === 'moon' ? 'moon' : p === 'planet' ? 'planet' : p === 'other' || p === 'deep_sky' ? 'other' : 'sun' // the noun of the profile; each wording is one whole sentence
  const af = status.focuser?.autofocus
  const wu = cam?.cooler?.warmup
  if (wu) {
    const vals = { temp: cam?.cooler?.temp_c != null ? cam.cooler.temp_c.toFixed(1) : '?', power: cam?.cooler?.power_pct != null ? Math.round(cam.cooler.power_pct) : '?', minutes: Math.max(1, Math.round(wu.remaining_s / 60)) }
    out.push({ id: 'cooler.warming', coolerBoxSays: true, sig: wu.started_unix_ms.toString(), severity: 'info', fixed: true, text: tx(wu.then === 'shutdown' ? 'messages.cooler_warming_shutdown' : 'messages.cooler_warming', vals), detail: tx('messages.cooler_warming_detail', { place: placeName(status, 'cooler') }), action: { label: tx(isDeepSky(status) ? 'messages.open_equipment' : 'messages.cooler_warming_open'), go: 'camera' } })
  }
  const cold = status.camera_closed_cooler_on
  if (cold && !cam) out.push({ id: 'camera.disconnected_cooler_on', sig: String(cold.at_unix_ms), severity: 'warn', text: tx('messages.camera_disconnected_cooler_on', { temp: cold.temp_c != null ? cold.temp_c.toFixed(0) : '?' }), detail: tx('messages.camera_disconnected_cooler_on_detail', { place: placeName(status, 'cooler') }), action: { label: tx(isDeepSky(status) ? 'messages.open_equipment' : 'messages.cooler_warming_open'), go: 'camera' } })
  if (af?.state === 'running') out.push({ id: 'autofocus.running', sig: 'running', severity: 'info', fixed: true, text: runWords(af).bar, detail: tx('focustab.chip_title', { start: af.start }) })
  const co = status.collimation
  if (co) {
    const px = Math.round(co.disc_px ?? 0)
    const o = co.offset && !co.offset.greyed ? co.offset.pct.toFixed(1) : null
    if (co.phase === 'off_axis') out.push({ id: 'collimation', sig: 'off_axis', severity: 'warn', fixed: true, text: tx('collimation.msg_off_axis') })
    else if (co.flow === 'check') out.push({ id: 'collimation', sig: 'check', severity: 'info', fixed: true, text: tx('collimation.msg_other_side') })
    else if (co.warn) out.push({ id: 'collimation', sig: co.warn, severity: 'warn', fixed: true, text: tx(`collimation.msg_${co.warn}`, { px }) })
    else if (co.notice && co.notice.key !== 'collimated') out.push({ id: 'collim.notice', sig: `${co.notice.key}${co.notice.n}`, severity: co.notice.key === 'rotated' ? 'info' : 'warn', text: tx(`collimation.msg_notice_${co.notice.key}`, { screw: co.notice.screw ?? '' }) })
    else out.push({ id: 'collimation', sig: 'running', severity: 'info', fixed: true, text: co.next ? tx('collimation.msg_turn', { screw: co.next.screw }) : o ? tx('collimation.msg_pct', { pct: o }) : tx('collimation.msg_running') })
  }
  if (lost && status.guiding?.dead_reckoning) out.push({ id: 'target', sig: 'dead_reckoning', severity: 'warn', text: tx(who === 'sun' ? 'messages.target_not_visible_guiding_goes_sun' : who === 'moon' ? 'messages.target_not_visible_guiding_goes_moon' : who === 'planet' ? 'messages.target_not_visible_guiding_goes_planet' : 'messages.target_not_visible_guiding_goes_other') })
  else if (lost) out.push({ id: 'target', sig: held ? 'lost_held' : 'lost', severity: 'bad', text: held ? tx('messages.target_lost_guiding_is_paused') : tx('messages.target_lost_slew_it_back') })
  else if (held) out.push({ id: 'target', sig: 'held', severity: 'warn', text: tx('messages.guiding_is_paused_until_the') })
  else if (status.sun_held) out.push({ id: 'sun.held', sig: 'held', severity: 'warn', text: tx(who === 'sun' ? 'messages.target_hidden_or_unclear_cloud_sun' : who === 'moon' ? 'messages.target_hidden_or_unclear_cloud_moon' : who === 'planet' ? 'messages.target_hidden_or_unclear_cloud_planet' : 'messages.target_hidden_or_unclear_cloud_other') })
  // "No meridian flip this time" is only worth the status bar while it is meaningful: the mount is tracking (or a run from a plan goes). With the mount idle it was a constant line;
  // its reason stays in the Aim tab's Meridian flip card and, on the deep-sky screen, in the note under Plan settings (`flipWhy`).
  const flipMeaningful = status.auto_flip?.stage !== 'late' || !!status.mount?.tracking || (!!status.plan_run && !['done', 'ended', 'stopped'].includes(status.plan_run.state))
  if (status.mount && flipMeaningful && status.auto_flip?.message && status.auto_flip.stage !== 'off') out.push({ id: 'flip.plan', sig: status.auto_flip.stage, severity: 'warn', ...(status.auto_flip.stage === 'late' ? { text: tx('messages.flip_late'), detail: status.auto_flip.message } : { text: status.auto_flip.message }) }) // the stage, not the text: the text counts seconds and minutes, and a dismissal must hold

  // the last frames of a run show no stars (cloud, dew, a cap on): said once, never acted on; it goes by itself when the stars are back
  if (status.plan_run?.no_stars && !['done', 'ended', 'stopped', 'failed'].includes(status.plan_run.state)) {
    const ns = status.plan_run.no_stars
    out.push({ id: 'planrun.no_stars', sig: 'no_stars', severity: 'warn', text: tx('messages.no_stars_short', { frames: ns.frames }), detail: tr(ns.message_key, ns.message_params, ns.message) })
  }
  // the stars of a run grew over its step's best frames (the plan asks for it): said once, never acted on
  if (status.plan_run?.hfr_rise && !['done', 'ended', 'stopped', 'failed'].includes(status.plan_run.state)) {
    const h = status.plan_run.hfr_rise
    // *Not now* on Monitor silences the line too
    if (!grewOf(status)?.silenced) out.push({ id: 'planrun.hfr', sig: 'hfr_rise', severity: 'warn', text: tx('limits.status_grew', { pct: h.rise_pct, target: status.plan_run.target_name ?? '' }), detail: tr(h.message_key, h.message_params, h.message), ...(status.box?.mode === 'deepsky' ? { action: { label: tx('limits.show'), go: 'monitor' as const } } : {}) })
  }
  // a run from a plan goes: said on every screen while it does (the headline is the box's own text, in its key)
  const pr = status.plan_run
  if (pr && !['done', 'ended', 'stopped'].includes(pr.state)) {
    out.push(pr.state === 'failed'
      ? { id: 'planrun', sig: `failed|${pr.run_id ?? ''}`, severity: 'bad', text: tr(pr.message_key, pr.message_params ?? null, pr.message) }
      : { id: 'planrun', sig: 'going', severity: 'info', fixed: true, text: tx(pr.panel ? 'mosaic.status_bar' : 'plan.run.status_bar', { plan: pr.plan_name, n: pr.panel?.n ?? pr.target_index, total: pr.panel?.of ?? pr.targets_total, state: tr(pr.message_key, pr.message_params ?? null, pr.message) }) })
  }
  // a run that a restart cut: what the box found, said on every screen (a phone has the card and the button too); it stays while the box waits for a person
  const rr = status.run_recovery
  if (rr) out.push({ id: 'runrecovery', sig: rr.phase, severity: rr.phase === 'waiting_for_resume' ? 'warn' : 'info', fixed: rr.phase === 'waiting_for_resume', text: recoveryHeadline(rr) })
  if (saved && !(fs && fs.file === saved.file)) out.push({ id: 'recording.saved', sig: saved.file, severity: saved.early ? 'warn' : 'info', text: tx(saved.size != null ? (saved.early ? 'messages.saved_size_early' : 'messages.saved_size') : (saved.early ? 'messages.saved_early' : 'messages.saved'), { name: saved.name, size: saved.size != null ? sizeText(saved.size) : '' }), action: { label: tx(status.box?.mode === 'deepsky' ? 'messages.open_manage_files' : 'messages.open_in_files'), go: 'files', path: saved.dir } })
  if (storage) {
    if (!storage.available) out.push({ id: 'drive.missing', sig: `${storage.label}|${storage.problem ?? ''}`, severity: 'bad', text: storage.problem ? tx('messages.drive_not_available_problem', { problem: storage.problem }) : tx('messages.drive_not_available'), action: { label: tx('messages.change'), go: 'storage' } })
    // good-to-know notes about the drive belong to planning a recording: they show while the Record tab is open
    if (storage.max_file_bytes != null) out.push({ id: 'drive.fat32', recordOnly: true, sig: storage.label, severity: 'info', text: tx('messages.drive_is_fat32_files_split'), detail: tx('messages.a_single_file_cannot_exceed'), action: { label: tx('messages.change'), go: 'storage' } })
    // only an SD card is slow; any other internal disk (an SSD, a hard disk) just keeps its reserve free
    if (storage.internal) out.push({ id: 'drive.sdcard', recordOnly: true, sig: storage.label, severity: 'info', text: storage.sd_card ? tx('messages.saving_to_the_sd_card') : tx('messages.saving_to_internal_storage'), detail: storage.sd_card ? tx('messages.the_sd_card_writes_at') : tx('messages.internal_storage_keeps_a_reserve'), action: { label: tx('messages.change'), go: 'storage' } })
  }
  const gu = status.camera_gave_up
  if (gu) out.push({ id: 'camera.gave_up', sig: String(gu.at), severity: 'bad', text: tx('messages.camera_sends_no_picture_not'),
    detail: tx('messages.the_camera_opened_tries_times', { tries: gu.tries, last_error: gu.last_error }), action: { label: tx('messages.camera'), go: 'camera' } })
  // a Wi-Fi change waits for Keep and goes back by itself (ADR 0081): said on every screen, with the way to the page that has Keep and Go back
  const wt = status.wifi?.trial
  if (wt) {
    const left = { minutes: Math.floor(wt.seconds_left / 60), seconds: String(wt.seconds_left % 60).padStart(2, '0') }
    out.push({ id: 'network.wifi_trial', sig: wt.id, severity: 'warn', fixed: true, text: tx('messages.wifi_keep', left), detail: tx('messages.wifi_keep_detail'), action: { label: tx('messages.wifi_open'), go: 'wifi' } })
  }
  const hw = status.wifi?.hotspot_waiting
  if (hw) {
    const channel = hw.channel ?? 0
    const text = hw.reason === 'restore' ? tx('messages.wifi_waiting_restore') : hw.reason === 'channel' ? tx('messages.wifi_waiting_channel', { channel }) : hw.reason === 'client' ? tx('messages.wifi_waiting_client') : tx('messages.wifi_waiting_failed', { channel })
    out.push({ id: 'network.wifi_waiting', sig: `${hw.reason}|${channel}`, severity: 'warn', text, detail: hw.reason === 'restore' ? tx('messages.wifi_waiting_restore_detail') : tx('messages.wifi_waiting_detail'), action: { label: tx('messages.wifi_open'), go: 'wifi' } })
  }
  if (status.wifi?.hotspot?.rescue) out.push({ id: 'network.wifi_rescue', sig: 'rescue', severity: 'info', text: tx('messages.wifi_rescue'), detail: tx('messages.wifi_rescue_detail'), action: { label: tx('messages.wifi_open'), go: 'wifi' } })
  // Windows keeps phones and tablets out: calm, because the computer itself works, and gone by itself once Windows is set right
  const pb = status.phone_blocked
  if (pb) out.push({ id: 'network.phone_blocked', sig: `${pb.reason}|${pb.network}`, severity: 'warn', text: tx('windows.blocked_short'), detail: tx(pb.reason === 'public' ? 'windows.blocked_public' : 'windows.blocked_firewall'), action: { label: tx('messages.wifi_open'), go: 'wifi' } })
  // the steady drift along Dec stayed over the threshold for five minutes (server: `guiding.polar_advice`): advice about the equipment, never at the start of a session
  if (status.guiding?.polar_advice) out.push({ id: 'guiding.polar', sig: 'polar', severity: 'info', text: tx('messages.polar_advice'), detail: tx('messages.polar_advice_detail') })
  const ut = status.usb_trouble
  if (ut && Date.now() / 1000 - ut.last_at < 3600 && (ut.camera_drops_hour > 0 || ut.drive_losses_hour > 0)) {
    const parts = [
      ut.camera_drops_hour > 0 ? tx('messages.camera_dropped', { count: ut.camera_drops_hour }) : '',
      ut.drive_losses_hour > 0 ? tx('messages.drive_lost', { count: ut.drive_losses_hour }) : '',
    ].filter(Boolean)
    const speed = (m?: number | null) => (m == null ? tx('messages.usb_speed_unknown') : m >= 5000 ? tx('messages.usb_3_5000_mbit_s') : tx('messages.value_mbit_s', { value: m }))
    out.push({ id: 'usb.trouble', sig: `${ut.camera_drops}|${ut.drive_losses}`, severity: 'warn', text: tx('messages.usb_trouble_parts_in_the', { parts: parts.join(', ') }),
      detail: tx('messages.usb_seen_at', { value: formatTime(new Date(ut.last_at * 1000)), drive_link_mbps: speed(ut.drive_link_mbps), camera_link_mbps: speed(ut.camera_link_mbps) }), action: { label: tx('messages.storage'), go: 'storage' } })
  }
  // the processor was slowed down to cool off while recording: shown only while it lasts (nothing on the picture; Settings > Computer has the temperature)
  const hot = status.power?.pi
  if (c.state !== 'idle' && hot && (hot.soft_temp_limit_now || (hot.freq_capped_now && !hot.undervoltage_now))) out.push({ id: 'computer-throttled', sig: 'hot', severity: 'warn', text: tx('statusstrip.throttled_recording'), detail: tx('statusstrip.throttled_recording_detail'), action: { label: tx('computer.title'), go: 'computer' } })
  const busy = c.state !== 'idle'
  if (busy && c.buffer_capacity > 0 && c.buffer_queued / c.buffer_capacity >= 0.85) {
    const dropping = (c.dropped ?? 0) > 0
    out.push({ id: 'buffer.high', sig: dropping ? 'dropping' : 'high', severity: dropping ? 'bad' : 'warn', text: tx('messages.buffer_value_the_drive_is', { value: Math.round((100 * c.buffer_queued) / c.buffer_capacity) }), detail: tx('messages.buffer_queued_of_buffer_capacity', { buffer_queued: c.buffer_queued, buffer_capacity: c.buffer_capacity, disk_mb_s: c.disk_mb_s.toFixed(0), dropping: dropping ? tx('messages.frames_are_being_dropped') : tx('messages.once_it_is_full_the') }) })
  }
  if (planProblem) {
    const secs = planProblem.slowDriveSecs
    const t = secs < 90 ? `${Math.round(secs)} s` : tx('messages.secs_min', { secs: (secs / 60).toFixed(1) })
    out.push({ id: 'slow-drive', recordOnly: true, sig: String(Math.round(secs / 10)), severity: 'warn', text: tx('messages.drive_too_slow_buffer_full', { value: t }), detail: tx('messages.at_the_camera_s_full', { value: t }), action: { label: tx('messages.change'), go: 'storage' } })
  }
  if (cal) {
    const setting = listText(cal.words.map(wordText))
    out.push({ id: 'calibration.no_longer_fits', sig: cal.sig, severity: 'warn', text: tx('calline.msg_no_longer_fits', { count: cal.kinds.length, kind: cal.kinds.length === 1 ? tx(cal.kinds[0] === 'flat' ? 'term.flat' : 'term.dark') : '', setting }), action: { label: tx('messages.change'), go: 'calibration' } })
  }
  if (planLaneProblem) {
    const names = planLaneProblem.names
    out.push({ id: 'calibration.plan_lane', recordOnly: true, sig: planLaneProblem.sig, severity: 'warn', text: names.length === 1 ? tx('messages.plan_lane_no_dark', { lane: names[0] }) : tx('messages.plan_lanes_no_dark', { lanes: listText(names) }), detail: tx('messages.plan_lane_detail'), action: { label: tx('messages.darks_and_flats'), go: 'calibration' } })
  }
  const without = uncovered(status.calibration?.lanes ?? [])
  if (without) out.push(without)
  const a = status.after_burst
  if (a && a.mode !== 'video' && !a.stacker_connected) out.push({ id: 'stacker.off', sig: a.mode, severity: 'warn', text: tx('messages.stacker_off_bursts_saved_as'), detail: tx('messages.the_stacker_is_not_running'), action: { label: tx('messages.open'), go: 'stacking' } })
  if (cam?.usb?.slow) {
    const kind = cam.usb.speed_mbps <= 480 ? tx('messages.usb_2') : tx('messages.speed_mbps_mbit_s', { speed_mbps: cam.usb.speed_mbps })
    out.push({ id: 'camera.usb', sig: kind, severity: 'warn', text: tx('messages.camera_on_kind_frame_rate', { kind }), detail: tx('messages.this_camera_is_on_a', { kind }), action: { label: tx('messages.camera'), go: 'camera' } })
  }
  return out.sort((x, y) => RANK[x.severity] - RANK[y.severity])
}

const KEY = 'rf.msgGone'
const read = (): Record<string, string> => { try { return JSON.parse(localStorage.getItem(KEY) ?? '{}') } catch { return {} } }

/**
 * Which messages the user has dismissed: id -> sig, kept in localStorage so a reload or a tablet that slept does not bring them back. A dismissal is forgotten
 * once its condition ends (the message is no longer there), so the message shows again the next time it happens; a changed sig shows it again at once.
 */
export function useDismissed(live: Message[], ready: boolean): [(m: Message) => boolean, (m: Message) => void] {
  const [gone, setGone] = useState<Record<string, string>>(read)
  const liveIds = live.map((m) => m.id).join('|')
  useEffect(() => {
    if (!ready) return
    const ids = new Set(live.map((m) => m.id))
    const keep = Object.fromEntries(Object.entries(gone).filter(([id]) => ids.has(id)))
    if (Object.keys(keep).length !== Object.keys(gone).length) { setGone(keep); localStorage.setItem(KEY, JSON.stringify(keep)) }
  }, [liveIds, ready]) // eslint-disable-line react-hooks/exhaustive-deps
  const dismissed = (m: Message) => gone[m.id] === m.sig
  const dismiss = (m: Message) => { const next = { ...read(), [m.id]: m.sig }; setGone(next); localStorage.setItem(KEY, JSON.stringify(next)) }
  return [dismissed, dismiss]
}
