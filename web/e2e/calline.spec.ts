import { expect, test } from '@playwright/test'
import type { Library, LibraryFile } from '../src/components/CalibrationModal'
import { choices, isSkipped, noLongerFit, stepStates, summary, LineInput, Step } from '../src/calline'

// The line of boxes without a browser: the state of each step from (library, profile, what the person skipped, what fitted before, what runs).

const KEY = { camera: 'Sim', roi: null, exposure_us: 2000, gain: 100, offset: 10, bit16: true, temp_c: 20, setup: null, binning: 1, filter: null }
const file = (over: Partial<LibraryFile> & { file: string; kind: 'dark' | 'flat' }): LibraryFile => ({
  written_utc: '2026-12-10T10:00:00Z', frames: 30, master: 'x', settings: { ...KEY }, differs: [], matches: true, chosen: false, in_live_view: false, ...over,
})
const lib = (files: LibraryFile[], dark: string | null, flat: string | null, now = KEY): Library => ({
  camera: 'Sim', settings: now, files,
  dark: dark ? { file: dark, match: 'exact', differs: [] } : { file: null, match: 'none', differs: [] },
  flat: flat ? { file: flat, match: 'exact', differs: [] } : { file: null, match: 'none', differs: [] },
})
const input = (l: Library | null, over: Partial<LineInput> = {}): LineInput => ({ lib: l, cameraOpen: true, profile: 'sun_ha', skips: {}, remembered: {}, run: null, recording: false, ...over })
const by = (steps: Step[], k: string) => steps.find((s) => s.kind === k)!

const dark = file({ file: 'calibration/Sim/darks/d1', kind: 'dark' })
const flatFd = file({ file: 'calibration/Sim/flats/f1', kind: 'flat', flat_exposure_us: 3_690_000, flat_dark: { file: 'calibration/Sim/darks/fd1', match: 'exact', differs: [] } })
const flatNear = file({ file: 'calibration/Sim/flats/f2', kind: 'flat', flat_exposure_us: 2010, flat_dark: { file: null, match: 'none', differs: [] } })

test('the steps are in the order you do them: flat, flat dark, dark', () => {
  const s = stepStates(input(lib([], null, null)))
  expect(s.map((x) => x.kind)).toEqual(['flat', 'flat_dark', 'dark'])
})

test('nothing in the library: flat and dark are to do, the flat dark waits for the flat', () => {
  const s = stepStates(input(lib([], null, null)))
  expect(by(s, 'flat').state).toBe('todo')
  expect(by(s, 'dark').state).toBe('todo')
  expect(by(s, 'flat_dark').state).toBe('after_flat')
  expect(summary(s, false).key).toBe('calline.summary_none')
})

test('no camera: every step says so', () => {
  const s = stepStates(input(null, { cameraOpen: false }))
  expect(s.every((x) => x.state === 'no_camera')).toBe(true)
})

test('a dark and a flat that fit are ready, and the flat dark that goes with the flat counts', () => {
  const s = stepStates(input(lib([dark, flatFd, file({ file: 'calibration/Sim/darks/fd1', kind: 'dark', flat_for: 'calibration/Sim/flats/f1' })], dark.file, flatFd.file)))
  expect(by(s, 'dark').state).toBe('ready')
  expect(by(s, 'flat').state).toBe('ready')
  expect(by(s, 'flat_dark').state).toBe('ready')
  expect(summary(s, false).key).toBe('calline.summary_all')
})

test('a flat taken at the imaging exposure needs no flat dark: the dark covers it', () => {
  const s = stepStates(input(lib([dark, flatNear], dark.file, flatNear.file)))
  expect(by(s, 'flat_dark').state).toBe('not_needed')
  expect(by(s, 'flat_dark').why).toBe('dark_covers_it')
  expect(summary(s, false).key).toBe('calline.summary_dark_flat')
})

test('a long flat without its dark leaves the flat dark to do', () => {
  const longFlat = file({ ...flatFd, flat_dark: { file: null, match: 'none', differs: [] } })
  const s = stepStates(input(lib([dark, longFlat], dark.file, longFlat.file)))
  expect(by(s, 'flat_dark').state).toBe('todo')
})

test('skipping the flat makes the flat dark not needed; a flat that fits is still applied in stage 1 and the step says so', () => {
  const l = lib([dark, flatNear], dark.file, flatNear.file)
  const s = stepStates(input(l, { skips: { flat: 'skip' } }))
  expect(by(s, 'flat').state).toBe('skipped')
  expect(by(s, 'flat').stillApplied).toBe(true)
  expect(by(s, 'flat_dark').state).toBe('not_needed')
  expect(by(s, 'flat_dark').why).toBe('no_flat_used')
  const none = stepStates(input(lib([dark], dark.file, null), { skips: { flat: 'skip' } }))
  expect(by(none, 'flat').stillApplied).toBe(false)
  expect(summary(none, false).key).toBe('calline.summary_dark')
})

test('the planet starts with its flat skipped, and one tap undoes it', () => {
  expect(isSkipped('planet', 'flat', {})).toBe(true)
  expect(isSkipped('planet', 'flat', { flat: 'use' })).toBe(false)
  expect(isSkipped('planet', 'dark', {})).toBe(false)
  expect(isSkipped('sun_ha', 'flat', {})).toBe(false)
  const s = stepStates(input(lib([dark], dark.file, null), { profile: 'planet' }))
  expect(by(s, 'flat').state).toBe('skipped')
  expect(by(s, 'flat_dark').state).toBe('not_needed')
  expect(by(s, 'dark').state).toBe('ready')
})

test('a step that fitted and no longer does says what differs and offers the one setting that explains it', () => {
  const was = file({ file: 'calibration/Sim/darks/d1', kind: 'dark', differs: ['gain'], matches: false })
  const l = lib([was], null, null, { ...KEY, gain: 120 })
  const s = stepStates(input(l, { remembered: { dark: was.file } }))
  const d = by(s, 'dark')
  expect(d.state).toBe('no_longer_fits')
  expect(d.differs).toEqual(['gain'])
  expect(d.cure).toEqual({ control: 'gain', word: 'gain', value: 100 })
  expect(noLongerFit(s)).toMatchObject({ kinds: ['dark'], words: ['gain'] })
  expect(summary(s, false).key).toBe('calline.summary_no_longer_fit')
})

test('two differences have no single cure, and a step that never fitted is only to do (never a message)', () => {
  const was = file({ file: 'calibration/Sim/darks/d1', kind: 'dark', differs: ['gain', 'exposure'], matches: false })
  const l = lib([was], null, null, { ...KEY, gain: 120, exposure_us: 5000 })
  expect(by(stepStates(input(l, { remembered: { dark: was.file } })), 'dark').cure).toBeNull()
  const never = stepStates(input(l))
  expect(by(never, 'dark').state).toBe('todo')
  expect(noLongerFit(never)).toBeNull()
})

test('a recording locks the actions but keeps what each step says; a run shows taking, then saving', () => {
  const l = lib([dark], dark.file, null)
  const rec = stepStates(input(l, { recording: true }))
  expect(rec.every((x) => x.busy === 'recording')).toBe(true)
  expect(by(rec, 'dark').state).toBe('ready')
  expect(summary(rec, true).key).toBe('calline.summary_locked')
  const taking = stepStates(input(l, { run: { kind: 'flat', saving: false } }))
  expect(by(taking, 'flat').state).toBe('taking')
  expect(by(taking, 'dark').busy).toBe('run')
  expect(by(stepStates(input(l, { run: { kind: 'flat', saving: true } })), 'flat').state).toBe('saving')
})

test('Choose lists what fits first (the automatic pick on top), then what does not, with what differs', () => {
  const other = file({ file: 'calibration/Sim/darks/d0', kind: 'dark', written_utc: '2026-12-01T10:00:00Z' })
  const bad = file({ file: 'calibration/Sim/darks/d9', kind: 'dark', differs: ['gain', 'exposure'], matches: false })
  const hot = file({ file: 'calibration/Sim/darks/d5', kind: 'dark', differs: ['temperature'], matches: false })
  const rows = choices(lib([bad, other, dark, hot], dark.file, null), 'dark', null)
  expect(rows.map((r) => [r.file.file.split('/').pop(), r.fits])).toEqual([['d1', true], ['d0', true], ['d5', true], ['d9', false]])
  expect(rows[0].automatic).toBe(true)
  expect(rows[3].differs).toEqual(['gain', 'exposure'])
  expect(rows[0].checks.map((c) => c.word)).toContain('exposure')
})

test('the styles of the line use theme tokens only, so the day and the red night theme reach them', async () => {
  const fs = await import('node:fs')
  const css = fs.readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8')
  const at = css.indexOf('Darks and flats: the line of boxes')
  expect(at).toBeGreaterThan(0)
  const mine = css.slice(at).split('\n').filter((l) => !l.trim().startsWith('/*')).join('\n')
  expect(mine.match(/#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(/g) ?? []).toEqual([])
})

test('a nearest master that is never applied is listed as not fitting and is not the automatic pick', () => {
  const near = file({ file: 'calibration/Sim/darks/d7', kind: 'dark', differs: ['gain'], matches: false })
  const l: Library = { ...lib([near], null, null), dark: { file: near.file, match: 'nearest', differs: ['gain'] } }
  const rows = choices(l, 'dark', null)
  expect(rows.map((r) => [r.fits, r.automatic])).toEqual([[false, false]])
})
