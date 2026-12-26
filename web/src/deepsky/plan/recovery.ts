// What the page says after a restart that cut a run (U6; persistent-run.md (d), unattended-nights.md): the box's findings from `status.run_recovery`,
// Resume (asks first, with the list of what will move) and the grace's Wait. The box's codes (`reason`, `will_move`, `cause`) become the page's own
// sentences by key, one key for each whole sentence (ADR 0053). Nothing here sends a move except the person's confirmed tap on Resume.
import { api, type RunRecovery, type RunRecoveryCheck, type Status } from '../../api'
import { t, tr } from '../../i18n'
import { formatTime } from '../../timeofday'

/** The recovery the page shows, or null. */
export function recoveryOf(status: Status | null): RunRecovery | null {
  return status?.run_recovery ?? null
}

/** The run is waiting for the person's Resume (`status.plan_run.waiting_for` is `resume`): the recovery the box read, or, when it sent none, one made from the run's own line so that Resume is still there (it asks first and the box says what will move). */
export function recoveryFor(status: Status | null): RunRecovery | null {
  const r = status?.plan_run
  if (!r || r.state !== 'waiting' || r.waiting_for !== 'resume' || !r.run_id) return recoveryOf(status)
  return recoveryOf(status) ?? { run_id: r.run_id, phase: 'waiting_for_resume', cause: '', gap_s: null, headline: r.message, headline_key: r.message_key ?? '', headline_params: r.message_params ?? {}, checks: [], will_move: [], waiting_for: [] }
}

// each sentence is a literal key (the catalog check reads them); `name|state|reason`
const CHECKS: Record<string, string> = {
  'left_motion|failed|moving': 'deepsky.recovery.check.left_motion_stopped',
  'left_motion|passed': 'deepsky.recovery.check.left_motion_none',
  'mount|passed': 'deepsky.recovery.check.mount_ok',
  'mount|failed|parked': 'deepsky.recovery.check.mount_parked',
  'mount|failed|at_home': 'deepsky.recovery.check.mount_at_home',
  'mount|failed|position_untrusted': 'deepsky.recovery.check.mount_position_untrusted',
  'mount|failed|moving': 'deepsky.recovery.check.mount_moving',
  'mount|failed|not_tracking': 'deepsky.recovery.check.mount_not_tracking',
  'mount|failed|flip_due': 'deepsky.recovery.check.mount_flip_due',
  'mount|failed|not_connected': 'deepsky.recovery.check.mount_not_connected',
  'rotator|passed': 'deepsky.recovery.check.rotator_ok',
  'rotator|failed|not_connected': 'deepsky.recovery.check.rotator_not_connected',
  'rotator|failed|moving': 'deepsky.recovery.check.rotator_moving',
  'rotator|failed|off_angle': 'deepsky.recovery.check.rotator_off_angle',
  'cooler|passed': 'deepsky.recovery.check.cooler_ok',
  'cooler|waiting|cooling': 'deepsky.recovery.check.cooler_cooling',
  'cooler|waiting|no_camera': 'deepsky.recovery.check.cooler_no_camera',
}

/** One check as a sentence; a check this page has no words for says its name and state (never hidden). `not_applicable` has no row. */
export function checkText(c: RunRecoveryCheck): string | null {
  if (c.state === 'not_applicable') return null
  const key = CHECKS[`${c.name}|${c.state}|${c.reason ?? ''}`] ?? CHECKS[`${c.name}|${c.state}`]
  return key ? t(key) : t('deepsky.recovery.check.other', { name: c.name, state: c.state })
}

const MOVES: Record<string, string> = {
  mount_must_move: 'deepsky.recovery.move.mount',
  rotator_must_move: 'deepsky.recovery.move.rotator',
  mount_not_connected: 'deepsky.recovery.move.mount_not_connected',
  rotator_not_connected: 'deepsky.recovery.move.rotator_not_connected',
  boot_loop: 'deepsky.recovery.move.boot_loop',
  clock_doubtful: 'deepsky.recovery.move.clock_doubtful',
  devices_not_checked: 'deepsky.recovery.move.devices_not_checked',
}
/** What Resume will do, one word of the box's `will_move` as a sentence. */
export function moveText(word: string, serverKey?: string): string {
  const key = MOVES[word]
  const own = key ? t(key) : t('deepsky.recovery.move.other', { word })
  return serverKey ? tr(serverKey, null, own) : own
}

const WAITS: Record<string, string> = {
  cooler_settling: 'deepsky.recovery.waiting.cooler',
  camera: 'deepsky.recovery.waiting.camera',
}
export function waitText(word: string, serverKey?: string): string {
  const key = WAITS[word]
  const own = key ? t(key) : t('deepsky.recovery.waiting.other', { word })
  return serverKey ? tr(serverKey, null, own) : own
}

const CAUSES: Record<string, string> = {
  power_cut: 'deepsky.recovery.cause.power_cut',
  reboot: 'deepsky.recovery.cause.reboot',
  crash: 'deepsky.recovery.cause.crash',
  service_restart: 'deepsky.recovery.cause.service_restart',
}
export function causeText(word: string, serverKey?: string): string {
  const key = CAUSES[word]
  const own = key ? t(key) : word
  return serverKey ? tr(serverKey, null, own) : own
}

/** The box's own headline, by its key; the codes inside it (`cause`, `what`) are said in the page's language (the English text the box sent is rewritten the same way). */
export function recoveryHeadline(r: RunRecovery): string {
  const params: Record<string, string> = { ...r.headline_params }
  let text = r.headline
  const swap = (k: string, said: string) => {
    const raw = params[k]
    if (raw == null) return
    params[k] = said
    text = text.replace(raw, said)
  }
  swap('cause', causeText(params.cause ?? '', r.cause_key))
  swap('what', r.waiting_for.map((w, i) => waitText(w, r.waiting_for_keys?.[i])).join(', '))
  return tr(r.headline_key, params, text)
}

/** The cooler's progress while the run cools (target and the sensor's temperature), or null. */
export function coolerLine(r: RunRecovery): string | null {
  if (!r.cooler) return null
  return r.cooler.temp_c == null
    ? t('deepsky.recovery.cooler_unknown', { target_c: r.cooler.target_c })
    : t('deepsky.recovery.cooler_now', { target_c: r.cooler.target_c, temp_c: Math.round(r.cooler.temp_c * 10) / 10 })
}

/** "Going back to M42 at 02:44 unless you say Wait": the grace, on the BOX's clock (a phone with a wrong clock reads the same). Null when there is none. */
export function graceLine(r: RunRecovery, serverMs: number | undefined): string | null {
  if (r.grace_until_unix == null) return null
  const time = formatTime(new Date(r.grace_until_unix * 1000), { hour: '2-digit', minute: '2-digit', second: '2-digit' })
  if (!serverMs) return t('deepsky.recovery.grace_at', { time })
  const left = Math.max(0, Math.ceil(r.grace_until_unix - serverMs / 1000))
  return t('deepsky.recovery.grace_in', { time, left: `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}` })
}

/** Resume, the first tap: sends no confirmation, so the box answers `409` with what will move (the list the person reads). `null`: it took the run up at once (nothing had to move). */
export async function askResume(runId: string): Promise<string[] | null> {
  try {
    await api('POST', `/run/${encodeURIComponent(runId)}/resume`, {})
    return null
  } catch (e) {
    const x = e as Error & { status?: number; body?: { will_move?: string[] } }
    if (x.status === 409 && Array.isArray(x.body?.will_move)) return x.body.will_move
    throw e
  }
}

/** Resume, the confirmed tap: the person has read the list. The box goes to the target again through its own Go to (the Sun guard included). */
export function confirmResume(runId: string): Promise<unknown> {
  return api('POST', `/run/${encodeURIComponent(runId)}/resume`, { confirm: true })
}

/** Wait, during the grace: the box does not go back by itself, the run stays waiting for Resume. Sends nothing to a device. */
export function sayWait(runId: string): Promise<unknown> {
  return api('POST', `/run/${encodeURIComponent(runId)}/wait`, {})
}
