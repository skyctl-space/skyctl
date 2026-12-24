import { expect, Page, test } from '@playwright/test'
import type { Status } from '../src/api'
import { flipTimeline, newMemory, remember, stripLabel, searchText, framingMarker, DONE_SHOW_MS, FAILED_AUTOHIDE_MS, MARKER_SHOW_MS, FlipMemory } from '../src/flipTimeline'
import { resetSimulators, stopCapture } from './reset'
import { formatTime } from '../src/timeofday'

// The meridian flip as six milestones: a strip over the picture and, behind a tap on it, the list in a card. The derivation is plain TypeScript and is
// tested without a browser; the screen is tested against the simulators, with the flip phases that the simulators do not reach by themselves
// (the search for the Sun, a flip that gave up) put in the status as other specs do.

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Patch = (s: any) => void
const NOW = Date.UTC(2026, 11, 13, 10, 0, 0)

/** A status with only what the derivation reads. */
function status(over: Record<string, unknown> = {}): Status {
  return {
    profile: 'sun_ha',
    capture: { state: 'idle' },
    guiding: { state: 'off' },
    flip: null,
    last_flip: null,
    flip_target: { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: -0.1, minutes_to_meridian: 10, rate: 'solar' },
    auto_flip: { enabled: true, record_min: 5, flip_min: 1, stage: 'waiting', message: '', resume_pending: false },
    ...over,
  } as unknown as Status
}
const search = (look: number) => ({ look, of: 90, step_deg: 0.35, radius_deg: 1.8, radius_deg_now: 0.8, offsets: Array.from({ length: 90 }, (_, i) => [Math.cos(i) * 0.7, Math.sin(i) * 0.7] as [number, number]) })
const running = (phase: string, extra: Record<string, unknown> = {}) => status({ flip: { phase, elapsed_s: 42, detail: '', auto: true, guiding_was_on: false, search: null, ...extra }, auto_flip: { enabled: true, record_min: 5, flip_min: 1, stage: 'flipping', message: '', resume_pending: false }, flip_target: { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.05, minutes_to_meridian: -3, rate: 'solar' } })
const afterwards = { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false }
const states = (t: NonNullable<ReturnType<typeof flipTimeline>>) => t.steps.map((s) => s.state).join(',')

test.describe('the milestones of a flip, from the status', () => {
  test('before the position is saved the first one is current, and the strip says how long it is to it', () => {
    const t = flipTimeline(status(), newMemory(), NOW)!
    expect(t.view).toBe('armed')
    expect(t.current).toBe(0)
    expect(states(t)).toBe('now,todo,todo,todo,todo,todo')
    expect(t.words).toBe('Saves position in 5 min')
    expect(t.elapsed_s).toBeNull()
    expect(t.steps.map((s) => s.title)).toEqual(['Armed', 'Framing recorded', 'Turning over', 'Finding the Sun', 'Centring', 'Done'])
    expect(t.steps[0].time).toBeNull()
    expect(t.steps[1].time).not.toBeNull() // planned times are shown from the start
    expect(t.steps[2].time).not.toBeNull()
    expect(t.steps[3].time).toBeNull() // later rows have none until they are reached
  })

  test('not shown when the meridian is far off, when the flip is off, or without a site', () => {
    expect(flipTimeline(status({ flip_target: { ...status().flip_target, minutes_to_meridian: 90 } }), newMemory(), NOW)).toBeNull()
    expect(flipTimeline(status({ auto_flip: { enabled: false, record_min: 5, flip_min: 1, stage: 'off', message: '', resume_pending: false } }), newMemory(), NOW)).toBeNull()
    expect(flipTimeline(status({ flip_target: null }), newMemory(), NOW)).toBeNull()
    // switched on after the meridian with nothing recorded: there is no flip this time
    expect(flipTimeline(status({ auto_flip: { enabled: true, record_min: 5, flip_min: 1, stage: 'late', message: '', resume_pending: false }, flip_target: { ...status().flip_target, minutes_to_meridian: -30 } }), newMemory(), NOW)).toBeNull()
  })

  test('past the meridian with the message empty and the stage still waiting the overlay stays, and its header names the flip', () => {
    const past = status({ flip_target: { ...status().flip_target, minutes_to_meridian: -0.3 } })
    const t = flipTimeline(past, newMemory(), NOW)!
    expect(t).not.toBeNull()
    expect(t.view).toBe('armed')
    expect(t.current).toBe(2)
    expect(t.head).toBe('Flip in 1 min')
    expect(flipTimeline(status({ flip_target: { ...status().flip_target, minutes_to_meridian: -3 } }), newMemory(), NOW)!.head).toBe('Flip starting')
    expect(flipTimeline(status(), newMemory(), NOW)!.head).toBe('Flip in 11 min')
  })

  test('the steps follow the clock the server says, and say so when the mount and the Sun differ by more than a minute', () => {
    const base = status().auto_flip as Record<string, unknown>
    const mount = status({ auto_flip: { ...base, clock: 'mount', mount_min: 6, sun_min: 3.2 }, flip_target: { ...status().flip_target, minutes_to_meridian: 3.2 } })
    const t = flipTimeline(mount, newMemory(), NOW)!
    expect(t.steps[1].time).toBe(formatTime(new Date(NOW + (6 - 5) * 60_000))) // the mount's six minutes, not the Sun's 3.2
    expect(t.steps[2].note).toBe("The flip follows the mount's own meridian, which is 2.8 min away from the Sun's. The times here are the mount's.")
    const sun = flipTimeline(status({ auto_flip: { ...base, clock: 'sun', mount_min: 6, sun_min: 3.2 } }), newMemory(), NOW)!
    expect(sun.steps[2].note).toBe("The flip follows the Sun's meridian; the mount's own is 2.8 min away from it.")
    const near = flipTimeline(status({ auto_flip: { ...base, clock: 'mount', mount_min: 10.4, sun_min: 10 } }), newMemory(), NOW)!
    expect(near.steps[2].note).toBeUndefined() // within a minute: nothing to say
    expect(flipTimeline(status(), newMemory(), NOW)!.steps[2].note).toBeUndefined() // an older server: as before
  })

  test('once the position is saved the Sun crossing is next, then the flip start', () => {
    const rec = status({ auto_flip: { enabled: true, record_min: 5, flip_min: 1, stage: 'recorded', message: '', resume_pending: false }, last_flip: { pre: { unix: NOW / 1000 - 60 } }, flip_target: { ...status().flip_target, minutes_to_meridian: 4 } })
    let t = flipTimeline(rec, newMemory(), NOW)!
    expect(states(t)).toBe('done,now,todo,todo,todo,todo')
    expect(t.words).toBe('Sun crosses in 4 min')
    t = flipTimeline({ ...rec, flip_target: { ...rec.flip_target!, minutes_to_meridian: -0.2 } } as Status, newMemory(), NOW)!
    expect(states(t)).toBe('done,done,now,todo,todo,todo')
    expect(t.words).toBe('Flip starts in 1 min')
  })

  test('the phases of a running flip map to the steps', () => {
    const at = (phase: string, extra = {}) => flipTimeline(running(phase, extra), remember(newMemory(), running(phase, extra), NOW, true), NOW)!
    expect(states(at('slewing'))).toBe('done,done,now,todo,todo,todo')
    expect(at('slewing').words).toBe('Turning over')
    expect(at('slewing').elapsed_s).toBe(42)
    expect(stripLabel(at('slewing'), false)).toBe('Meridian flip, step 3 of 6, turning over, 0:42. Open the steps')
    expect(at('settling').current).toBe(3)
    const s = at('searching', { search: search(7) })
    expect(s.current).toBe(3)
    expect(s.tone).toBe('info') // looking is the normal way now: only a cloud or a question warns
    expect(s.words).toBe('Searching, step 7 of 90')
    expect(s.search?.look).toBe(7)
    for (const p of ['centring', 'recalibrating', 're-centring']) expect(at(p).current).toBe(4)
    expect(states(at('centring'))).toBe('done,done,done,done,now,todo')
    expect(at('centring').words).toBe('Re-framing')
    expect(at('re-centring').words).toBe('Re-framing')
  })

  test('the guiding line shows only when the flip started with guiding on, and the last row follows the recording', () => {
    const plain = flipTimeline(running('centring'), remember(newMemory(), running('centring'), NOW, true), NOW)!
    expect(plain.steps[4].sub).toBeUndefined()
    expect(plain.steps[5].title).toBe('Done')
    expect(plain.steps[5].why).toBe('The mount is on the other side and the Sun is in the picture again.')
    const g = running('centring', { guiding_was_on: true })
    const withG = flipTimeline(g, remember(newMemory(), g, NOW, true), NOW)!
    expect(withG.steps[4].sub).toBe('Guiding is calibrated again if it was on')
    const rec = { ...running('centring'), capture: { state: 'bursts' } } as Status
    const t = flipTimeline(rec, remember(newMemory(), rec, NOW, true), NOW)!
    expect(t.steps[5].title).toBe('Done')
    expect(t.steps[5].why).toMatch(/^A few seconds after the flip/)
  })

  test('a flip that ends well stays 30 s, a recording that resumes keeps it longer; a failed one stays', () => {
    let m: FlipMemory = remember(newMemory(), { ...running('centring'), capture: { state: 'bursts' } } as Status, NOW, true)
    const ok = status({ last_flip: { result: 'done: centred', finished_unix: NOW / 1000, total_s: 80 }, auto_flip: { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: true } })
    m = remember(m, ok, NOW, false)
    const t = flipTimeline(ok, m, NOW + 5000)!
    expect(t.view).toBe('done')
    expect(states(t)).toBe('done,done,done,done,done,now') // the recording has not resumed yet
    expect(t.words).toBe('Resuming the recording')
    expect(t.tone).toBe('ok')
    const resumed = status({ last_flip: ok.last_flip, auto_flip: { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false } })
    const d = flipTimeline(resumed, m, NOW + 5000)!
    expect(states(d)).toBe('done,done,done,done,done,done')
    expect(d.elapsed_s).toBe(80)
    expect(flipTimeline(resumed, m, NOW + DONE_SHOW_MS + 1000)).toBeNull()
    const bad = status({ last_flip: { result: 'the Sun was not found within 1.8 degrees of where the flip aimed (90 looks)', ended_in: 'searching', finished_unix: NOW / 1000, total_s: 300 } })
    const fail = flipTimeline(bad, { ...newMemory(), finishedAt: NOW }, NOW + 60_000)!
    expect(fail.view).toBe('failed')
    expect(fail.tone).toBe('bad')
    expect(states(fail)).toBe('done,done,done,failed,todo,todo')
    expect(fail.result).toMatch(/^The Sun was not found within 1.8 degrees/)
  })

  test('a pill that says the flip did not finish does not stay for ever: it clears when the target is held, and after two minutes unless it needs the person', () => {
    const bad = { result: 'the Sun is not in view any more', ended_in: 'centring', finished_unix: NOW / 1000, total_s: 600 }
    const m = { ...newMemory(), finishedAt: NOW, recording: true }
    const held = status({ last_flip: bad, guiding: { state: 'guiding', error_px: 21.8 }, capture: { state: 'bursts', paused: false } })
    expect(flipTimeline(status({ last_flip: bad }), m, NOW + 10_000)?.view).toBe('failed')
    // guiding holds it (21.8 px) and the recording runs again, whatever started them: the pill goes
    expect(flipTimeline(held, m, NOW + 10_000)?.view).not.toBe('failed')
    // guiding holds it but the recording that was running has not come back: it stays
    expect(flipTimeline(status({ last_flip: bad, guiding: { state: 'guiding', error_px: 21.8 }, capture: { state: 'idle' } }), m, NOW + 10_000)?.view).toBe('failed')
    // guiding far from the framing is not holding it
    expect(flipTimeline(status({ last_flip: bad, guiding: { state: 'guiding', error_px: 300 }, capture: { state: 'bursts' } }), m, NOW + 10_000)?.view).toBe('failed')
    // two minutes later it is gone, but not while a recording is paused for the flip or the flip asks something
    expect(flipTimeline(status({ last_flip: bad }), m, NOW + FAILED_AUTOHIDE_MS + 1000)?.view).not.toBe('failed')
    expect(flipTimeline(status({ last_flip: bad, capture: { state: 'idle', paused: true, paused_reason: 'paused for the meridian flip' } }), m, NOW + 3600_000)?.view).toBe('failed')
    expect(flipTimeline(status({ last_flip: bad, flip_help: { reason: 'search_failed', since_unix: NOW / 1000, deadline_unix: null, actions: ['resume', 'abort'], recording_paused: true } }), m, NOW + 3600_000)?.view).toBe('needs')
    expect(flipTimeline(status({ last_flip: bad, flip_ask: { px: 80, dx: 60, dy: -50, tolerance_px: 30, remaining_s: 40 } }), m, NOW + 3600_000)?.view).toBe('failed')
  })

  test('a page that loads after an old flip does not show it, and a failed one is shown for two minutes, longer only when it needs the person', () => {
    const old = status({ last_flip: { result: 'done: centred', finished_unix: NOW / 1000 - 3600, total_s: 80 }, auto_flip: afterwards })
    expect(flipTimeline(old, remember(newMemory(), old, NOW, true), NOW)).toBeNull()
    const bad = status({ last_flip: { result: 'the mount disconnected', ended_in: 'slewing', finished_unix: NOW / 1000 - 600, total_s: 20 }, auto_flip: afterwards })
    expect(flipTimeline(bad, remember(newMemory(), bad, NOW, true), NOW)).toBeNull() // ten minutes ago and nothing waits for the person: gone
    const recent = status({ last_flip: { result: 'the mount disconnected', ended_in: 'slewing', finished_unix: NOW / 1000 - 60, total_s: 20 }, auto_flip: afterwards })
    expect(flipTimeline(recent, remember(newMemory(), recent, NOW, true), NOW)?.view).toBe('failed')
    const ancient = status({ last_flip: { result: 'the mount disconnected', ended_in: 'slewing', finished_unix: NOW / 1000 - 5 * 3600, total_s: 20 }, auto_flip: afterwards })
    expect(flipTimeline(ancient, remember(newMemory(), ancient, NOW, true), NOW)).toBeNull()
  })

  test('the words follow the profile, and a stopped flip says so', () => {
    const moon = { ...status(), profile: 'moon' } as unknown as Status
    expect(flipTimeline(moon, newMemory(), NOW)?.steps[3].title).toBe('Finding the Moon')
    const m = remember(newMemory(), running('searching'), NOW, true)
    const stopped = status({ last_flip: { result: 'cancelled: stopped', pre: {} } })
    const t = flipTimeline(stopped, remember(m, stopped, NOW, false), NOW)!
    expect(t.view).toBe('failed')
    expect(t.words).toBe('Flip stopped')
    expect(states(t)).toBe('done,done,done,failed,todo,todo')
    expect(t.result).toBe('You stopped the flip (stopped).')
  })

  test('the ring for the framing: only for a flip that gave up, until guiding starts, the object is back, or half an hour has passed', () => {
    const framing = { x: 900, y: 300, frame_w: 1280, frame_h: 960, turned_over: true }
    const base = (over: Record<string, unknown> = {}) => status({ camera: { width: 1280, height: 960 }, sun: { pos: { x: 640, y: 480 }, radius: 300 }, last_flip: { result: 'the Sun was not found', ended_in: 'searching', framing }, ...over })
    expect(framingMarker(base(), NOW, NOW + 60_000)).toEqual({ x: 900, y: 300, w: 1280, h: 960 })
    expect(framingMarker(base(), null, NOW)).toBeNull() // no flip ended
    expect(framingMarker(base(), NOW, NOW + MARKER_SHOW_MS + 1)).toBeNull()
    expect(framingMarker(base({ guiding: { state: 'guiding' } }), NOW, NOW + 1000)).toBeNull()
    expect(framingMarker(base({ sun: { pos: { x: 900 + 50, y: 300 }, radius: 300 } }), NOW, NOW + 1000)).toBeNull() // within 8 percent of the short side (77 px)
    expect(framingMarker(base({ sun: { pos: { x: 900 + 120, y: 300 }, radius: 300 } }), NOW, NOW + 1000)).not.toBeNull()
    expect(framingMarker(base({ camera: { width: 640, height: 480 } }), NOW, NOW + 1000)).toBeNull() // another frame size
    expect(framingMarker(base({ last_flip: { framing: { ...framing, x: 1500 } } }), NOW, NOW + 1000)).toBeNull() // outside the picture: no ring
    expect(framingMarker(base({ last_flip: { framing: null } }), NOW, NOW + 1000)).toBeNull() // an older flip has none
  })

  test('the search text says the real numbers', () => {
    expect(searchText(search(7))).toBe('Step 7 of 90, 0.8 degrees from the aim')
  })
})

// --- on the screen ------------------------------------------------------------------------------------------------------------------------------

/** What the page is told, patched on the way: the server's own status with the flip put in. */
async function patchStatusLive(page: Page, patch: { fn: Patch }) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch.fn(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}
const runningPatch = (phase: string, extra: Record<string, unknown> = {}): Patch => (s) => {
  s.flip = { phase, elapsed_s: 42, detail: '', auto: true, guiding_was_on: false, search: null, ...extra }
  s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.05, minutes_to_meridian: -3, rate: 'solar' }
  s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'flipping', message: '', resume_pending: false }
  s.flip_abortable = true
}
const pausedForFlip: Patch = (s) => { s.capture = { ...s.capture, state: 'bursts', paused: true, paused_reason: 'paused for the meridian flip', burst: 108, bursts_total: 240 } }
const needsPatch = (reason: string, actions: string[], extra: Record<string, unknown> = {}): Patch => {
  // the times are fixed when the patch is made, as the server's are: it is applied to EVERY status, and the pill knows one ask from the next by `since_unix`
  const since = Date.now() / 1000 - 20
  return (s) => {
    s.flip = null
    s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.2, minutes_to_meridian: -12, rate: 'solar' }
    s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false }
    s.last_flip = { result: 'the Sun was not found', ended_in: reason === 'not_turned_over' ? 'slewing' : 'searching', finished_unix: since, total_s: 300 }
    s.flip_help = { reason, since_unix: since, deadline_unix: reason === 'not_turned_over' ? since + 260 : null, actions, recording_paused: true, ...extra }
    s.flip_abortable = true
    pausedForFlip(s)
  }
}
const tab = (page: Page, name: string) => page.getByRole('tab', { name: new RegExp('^' + name) }).click()
/** Records the answers the page sends to the flip. */
async function answers(page: Page): Promise<Record<string, unknown>[]> {
  const got: Record<string, unknown>[] = []
  await page.route('**/api/mount/flip/answer', (route) => { got.push(route.request().postDataJSON()); return route.fulfill({ json: {} }) })
  return got
}

test.describe('the flip timeline on the screen', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  test.afterEach(async ({ page }) => { await page.unrouteAll(); await page.request.put('/api/mount/autoflip', { data: { enabled: false, record_min: 5, flip_min: 1 } }); await stopCapture(page) })

  test('an armed automatic flip near the meridian shows the pill, a tap opens the steps on the Aim tab, and a far one shows nothing', async ({ page }) => {
    // the flip follows the mount's own meridian when it is known, the Sun's otherwise (the status says which): move the site until THAT one is three hours, then twelve minutes away
    type St = { auto_flip?: { enabled: boolean; clock?: string; sun_min?: number | null; mount_min?: number | null } }
    const clockMin = async () => { const a = ((await (await page.request.get('/api/status')).json()) as St).auto_flip; return a?.enabled ? (a.clock === 'mount' ? a.mount_min : a.sun_min) : null }
    const wrap = (l: number) => ((((l + 180) % 360) + 360) % 360) - 180
    await page.request.put('/api/site', { data: { latitude: 40, longitude: 0 } })
    await page.request.put('/api/mount/autoflip', { data: { enabled: true, record_min: 5, flip_min: 1 } })
    await expect.poll(clockMin).not.toBeNull()
    const m0 = (await clockMin())!
    // a flip switched on past the crossing is judged late for that crossing: switch it off, move the site, and switch it on again
    await page.request.put('/api/mount/autoflip', { data: { enabled: false, record_min: 5, flip_min: 1 } })
    await page.request.put('/api/site', { data: { latitude: 40, longitude: wrap((m0 - 180) / 4) } }) // three hours away
    await page.request.put('/api/mount/autoflip', { data: { enabled: true, record_min: 5, flip_min: 1 } })
    await expect.poll(async () => { const m = await clockMin(); return m != null && m > 120 }).toBe(true)
    await page.goto('/')
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).auto_flip?.enabled).toBe(true)
    await expect(page.getByTestId('flip-strip')).toHaveCount(0) // absent, not greyed
    await page.request.put('/api/site', { data: { latitude: 40, longitude: wrap((m0 - 12) / 4) } }) // twelve minutes away
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toBeVisible({ timeout: 10_000 })
    await expect(strip).toContainText(/Flip in \d+ min/)
    await expect(strip.getByTestId('flip-strip-open')).toHaveAttribute('aria-label', /^Meridian flip, step 1 of 6, saves position in \d+ min\. Open the steps$/)
    expect((await strip.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    // a tap on the pill from any tab opens the Aim tab at the six steps (no card over the picture)
    await strip.getByTestId('flip-strip-open').click()
    await expect(page.getByRole('tab', { name: /^Aim/ })).toHaveAttribute('aria-selected', 'true')
    const card = page.getByTestId('flip-card')
    await expect(card).toBeVisible()
    await expect(card.getByRole('listitem')).toHaveCount(6)
    await expect(card.locator('li[aria-current="step"]')).toContainText('Armed')
    await expect(card.getByRole('button', { name: 'STOP' })).toHaveCount(0) // nothing moves yet
    await expect(card.getByTestId('flip-you')).toContainText('nothing')
    await expect(card.getByTestId('flip-jump-note')).toContainText('No jump known yet')
    await expect(card.getByRole('button', { name: 'Abort flip' })).toBeVisible()
    // the flip settings are still there, with the cloud patience
    await page.locator('summary', { hasText: 'Meridian flip' }).first().click()
    await page.getByText('Automatic flip and turning').click()
    await expect(page.getByTestId('flip-patience')).toContainText('Cloud patience')
  })

  test('the pill follows the phases with the time, the tone and a label for a screen reader; the steps and the search are on the Aim tab', async ({ page }) => {
    const patch = { fn: runningPatch('slewing') }
    await patchStatusLive(page, patch)
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toHaveAttribute('data-step', '3')
    await expect(strip.getByTestId('flip-strip-open')).toHaveAttribute('aria-label', 'Meridian flip, step 3 of 6, turning over, 0:42. Open the steps')
    await expect(strip).toContainText('Flipping')
    await expect(strip).toContainText('0:42')
    patch.fn = runningPatch('searching', { search: search(7), can_pause_search: true })
    await expect(strip).toHaveAttribute('data-step', '4', { timeout: 10_000 })
    await expect(strip).toContainText('Finding the Sun')
    await expect(strip).toHaveCSS('border-top-color', /./)
    patch.fn = runningPatch('centring', { guiding_was_on: true, error_px: 84 })
    await expect(strip).toHaveAttribute('data-step', '5', { timeout: 10_000 })
    await expect(strip).toContainText('Centring')
    await expect(strip).toContainText('84 px')
    await strip.getByTestId('flip-strip-open').click()
    const card = page.getByTestId('flip-card')
    await expect(card.locator('li[data-step="centre"]')).toContainText('Guiding is calibrated again if it was on')
    await expect(card.locator('li[data-step="start"] .sr-only')).toContainText('Done')
    await expect(card.locator('li[data-step="resume"] .sr-only')).toContainText('Not yet')
    await expect(card.getByTestId('flip-you')).toContainText('nothing')
    await expect(card.getByRole('link', { name: 'Read more' })).toHaveAttribute('href', 'https://github.com/skyctl-space/skyctl/blob/main/docs/guide/aim.md#meridian-flip')
  })

  test('the search map and the pause control show while it looks; Pause the search sends its answer', async ({ page }) => {
    const sent = await answers(page)
    await patchStatusLive(page, { fn: runningPatch('searching', { search: search(7), can_pause_search: true }) })
    await page.goto('/')
    await tab(page, 'Aim')
    const card = page.getByTestId('flip-card')
    const map = card.getByTestId('flip-search-map')
    await expect(map).toBeVisible()
    await expect(map).toHaveAttribute('aria-hidden', 'true')
    await expect(card.getByTestId('flip-search-text')).toHaveText('Step 7 of 90, 0.8 degrees from the aim')
    await expect(card.getByTestId('flip-you')).toContainText('It can take a few minutes')
    await card.getByRole('button', { name: 'Pause the search' }).click()
    await expect.poll(() => sent.length).toBe(1)
    expect(sent[0]).toEqual({ answer: 'pause_search' })
  })

  test('STOP on the steps is the mount STOP', async ({ page }) => {
    let stops = 0
    await page.route('**/api/mount/stop', (route) => { stops++; return route.fulfill({ json: {} }) })
    await patchStatusLive(page, { fn: runningPatch('searching', { search: search(7) }) })
    await page.goto('/')
    await tab(page, 'Aim')
    await page.getByTestId('flip-card').getByRole('button', { name: 'STOP' }).click()
    await expect.poll(() => stops).toBe(1)
  })

  test('the question is in the strip on every tab with its countdown and its two answers', async ({ page }) => {
    const sent = await answers(page)
    await patchStatusLive(page, { fn: (s) => { runningPatch('centring', { error_px: 84 })(s); pausedForFlip(s); s.flip_ask = { px: 84, dx: -80, dy: 20, tolerance_px: 30, remaining_s: 48 } } })
    await page.goto('/')
    await tab(page, 'Record')
    const bar = page.getByTestId('strip-flip-ask')
    await expect(bar).toContainText('84 px off its framing')
    await expect(bar).toContainText('resumes in 48 s')
    await expect(page.getByTestId('flip-strip')).toContainText('Centring: 84 px off')
    await bar.getByRole('button', { name: 'Re-centre' }).click()
    await bar.getByRole('button', { name: 'Resume' }).click()
    await expect.poll(() => sent.length).toBe(2)
    expect(sent).toEqual([{ answer: 'recentre' }, { answer: 'resume' }])
    // in full on Aim
    await tab(page, 'Aim')
    await expect(page.getByTestId('flip-ask')).toContainText('84 px from its framing')
  })

  for (const [reason, actions, pill, labels, last] of [
    ['search_failed', ['resume', 'search_again', 'keep_waiting', 'abort'], 'Flip needs you: Sun not found', ['I framed it, resume', 'Search again', 'Keep waiting'], 'keep_waiting'],
    ['cloud_wait', ['resume', 'search_again', 'keep_waiting', 'abort'], 'Flip needs you: Sun not in view', ['I framed it, resume', 'Search again', 'Keep waiting'], 'keep_waiting'],
    ['paused_by_user', ['resume', 'search_again', 'keep_waiting', 'abort'], 'Flip needs you: search paused', ['I framed it, resume', 'Search again', 'Keep waiting'], 'keep_waiting'],
    ['not_turned_over', ['flip_again', 'resume', 'abort'], 'Flip needs you: not turned over', ['Flip again', 'I flipped it, resume'], 'resume'],
    ['link_lost', ['resume', 'search_again', 'abort'], 'Flip needs you: mount not answering', ['I framed it, resume', 'Search again'], 'search_again'],
  ] as [string, string[], string, string[], string][]) {
    test(`needs you, ${reason}: the pill says why, the steps have the buttons, and a button sends its answer`, async ({ page }) => {
      const sent = await answers(page)
      await patchStatusLive(page, { fn: needsPatch(reason, actions) })
      await page.goto('/')
      const strip = page.getByTestId('flip-strip')
      await expect(strip).toHaveAttribute('data-view', 'needs')
      await expect(strip).toContainText(pill)
      await tab(page, 'Aim')
      const help = page.getByTestId('flip-help')
      await expect(help).toContainText('Recording paused, guiding off.')
      for (const l of labels) await expect(page.getByTestId('flip-help-actions').getByRole('button', { name: l })).toBeVisible()
      if (reason === 'not_turned_over') await expect(page.getByTestId('flip-deadline')).toContainText('Tracking ends in')
      else await expect(page.getByTestId('flip-deadline')).toHaveCount(0) // the deadline clock is on the did-not-turn-over frame only
      await page.getByTestId('flip-help-actions').getByRole('button', { name: labels[labels.length - 1] }).click()
      await expect.poll(() => sent.length).toBe(1)
      expect(sent[0]).toEqual({ answer: last })
    })
  }

  test('Abort flip asks one question: Go back keeps flipping, and the recording choice is sent with the abort', async ({ page }) => {
    const sent = await answers(page)
    await patchStatusLive(page, { fn: (s) => { runningPatch('searching', { search: search(7) })(s); pausedForFlip(s) } })
    await page.goto('/')
    await tab(page, 'Aim')
    const card = page.getByTestId('flip-card')
    await card.getByRole('button', { name: 'Abort flip' }).click()
    const ask = page.getByTestId('flip-abort-ask')
    await expect(ask).toContainText('Stop the flip?')
    await expect(ask).toContainText('The mount stays where it is.')
    await ask.getByRole('button', { name: 'Go back, keep flipping' }).click()
    await expect(ask).toHaveCount(0)
    await card.getByRole('button', { name: 'Abort flip' }).click()
    await ask.getByRole('button', { name: 'Leave recording paused' }).click()
    await expect.poll(() => sent.length).toBe(1)
    expect(sent[0]).toEqual({ answer: 'abort', recording: 'leave_paused' })
    await card.getByRole('button', { name: 'Abort flip' }).click()
    await ask.getByRole('button', { name: 'End recording' }).click()
    await expect.poll(() => sent.length).toBe(2)
    expect(sent[1]).toEqual({ answer: 'abort', recording: 'end' })
  })

  test('without a paused recording the abort question has one plain yes', async ({ page }) => {
    const sent = await answers(page)
    await patchStatusLive(page, { fn: runningPatch('slewing') })
    await page.goto('/')
    await tab(page, 'Aim')
    await page.getByTestId('flip-card').getByRole('button', { name: 'Abort flip' }).click()
    await expect(page.getByTestId('flip-abort-ask').getByRole('button', { name: 'Leave recording paused' })).toHaveCount(0)
    await page.getByTestId('flip-abort-yes').click()
    await expect.poll(() => sent.length).toBe(1)
    expect(sent[0]).toEqual({ answer: 'abort' })
  })

  test('the pill has a close button of its own; closing it leaves the steps on Aim', async ({ page }) => {
    let seen = 0
    const needs = needsPatch('search_failed', ['resume', 'abort'])
    await patchStatusLive(page, { fn: (s) => { needs(s); seen++ } })
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toBeVisible()
    const close = page.getByTestId('flip-strip-close')
    expect((await close.boundingBox())!.width).toBeGreaterThanOrEqual(40)
    await close.click()
    const closedAt = seen
    await expect.poll(() => seen).toBeGreaterThan(closedAt + 2) // it stays closed while the status goes on
    await expect(strip).toHaveCount(0)
    await tab(page, 'Aim')
    await expect(page.getByTestId('flip-card')).toBeVisible() // it still needs you: the buttons stay
  })

  test('a flip that gave up says why in plain words and what to do, and a ring marks the framing on the picture', async ({ page }) => {
    await patchStatusLive(page, { fn: (s) => {
      s.flip = null
      s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.2, minutes_to_meridian: -12, rate: 'solar' }
      s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false }
      s.guiding.state = 'off'
      s.sun = { ...(s.sun ?? { radius: 100, partial: false }), pos: { x: s.camera.width / 2, y: s.camera.height / 2 } }
      s.last_flip = { result: 'the Sun was not found within 1.8 degrees of where the flip aimed (90 looks)', ended_in: 'searching', finished_unix: Date.now() / 1000 - 20, total_s: 310, pre: { unix: Date.now() / 1000 - 900 },
        framing: { x: s.camera.width * 0.7, y: s.camera.height * 0.3, frame_w: s.camera.width, frame_h: s.camera.height, turned_over: true } }
    } })
    await page.goto('/')
    await expect(page.getByTestId('flip-strip')).toHaveAttribute('data-view', 'failed')
    await expect(page.getByTestId('flip-strip')).toContainText('Flip did not finish')
    const ring = page.getByTestId('flip-framing')
    await expect(ring).toBeAttached({ timeout: 10_000 })
    await expect(ring).toHaveAttribute('aria-hidden', 'true')
    await tab(page, 'Aim')
    const card = page.getByTestId('flip-card')
    await expect(card.locator('li.failed')).toContainText('Finding the Sun')
    await expect(card.getByRole('note')).toContainText('The Sun was not found within 1.8 degrees')
    await expect(card.getByRole('note')).toContainText('Put the Sun where the ring is, then press Start guiding.')
    await page.getByTestId('flip-strip-close').click()
    await expect(ring).toHaveCount(0)
  })

  test('a finished flip leaves by itself, and so does one that ended long ago', async ({ page }) => {
    await patchStatusLive(page, { fn: (s) => {
      s.flip = null
      s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false }
      s.last_flip = { result: 'the Sun is not in view any more', ended_in: 'centring', finished_unix: Date.now() / 1000 - 3600, total_s: 600 }
    } })
    await page.goto('/')
    await expect(page.getByTestId('flip-strip')).toHaveCount(0)
  })

  test('the Record tab names the flip gap in its header, and a flip that went on off its framing leaves a mark until dismissed', async ({ page }) => {
    await patchStatusLive(page, { fn: (s) => {
      s.capture = { ...s.capture, state: 'bursts', paused: false, burst: 109, bursts_total: 240, last_resume: { at: Date.now() / 1000, after: 'flip', gap_s: 290, burst: 109 } }
      s.flip = null
      s.last_flip = { result: 'done: centred', finished_unix: 1_700_000_000, total_s: 280, framing: { target: [640, 480], achieved: [560, 480], error_px: 84, tolerance_px: 30, asked: true } }
    } })
    await page.goto('/')
    await tab(page, 'Record')
    await expect(page.getByTestId('this-recording')).toContainText('flip')
    const mark = page.getByTestId('flip-mark')
    await expect(mark).toContainText('84 px off its framing')
    await mark.getByRole('button', { name: 'Dismiss' }).click()
    await expect(mark).toHaveCount(0)
    await page.reload()
    await tab(page, 'Record')
    await expect(page.getByTestId('this-recording')).toBeVisible()
    await expect(page.getByTestId('flip-mark')).toHaveCount(0) // dismissed for this flip
  })

  for (const w of [320, 360, 390, 412]) {
    test(`at ${w} px wide the pill and the steps stay clear of the header, the tab bar and the status bar`, async ({ page }, info) => {
      test.skip(info.project.name !== 'phone', 'phone sizes')
      await page.setViewportSize({ width: w, height: 760 })
      await patchStatusLive(page, { fn: (s) => { runningPatch('searching', { search: search(7), guiding_was_on: true, can_pause_search: true })(s); pausedForFlip(s) } })
      await page.goto('/')
      const strip = page.getByTestId('flip-strip')
      await expect(strip).toBeVisible()
      const sb = (await strip.boundingBox())!
      expect(sb.x).toBeGreaterThanOrEqual(0)
      expect(sb.x + sb.width).toBeLessThanOrEqual(w)
      expect(sb.height).toBeGreaterThanOrEqual(43.9)
      await tab(page, 'Aim')
      const card = page.getByTestId('flip-card')
      await expect(card).toBeVisible()
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1)).toBe(true)
      expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1)).toBe(true) // the page never scrolls (ADR 0022)
      const c = (await card.boundingBox())!
      expect(c.x).toBeGreaterThanOrEqual(0)
      expect(c.x + c.width).toBeLessThanOrEqual(w + 1)
      await card.getByRole('button', { name: 'STOP' }).scrollIntoViewIfNeeded()
      await expect(card.getByRole('button', { name: 'STOP' })).toBeVisible()
    })
  }
})
