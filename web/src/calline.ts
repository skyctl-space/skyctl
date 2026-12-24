import type { Library, LibraryFile, CalKeyJson, PlanChoice } from './components/CalibrationModal'
import type { ProfileId } from './profile'
import type { Status } from './api'
import { currentLanguage, fmtNumber, t } from './i18n'

/**
 * The line of boxes of "Darks and flats": one pure state machine, no React, so it is tested alone (`e2e/calline.spec.ts`) and the sheet, the Record
 * tab's row and the status-bar message all say the same thing. It reads what the server says (`GET /calibration`: the plan the person set and the
 * dark and flat the recorder applies under it, with the same matcher it uses for every burst) and adds two client-side things: what fitted before
 * (to say what no longer fits) and what is running. Choose and Skip are the plan (`PUT /calibration/plan`): the recorder and the stacker obey it.
 * See docs/project/darks-flats-guided-proposal-2026-12-15.md and ADR 0033 (addendum).
 */

/** The matches the recorder applies: `short` is a dark at another exposure, both under 2 ms (ADR 0033, addendum). */
const APPLIED = ['exact', 'temperature', 'short']

export type Kind = 'flat' | 'flat_dark' | 'dark'
/** The order you do them at the telescope: the flat needs the telescope as it will record, then the cap goes on once. */
export const KINDS: readonly Kind[] = ['flat', 'flat_dark', 'dark']

export type StateId = 'no_camera' | 'ready' | 'chosen' | 'todo' | 'no_longer_fits' | 'taking' | 'saving' | 'skipped' | 'after_flat' | 'not_needed'

/** What the person decided for a step (the server's plan, per camera and profile). */
export type PlanOf = Record<Kind, PlanChoice>
/** The master that fitted last time, per kind (the `file` of the library), for the step that no longer fits. */
export type Remembered = Partial<Record<Kind, string>>

/** The settings words the server's `differs` carries, mapped to translation keys on the client (the wire format does not change). */
const WORD_KEYS: Record<string, string> = {
  camera: 'calkey.camera', region: 'calkey.region', binning: 'calkey.binning', 'bit depth': 'calkey.bit_depth', gain: 'calkey.gain', offset: 'calkey.offset',
  exposure: 'calkey.exposure', temperature: 'calkey.temperature', 'optical setup': 'calkey.optical_setup', filter: 'calkey.filter',
}
export const wordText = (w: string): string => (WORD_KEYS[w] ? t(WORD_KEYS[w]) : w)

/** Several names in the locale's own list format ("a, b and c"), not glued from pieces. */
export function listText(items: string[]): string {
  const lang = currentLanguage()
  try { return new (Intl as unknown as { ListFormat: new (l: string, o: object) => { format(i: string[]): string } }).ListFormat(lang === 'qps' ? 'en' : lang, { style: 'long', type: 'conjunction' }).format(items) } catch { return items.join(', ') }
}

export interface Cure { control: 'gain' | 'offset' | 'exposure_us'; word: string; value: number }
export interface Step {
  kind: Kind
  state: StateId
  /** The master the recorder will use (or that was used): the library file of a dark or flat, the dark of a flat dark. */
  file: string | null
  entry: LibraryFile | null
  /** How it matches the camera now (ready only). */
  match: 'exact' | 'temperature' | 'short' | null
  /** Why a step that no longer fits does not: the settings (server words) that differ from what the master was taken with. */
  differs: string[]
  /** The one settable control that explains it, with the master's value (gain, offset or exposure), when exactly one thing differs. */
  cure: Cure | null
  /** The plan says none (the person skipped this step, or the planet's default did: `defaulted`). */
  skipped: boolean
  /** Only the profile's default shows this step as skipped (nothing was chosen): the planet's flat. Advice for the screen. */
  defaulted: boolean
  /** Skipped by the default only, and a master that fits exists: the recorder still applies it (only an explicit Skip stops it). */
  stillApplied: boolean
  /** What stops the actions: a run of calibration frames, or a recording. */
  busy: 'run' | 'recording' | null
  /** Why a not-needed or waiting step is so. */
  why: 'no_flat_used' | 'dark_covers_it' | 'needs_flat' | null
  /** The master saved for this camera is not on this drive (a new drive or folder): a calm "not on this drive", with Choose, Take and Skip as before. */
  notOnDrive: boolean
}

export interface LineInput {
  lib: Library | null
  cameraOpen: boolean
  profile: ProfileId
  remembered: Remembered
  /** A dark or flat run is going (`capture.state === 'flats'`): which kind, and whether the frames are in and the master is being saved. */
  run: { kind: Kind; saving: boolean } | null
  recording: boolean
  /** Kinds whose saved master file is not on this drive (`status.darks/flats.not_on_drive`). */
  notOnDrive?: Partial<Record<Kind, boolean>>
}

/** The plan of each step as the library carries it (no plan: the best fit). The planet's flat arrives as `skip` with `defaulted` until Automatic is chosen. */
export function planOf(lib: Library | null): PlanOf {
  const p = lib?.plan
  return { dark: p?.dark ?? 'auto', flat: p?.flat ?? 'auto', flat_dark: p?.flat_dark ?? 'auto' }
}
const chosenFile = (c: PlanChoice): string | null => (typeof c === 'object' ? c.file : null)

const within = (a: number | null | undefined, b: number | null | undefined, frac: number) => a != null && b != null && b > 0 && Math.abs(a - b) / b <= frac

const CURES: Record<string, { control: Cure['control']; read: (k: CalKeyJson) => number | null }> = {
  gain: { control: 'gain', read: (k) => k.gain },
  offset: { control: 'offset', read: (k) => k.offset ?? null },
  exposure: { control: 'exposure_us', read: (k) => k.exposure_us },
}

function cureFor(entry: LibraryFile, differs: string[]): Cure | null {
  if (differs.length !== 1) return null
  const c = CURES[differs[0]]
  const v = c?.read(entry.settings as CalKeyJson)
  return c && v != null ? { control: c.control, word: differs[0], value: v } : null
}

export function stepStates(i: LineInput): Step[] {
  const { lib } = i
  const files = lib?.files ?? []
  const entry = (f: string | null | undefined) => (f ? files.find((x) => x.file === f) ?? null : null)
  const plan = planOf(lib)
  const base = (kind: Kind): Step => ({ kind, state: 'todo', file: null, entry: null, match: null, differs: [], cure: null, skipped: plan[kind] === 'skip' || (plan[kind] === 'auto' && !!lib?.plan?.defaulted.includes(kind)), defaulted: !!lib?.plan?.defaulted.includes(kind) && plan[kind] === 'auto', stillApplied: false, notOnDrive: false, busy: i.recording ? 'recording' : i.run ? 'run' : null, why: null })
  const out: Record<Kind, Step> = { flat: base('flat'), flat_dark: base('flat_dark'), dark: base('dark') }
  if (!i.cameraOpen || !lib) {
    for (const k of KINDS) out[k].state = 'no_camera'
    return KINDS.map((k) => out[k])
  }
  // dark and flat: what the recorder applies under the plan (auto: the best fit)
  for (const kind of ['dark', 'flat'] as const) {
    const s = out[kind]
    const pick = kind === 'dark' ? lib.dark : lib.flat
    const own = chosenFile(plan[kind])
    if (s.skipped) { s.state = 'skipped'; s.stillApplied = s.defaulted && !!pick?.file && APPLIED.includes(pick.match); continue }
    if (pick?.file && APPLIED.includes(pick.match)) { s.state = own ? 'chosen' : 'ready'; s.file = pick.file; s.entry = entry(pick.file); s.match = pick.match as Step['match'] }
    else if (pick?.match === 'pin_not_fitting') {
      // the master the person chose differs from the camera now: nothing is applied (never another one)
      const was = entry(pick.chosen ?? own)
      s.state = 'no_longer_fits'; s.file = was?.file ?? own; s.entry = was; s.differs = pick.differs; s.cure = was ? cureFor(was, pick.differs) : null
    } else if (pick?.match !== 'pin_missing') {
      const was = entry(i.remembered[kind])
      if (was && was.differs.length) { s.state = 'no_longer_fits'; s.file = was.file; s.entry = was; s.differs = was.differs; s.cure = cureFor(was, was.differs) }
    }
  }
  for (const kind of ['dark', 'flat'] as const) if (i.notOnDrive?.[kind] && out[kind].state === 'todo') out[kind].notOnDrive = true
  // the flat dark: a dark at the flat's own exposure, needed only when the flat is long
  const fd = out.flat_dark, flat = out.flat, dark = out.dark
  const flatReady = flat.state === 'ready' || flat.state === 'chosen'
  const imaging = lib.settings?.exposure_us ?? null
  const flatEntry = flatReady ? flat.entry : null
  const fdPick = lib.flat_dark
  if (fd.skipped) fd.state = 'skipped'
  else if (flat.state === 'skipped') { fd.state = 'not_needed'; fd.why = 'no_flat_used' }
  else if (!flatReady) { fd.state = 'after_flat'; fd.why = 'needs_flat' }
  else if (chosenFile(plan.flat_dark) && fdPick?.match !== 'pin_missing') {
    // a flat dark the person chose: the recorder applies it only at the flat's own exposure
    if (fdPick?.file && fdPick.match === 'exact') { fd.state = 'chosen'; fd.file = fdPick.file; fd.entry = entry(fdPick.file); fd.match = 'exact' }
    else { const was = entry(fdPick?.chosen ?? chosenFile(plan.flat_dark)); fd.state = 'no_longer_fits'; fd.file = was?.file ?? null; fd.entry = was; fd.differs = fdPick?.differs ?? []; fd.cure = null }
  } else {
    const d = flatEntry?.flat_dark
    if (d?.file && (d.match === 'exact' || d.match === 'temperature')) { fd.state = 'ready'; fd.file = d.file; fd.entry = entry(d.file); fd.match = d.match as Step['match'] }
    else if (within(flatEntry?.flat_exposure_us, imaging, 0.03) && dark.state === 'ready') { fd.state = 'not_needed'; fd.why = 'dark_covers_it' }
    else fd.state = 'todo'
  }
  // a run in progress
  if (i.run) { out[i.run.kind].state = i.run.saving ? 'saving' : 'taking'; out[i.run.kind].busy = null }
  return KINDS.map((k) => out[k])
}

/** The master of a step is applied to the next recording (ready, the one the person chose, or a fitting one under the planet's advisory skip). */
const uses = (s: Step) => s.state === 'ready' || s.state === 'chosen' || (s.state === 'skipped' && s.stillApplied)

export type Summary =
  | { key: string; params?: Record<string, string | number> }

/** The one sentence at the top of the sheet: what the next recording and its stacks will get. */
export function summary(steps: Step[], recording: boolean): Summary {
  const by = (k: Kind) => steps.find((s) => s.kind === k)!
  const bad = steps.filter((s) => s.state === 'no_longer_fits')
  if (recording) return { key: 'calline.summary_locked' }
  if (bad.length) return { key: 'calline.summary_no_longer_fit', params: { count: bad.length, list: listText([...new Set(bad.flatMap((s) => s.differs))].map(wordText)) } }
  const d = uses(by('dark')), f = uses(by('flat')), fd = uses(by('flat_dark'))
  if (d && f && fd) return { key: 'calline.summary_all' }
  if (d && f) return { key: 'calline.summary_dark_flat' }
  if (d) return { key: 'calline.summary_dark' }
  if (f) return { key: 'calline.summary_flat' }
  return { key: 'calline.summary_none' }
}

/** The Record row's value: one line, a whole phrase per case (the proposal's section 9, with the skipped cases). */
export function rowValue(steps: Step[]): string {
  const by = (k: Kind) => steps.find((s) => s.kind === k)!
  const bad = steps.filter((s) => s.state === 'no_longer_fits')
  if (bad.length) return t('calline.row_value_no_longer_fits', { setting: listText([...new Set(bad.flatMap((s) => s.differs))].map(wordText)) })
  const code = (s: Step) => (s.state === 'ready' || s.state === 'chosen' ? 'r' : s.state === 'skipped' ? 's' : 't')
  const key = ROW_KEYS[code(by('dark')) + code(by('flat'))]
  return t(key)
}
// quoted here, so that `check-i18n` sees every one
const ROW_KEYS: Record<string, string> = {
  rr: 'calline.row_value_ready', rt: 'calline.row_value_dark_flat_todo', tr: 'calline.row_value_flat_dark_todo', tt: 'calline.row_value_todo',
  rs: 'calline.row_value_planet', sr: 'calline.row_value_dark_skipped_flat_ready', ss: 'calline.row_value_both_skipped', ts: 'calline.row_value_todo_flat_skipped', st: 'calline.row_value_dark_skipped_flat_todo',
}

/** What the status-bar message needs: the kinds that no longer fit, the settings that differ, and a signature that changes when they do. */
export function noLongerFit(steps: Step[]): { kinds: Kind[]; words: string[]; sig: string } | null {
  const bad = steps.filter((s) => s.state === 'no_longer_fits')
  if (!bad.length) return null
  const words = [...new Set(bad.flatMap((s) => s.differs))]
  return { kinds: bad.map((s) => s.kind), words, sig: bad.map((s) => `${s.kind}:${s.file}:${s.differs.join('+')}`).join('|') }
}

// ---- Choose: what fits first and why, what does not and what differs ----

export interface Check { word: string; text: string }
export interface Choice { file: LibraryFile; fits: boolean; checks: Check[]; differs: string[]; automatic: boolean }

const ms = (us: number) => t('calline.value_ms', { ms: fmtNumber(us / 1000, { maximumFractionDigits: us < 10000 ? 2 : 0 }) })

/** One master's settings as the small row of "what fits": only what the master was taken with. */
export function checksFor(f: LibraryFile, kind: Kind): Check[] {
  const k = f.settings as CalKeyJson
  const c: Check[] = []
  const add = (word: string, text: string | null) => { if (text != null) c.push({ word, text }) }
  if (kind !== 'flat') add('exposure', k.exposure_us != null ? ms(k.exposure_us) : null)
  if (kind !== 'flat') add('gain', k.gain != null ? fmtNumber(Math.round(k.gain)) : null)
  if (kind !== 'flat') add('offset', k.offset != null ? fmtNumber(Math.round(k.offset)) : null)
  add('region', k.roi ? t('calline.value_region', { width: k.roi[2], height: k.roi[3] }) : t('calline.value_full_frame'))
  add('binning', k.binning != null ? String(k.binning) : null)
  add('bit depth', k.bit16 != null ? t('calline.value_bits', { bits: k.bit16 ? 16 : 8 }) : null)
  if (kind !== 'flat') add('temperature', k.temp_c != null ? t('calline.value_temp', { temp: fmtNumber(Math.round(k.temp_c)) }) : null)
  if (kind === 'flat') { add('optical setup', k.setup ?? null); add('filter', k.filter ?? null) }
  return c
}

/**
 * The masters of one kind for the Choose list, the ones that fit these settings first (the automatic pick on top, then the newest, as the library
 * is sorted), then the ones that do not, each with what differs. A dark that differs only in temperature fits (it is applied). A flat dark fits
 * when everything but the exposure matches and its exposure is the flat's own within 3 percent.
 */
export function choices(lib: Library | null, kind: Kind, flatFile: string | null): Choice[] {
  if (!lib) return []
  const flatEntry = flatFile ? lib.files.find((x) => x.file === flatFile) ?? null : null
  // the server names the nearest master even when it is never applied: only an exact one (or a dark that differs in temperature) is the automatic pick
  const applied = (p: { file: string | null; match: string } | null | undefined) => (p?.file && APPLIED.includes(p.match) ? p.file : null)
  const pick = kind === 'dark' ? applied(lib.dark) : kind === 'flat' ? applied(lib.flat) : applied(flatEntry?.flat_dark)
  const list = lib.files.filter((f) => (kind === 'flat' ? f.kind === 'flat' : f.kind === 'dark'))
  const rows = list.map((f): Choice => {
    let differs = f.differs.filter((w) => !(kind !== 'flat' && w === 'temperature') && !(kind === 'dark' && f.short_exposure && w === 'exposure'))
    if (kind === 'flat_dark') {
      differs = differs.filter((w) => w !== 'exposure')
      const own = f.flat_for != null && f.flat_for === flatFile
      if (!own && !within(f.settings.exposure_us, flatEntry?.flat_exposure_us, 0.03)) differs = ['exposure', ...differs]
    }
    return { file: f, fits: differs.length === 0, checks: checksFor(f, kind), differs, automatic: f.file === pick }
  })
  const fits = rows.filter((r) => r.fits).sort((a, b) => Number(b.automatic) - Number(a.automatic))
  return [...fits, ...rows.filter((r) => !r.fits)]
}

// ---- small helpers the sheet shares ----

/** A master's name without its folder and suffix. */
export const baseName = (p: string) => p.split('/').slice(-1)[0].replace(/(_master\.fits|\.ser)$/, '')

/** A duration in plain words: seconds up to two minutes, minutes after. */
export function durationText(secs: number): string {
  const s = Math.max(0, Math.round(secs))
  return s < 120 ? t('calline.duration_s', { s }) : t('calline.duration_min', { m: Math.round(s / 60) })
}

// ---- the dark of an uncooled camera: only its temperature differs ----

/**
 * The live dark, as the overlay and the Camera tab's line say it: `applied` and the tone, with the temperature difference stated when the camera has no
 * cooler and temperature is the ONLY thing that differs (an uncooled sensor warms while it records: expected, the dark is applied as before). A cooled
 * camera, and any other difference, stays a mismatch. `delta` is the camera minus the master, rounded, never 0 here (the server's tolerance is 3 C).
 */
export interface DarkView { tone: 'ok' | 'warn' | 'muted'; word: 'applied' | 'mismatch' | 'none'; temp: { then: number; now: number; delta: number } | null }
export function darkView(status: Status | null | undefined): DarkView {
  const d = status?.darks
  if (!d?.applied) return { tone: 'muted', word: 'none', temp: null }
  if (d.matches_camera) return { tone: 'ok', word: 'applied', temp: null }
  const cam = status?.camera
  const now = cam?.temperature_c
  if (cam && !cam.cooler?.available && d.differs.length === 1 && d.differs[0] === 'temperature' && d.temp_c != null && now != null) {
    return { tone: 'ok', word: 'applied', temp: { then: d.temp_c, now, delta: Math.round(now - d.temp_c) } }
  }
  return { tone: 'warn', word: 'mismatch', temp: null }
}
/** "4 °C warmer than the dark": the stated difference, whole phrase per direction. */
export const darkDeltaText = (delta: number) => t(delta < 0 ? 'calline.dark_colder' : 'calline.dark_warmer', { delta: fmtNumber(Math.abs(delta)) })
