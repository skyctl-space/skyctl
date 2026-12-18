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
    expect(t.steps.map((s) => s.title)).toEqual(['Position saved', 'The Sun crosses the meridian', 'Flip starts', 'Find the Sun', 'Back to its framing', 'Flip done'])
    expect(t.steps[0].time).not.toBeNull() // planned times are shown from the start
    expect(t.steps[1].time).not.toBeNull()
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
    expect(t.head).toBe('Meridian flip: starts in 1 min')
    expect(flipTimeline(status({ flip_target: { ...status().flip_target, minutes_to_meridian: -3 } }), newMemory(), NOW)!.head).toBe('Meridian flip: starts any moment')
    expect(flipTimeline(status(), newMemory(), NOW)!.head).toBe('Meridian flip: saves position in 5 min')
  })

  test('the steps follow the clock the server says, and say so when the mount and the Sun differ by more than a minute', () => {
    const base = status().auto_flip as Record<string, unknown>
    const mount = status({ auto_flip: { ...base, clock: 'mount', mount_min: 6, sun_min: 3.2 }, flip_target: { ...status().flip_target, minutes_to_meridian: 3.2 } })
    const t = flipTimeline(mount, newMemory(), NOW)!
    expect(t.steps[0].time).toBe(formatTime(new Date(NOW + (6 - 5) * 60_000))) // the mount's six minutes, not the Sun's 3.2
    expect(t.steps[1].note).toBe("The flip follows the mount's own meridian, which is 2.8 min away from the Sun's. The times here are the mount's.")
    const sun = flipTimeline(status({ auto_flip: { ...base, clock: 'sun', mount_min: 6, sun_min: 3.2 } }), newMemory(), NOW)!
    expect(sun.steps[1].note).toBe("The flip follows the Sun's meridian; the mount's own is 2.8 min away from it.")
    const near = flipTimeline(status({ auto_flip: { ...base, clock: 'mount', mount_min: 10.4, sun_min: 10 } }), newMemory(), NOW)!
    expect(near.steps[1].note).toBeUndefined() // within a minute: nothing to say
    expect(flipTimeline(status(), newMemory(), NOW)!.steps[1].note).toBeUndefined() // an older server: as before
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
    expect(stripLabel(at('slewing'), false)).toBe('Meridian flip, step 3 of 6, turning over, 0:42. Open the list')
    expect(at('settling').current).toBe(3)
    const s = at('searching', { search: search(7) })
    expect(s.current).toBe(3)
    expect(s.tone).toBe('warn')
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
    expect(plain.steps[5].title).toBe('Flip done')
    const g = running('centring', { guiding_was_on: true })
    const withG = flipTimeline(g, remember(newMemory(), g, NOW, true), NOW)!
    expect(withG.steps[4].sub).toBe('Guiding is calibrated again if it was on')
    const rec = { ...running('centring'), capture: { state: 'bursts' } } as Status
    const t = flipTimeline(rec, remember(newMemory(), rec, NOW, true), NOW)!
    expect(t.steps[5].title).toBe('Recording resumes')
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
    expect(flipTimeline(status({ last_flip: bad, flip_help: { reason: 'search_failed', since_unix: NOW / 1000, deadline_unix: null, actions: ['resume', 'abort'], recording_paused: true } }), m, NOW + 3600_000)?.view).toBe('failed')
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
    expect(flipTimeline(moon, newMemory(), NOW)?.steps[1].title).toBe('The Moon crosses the meridian')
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
}

test.describe('the flip timeline on the screen', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  test.afterEach(async ({ page }) => { await page.request.put('/api/mount/autoflip', { data: { enabled: false, record_min: 5, flip_min: 1 } }); await stopCapture(page) })

  test('an armed automatic flip near the meridian shows the strip, and a far one does not', async ({ page }) => {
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
    await expect(strip).toContainText(/Meridian flip: saves position in \d+ min/)
    await expect(strip).toHaveAttribute('aria-label', /^Meridian flip, step 1 of 6, saves position in \d+ min\. Open the list$/)
    expect((await strip.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    // the list: the same six milestones, the first one now
    await strip.click()
    const card = page.getByTestId('flip-card')
    await expect(card).toBeVisible()
    await expect(card.getByRole('listitem')).toHaveCount(6)
    await expect(card.locator('li[aria-current="step"]')).toContainText('Position saved')
    await expect(card.getByRole('button', { name: 'STOP' })).toHaveCount(0) // nothing moves yet
    await expect(card).toContainText('Switch off Flip automatically')
  })

  test('one overlay for the flip: its header names the flip, there is no second card, and it stays with an empty message past the meridian', async ({ page }, info) => {
    const patch = { fn: ((s: any) => { // eslint-disable-line @typescript-eslint/no-explicit-any
      s.flip = null
      s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.01, minutes_to_meridian: 9, rate: 'solar' }
      s.auto_flip = { enabled: true, record_min: 2, flip_min: 1, stage: 'waiting', message: 'Meridian flip in 9 min (automatic; the position is recorded 2 min before).', resume_pending: false }
    }) as Patch }
    await patchStatusLive(page, patch)
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toBeVisible({ timeout: 10_000 })
    await expect(strip).toContainText('Meridian flip: saves position in 7 min')
    await expect(page.locator('.hud-w', { hasText: /Meridian flip/ })).toHaveCount(1) // the one element, not a strip and a card
    await expect(page.getByTestId('flip-card')).toHaveCount(0)
    await expect(page.getByRole('button', { name: /^Meridian flip overlay/ })).toHaveCount(0)
    await page.screenshot({ path: info.outputPath('flip-overlay-armed.png') })
    // past the meridian, the stage still waiting and the message empty: the overlay stays, saying the flip is about to start
    patch.fn = (s) => {
      s.flip = null
      s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.01, minutes_to_meridian: -0.3, rate: 'solar' }
      s.auto_flip = { enabled: true, record_min: 2, flip_min: 1, stage: 'waiting', message: '', resume_pending: false }
    }
    await expect(strip).toContainText('Meridian flip: starts in 1 min', { timeout: 10_000 })
    await page.waitForTimeout(2500)
    await expect(strip).toBeVisible() // it did not vanish
    await strip.click()
    const card = page.getByTestId('flip-card')
    await expect(card.locator('li[aria-current="step"]')).toContainText('Flip starts')
    await page.screenshot({ path: info.outputPath('flip-overlay-open.png') })
    // closing the card leaves the overlay
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(card).toHaveCount(0)
    await expect(strip).toBeVisible()
  })

  test('the overlay is dragged like the other overlays and keeps its place across stages, inside the picture', async ({ page }, info) => {
    const patch = { fn: runningPatch('slewing') }
    await patchStatusLive(page, patch)
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toBeVisible()
    const stage = (await page.locator('.hud-layer').boundingBox())!
    const b0 = (await strip.boundingBox())!
    expect(b0.x).toBeGreaterThanOrEqual(stage.x - 1)
    expect(b0.x + b0.width).toBeLessThanOrEqual(stage.x + stage.width + 1)
    expect(b0.y + b0.height).toBeLessThanOrEqual(stage.y + stage.height + 1)
    await page.mouse.move(b0.x + b0.width / 2, b0.y + b0.height / 2)
    await page.mouse.down()
    await page.mouse.move(b0.x + b0.width / 2 - 40, b0.y + b0.height / 2 + 60, { steps: 6 })
    await page.mouse.up()
    const b1 = (await strip.boundingBox())!
    expect(Math.abs(b1.y - b0.y)).toBeGreaterThan(20)
    await expect(page.getByTestId('flip-card')).toHaveCount(0) // a drag is not a tap
    patch.fn = runningPatch('searching', { search: search(7) })
    await expect(strip).toHaveAttribute('data-step', '4', { timeout: 10_000 })
    const b2 = (await strip.boundingBox())!
    expect(Math.abs(b2.y - b1.y)).toBeLessThan(30) // the same place in the next stage
    await page.screenshot({ path: info.outputPath('flip-overlay-dragged.png') })
  })

  test('the strip follows the phases, with the time, the tone and a label for a screen reader', async ({ page }) => {
    const patch = { fn: runningPatch('slewing') }
    await patchStatusLive(page, patch)
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toHaveAttribute('data-step', '3')
    await expect(strip).toHaveAttribute('aria-label', 'Meridian flip, step 3 of 6, turning over, 0:42. Open the list')
    await expect(strip).toContainText('0:42')
    patch.fn = runningPatch('searching', { search: search(7) })
    await expect(strip).toHaveAttribute('data-step', '4', { timeout: 10_000 })
    await expect(strip).toContainText('Meridian flip: searching, step 7 of 90')
    expect(await strip.evaluate((e) => getComputedStyle(e).borderTopColor)).not.toBe(await strip.evaluate((e) => getComputedStyle(e).color)) // amber border while searching
    patch.fn = runningPatch('centring', { guiding_was_on: true })
    await expect(strip).toHaveAttribute('data-step', '5', { timeout: 10_000 })
    await strip.click()
    const card = page.getByTestId('flip-card')
    await expect(card.locator('li[data-step="centre"]')).toContainText('Guiding is calibrated again if it was on')
    await expect(card.locator('li[data-step="start"] .sr-only')).toContainText('Done')
    await expect(card.locator('li[data-step="resume"] .sr-only')).toContainText('Not yet')
  })

  test('the list opens and closes with the keyboard and the mouse, and has its two links', async ({ page }) => {
    await patchStatusLive(page, { fn: runningPatch('settling') })
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    const card = page.getByTestId('flip-card')
    await expect(strip).toBeVisible()
    await strip.focus()
    await page.keyboard.press('Enter')
    await expect(card).toBeVisible()
    await expect(strip).toHaveAttribute('aria-expanded', 'true')
    const more = card.getByRole('link', { name: 'Read more' })
    await expect(more).toHaveAttribute('href', 'https://github.com/skyctl-space/skyctl/blob/main/docs/guide/aim.md#meridian-flip')
    const web = card.getByRole('link', { name: /^Search the web/ })
    await expect(web).toHaveAttribute('href', /^https:\/\/www\.google\.com\/search\?q=what%20is%20a%20meridian%20flip%20german%20equatorial%20mount$/)
    for (const l of [more, web]) { await expect(l).toHaveAttribute('target', '_blank'); await expect(l).toHaveAttribute('rel', 'noopener noreferrer') }
    await page.keyboard.press('Escape')
    await expect(card).toHaveCount(0)
    await expect(strip).toBeFocused()
    await strip.click()
    await expect(card).toBeVisible()
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(card).toHaveCount(0)
    await strip.click() // and the strip toggles it
    await strip.click()
    await expect(card).toHaveCount(0)
  })

  test('Hide this timeline hides it for this flip only', async ({ page }) => {
    const patch = { fn: runningPatch('settling') }
    await patchStatusLive(page, patch)
    await page.goto('/')
    await page.getByTestId('flip-strip').click()
    await page.getByTestId('flip-card').getByRole('button', { name: 'Hide this timeline' }).click()
    await expect(page.getByTestId('flip-strip')).toHaveCount(0)
    patch.fn = runningPatch('centring')
    await page.waitForTimeout(2500)
    await expect(page.getByTestId('flip-strip')).toHaveCount(0) // the same flip: still hidden
    patch.fn = () => undefined // it ended and nothing is armed
    await page.waitForTimeout(2500)
    patch.fn = runningPatch('slewing') // the next flip
    await expect(page.getByTestId('flip-strip')).toBeVisible({ timeout: 10_000 })
  })

  test('STOP in the list is the mount STOP, and it ends the search', async ({ page }) => {
    let stops = 0
    await page.route('**/api/mount/stop', (route) => { stops++; return route.fulfill({ json: {} }) })
    await patchStatusLive(page, { fn: runningPatch('searching', { search: search(7) }) })
    await page.goto('/')
    await page.getByTestId('flip-strip').click()
    await page.getByTestId('flip-card').getByRole('button', { name: 'STOP' }).click()
    await expect.poll(() => stops).toBe(1)
  })

  test('the search map shows only while searching, with the numbers in words and the picture hidden from a screen reader', async ({ page }) => {
    const patch = { fn: runningPatch('searching', { search: search(7) }) }
    await patchStatusLive(page, patch)
    await page.goto('/')
    await page.getByTestId('flip-strip').click()
    const card = page.getByTestId('flip-card')
    const map = card.getByTestId('flip-search-map')
    await expect(map).toBeVisible()
    await expect(map).toHaveAttribute('aria-hidden', 'true')
    await expect(map.locator('circle')).toHaveCount(1 + 89 + 2 + 0 + 0) // the outline, the other looks, the current one (ring and dot)
    await expect(card.getByTestId('flip-search-text')).toHaveText('Step 7 of 90, 0.8 degrees from the aim')
    await expect(card.locator('li[data-step="find"]')).toHaveAttribute('aria-current', 'step')
    patch.fn = runningPatch('centring')
    await expect(map).toHaveCount(0, { timeout: 10_000 })
  })

  test('a flip that gave up stays, says why in plain words and what to do, and does not sit on the Centre chip', async ({ page }) => {
    await patchStatusLive(page, { fn: (s) => {
      s.flip = null
      s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.2, minutes_to_meridian: -12, rate: 'solar' }
      s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false }
      s.last_flip = { result: 'the Sun was not found within 1.8 degrees of where the flip aimed (90 looks); the mount was sent back to the aim: put it back in its framing by hand, then press Start guiding', ended_in: 'searching', finished_unix: Date.now() / 1000 - 20, total_s: 310, pre: { unix: Date.now() / 1000 - 900 } }
      if (s.mount) s.mount.pointing_prompt = 'x'
    } })
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toHaveAttribute('data-view', 'failed')
    await expect(strip).toContainText('Meridian flip: did not finish')
    const chip = page.locator('.chip.pointing')
    await expect(chip).toBeVisible()
    const a = (await strip.boundingBox())!, b = (await chip.boundingBox())!
    expect(a.x + a.width <= b.x + 1 || b.x + b.width <= a.x + 1 || a.y + a.height <= b.y + 1 || b.y + b.height <= a.y + 1).toBe(true)
    await strip.click()
    const card = page.getByTestId('flip-card')
    await expect(card.locator('li.failed')).toContainText('Find the Sun')
    await expect(card.locator('li.failed > .fbody > .sr-only')).toContainText('Did not finish')
    await expect(card.getByRole('note')).toContainText('The Sun was not found within 1.8 degrees')
    await expect(card.getByRole('note')).toContainText('Put the Sun back as it was framed before the flip with the slew pad, then press Start guiding.')
    await expect(card.getByRole('button', { name: 'STOP' })).toHaveCount(0)
    await card.getByRole('button', { name: 'Hide this timeline' }).click()
    await expect(strip).toHaveCount(0)
  })

  test('after a flip that gave up a ring marks the framing on the picture until the timeline is hidden', async ({ page }) => {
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
    const ring = page.getByTestId('flip-framing')
    await expect(ring).toBeAttached({ timeout: 10_000 })
    await expect(ring).toHaveAttribute('aria-hidden', 'true')
    await page.getByTestId('flip-strip').click()
    await expect(page.getByTestId('flip-card').getByRole('note')).toContainText('Put the Sun where the ring is, then press Start guiding.')
    await page.getByTestId('flip-card').getByRole('button', { name: 'Hide this timeline' }).click()
    await expect(ring).toHaveCount(0)
  })

  const gaveUp = (over: Record<string, unknown> = {}): Patch => (s) => {
    s.flip = null
    s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.2, minutes_to_meridian: -12, rate: 'solar' }
    s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false }
    s.last_flip = { result: 'the Sun is not in view any more: put it back in its framing by hand', ended_in: 'centring', finished_unix: Date.now() / 1000 - 20, total_s: 600 }
    Object.assign(s, over)
  }

  test('the pill of a flip that did not finish has a close button of its own, on the pill, and the card opens on a tap', async ({ page }) => {
    await patchStatusLive(page, { fn: gaveUp() })
    await page.goto('/')
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toHaveAttribute('data-view', 'failed')
    await strip.click()
    await expect(page.getByTestId('flip-card')).toBeVisible()
    await page.getByTestId('flip-card').getByRole('button', { name: 'Close', exact: true }).first().click()
    await expect(strip).toBeVisible() // closing the card leaves the pill
    const close = page.getByTestId('flip-strip-close')
    await expect(close).toBeVisible()
    expect((await close.boundingBox())!.width).toBeGreaterThanOrEqual(44)
    await close.click()
    await expect(strip).toHaveCount(0)
  })

  test('the pill clears itself once the Sun is held by guiding and the recording runs, whatever started them', async ({ page }) => {
    const patch = { fn: gaveUp({ capture: { state: 'idle' } }) }
    await patchStatusLive(page, patch)
    await page.goto('/')
    await expect(page.getByTestId('flip-strip')).toHaveAttribute('data-view', 'failed')
    patch.fn = (s) => { gaveUp()(s); s.guiding.state = 'guiding'; s.guiding.error_px = 21.8; s.capture.state = 'bursts'; s.capture.paused = false }
    await expect(page.getByTestId('flip-strip')).toHaveCount(0, { timeout: 10_000 })
  })

  test('a finished flip leaves by itself after a short time', async ({ page }) => {
    await patchStatusLive(page, { fn: gaveUp({ last_flip: { result: 'the Sun is not in view any more', ended_in: 'centring', finished_unix: Date.now() / 1000 - 3600, total_s: 600 } }) })
    await page.goto('/')
    await expect(page.getByTestId('flip-strip')).toHaveCount(0)
  })

  test('a flip started here on the simulator shows the milestones, and STOP ends it', async ({ page }) => {
    await page.request.put('/api/site', { data: { latitude: 40, longitude: 0 } })
    await page.goto('/')
    const r = await page.request.post('/api/mount/flip', { data: { confirm: true } })
    test.skip(!r.ok(), `the simulator would not start a flip here: ${await r.text()}`)
    const strip = page.getByTestId('flip-strip')
    await expect(strip).toBeVisible({ timeout: 10_000 })
    await strip.click()
    const card = page.getByTestId('flip-card')
    await expect(card.locator('li[data-step="saved"] .sr-only')).toContainText('Done')
    await expect(card.locator('li[data-step="cross"] .sr-only')).toContainText('Done') // a flip you start yourself has no waiting
    await card.getByRole('button', { name: 'STOP' }).click()
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).flip).toBeNull()
    await expect(strip).toHaveAttribute('data-view', 'failed')
    await expect(strip).toContainText('Meridian flip: stopped')
  })

  for (const w of [320, 360, 390, 412]) {
    test(`at ${w} px wide the strip and the list stay clear of the header, the tab bar and the status bar`, async ({ page }) => {
      await page.setViewportSize({ width: w, height: 760 })
      await patchStatusLive(page, { fn: runningPatch('searching', { search: search(7), guiding_was_on: true }) })
      await page.goto('/')
      const strip = page.getByTestId('flip-strip')
      await expect(strip).toBeVisible()
      const sb = (await strip.boundingBox())!
      expect(sb.x).toBeGreaterThanOrEqual(0)
      expect(sb.x + sb.width).toBeLessThanOrEqual(w)
      expect(sb.height).toBeGreaterThanOrEqual(43.9) // 44 px, less a sub-pixel of the overlay's translate
      await strip.click()
      const card = page.getByTestId('flip-card')
      await expect(card).toBeVisible()
      await page.waitForTimeout(300)
      const c = (await card.boundingBox())!
      const tabs = (await page.locator('.tabs').boundingBox())!, sbar = (await page.locator('.sbar').boundingBox())!, top = (await page.locator('.top').boundingBox())!
      expect(c.y).toBeGreaterThanOrEqual(top.y + top.height - 1)
      expect(c.y + c.height).toBeLessThanOrEqual(Math.min(tabs.y, sbar.y) + 1)
      expect(c.x).toBeGreaterThanOrEqual(0)
      expect(c.x + c.width).toBeLessThanOrEqual(w + 1)
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1)).toBe(true)
      // STOP is reachable: it is on screen or scrolls into reach inside the card
      await card.getByRole('button', { name: 'STOP' }).scrollIntoViewIfNeeded()
      await expect(card.getByRole('button', { name: 'STOP' })).toBeVisible()
    })
  }
})
