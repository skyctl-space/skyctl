import { expect, test } from '@playwright/test'
import { eclipseShape } from '../src/eclipseShape'
import { resetSimulators, stopCapture } from './reset'

// The Sun's silhouette in an eclipse: the Sun's disc with the Moon's cut out of it.

test.describe('the silhouette of a partly covered Sun', () => {
  const sun = { x: 640, y: 480, r: 300 }

  test('no Moon on the Sun, a bite, totality and a ring', () => {
    expect(eclipseShape(sun, { x: 1400, y: 480, r: 300 }).kind).toBe('none')
    expect(eclipseShape(sun, { x: 640 + 300 + 318, y: 480, r: 318 }).kind).toBe('none') // touching: first contact
    expect(eclipseShape(sun, { x: 640 + 8, y: 480 - 3, r: 318 }).kind).toBe('covered')
    expect(eclipseShape(sun, { x: 640 + 5, y: 480, r: 200 }).kind).toBe('annular')
    expect(eclipseShape(sun, { x: 640 + 400, y: 480, r: 318 }).kind).toBe('cut')
  })

  test('the lit edge runs along the Sun away from the Moon and along the Moon inside the Sun', () => {
    // the Moon from the right, covering a third of the Sun's width (200 of 600 px)
    const moon = { x: 640 + 300 + 280 - 200, y: 480, r: 280 }
    const s = eclipseShape(sun, moon)
    if (s.kind !== 'cut') throw new Error(s.kind)
    // the path: M p1 A (Sun) p2 A (Moon) p1 Z
    const m = /^M([\d.-]+) ([\d.-]+)A300\.0 300\.0 0 ([01]) 1 ([\d.-]+) ([\d.-]+)A280\.0 280\.0 0 ([01]) 0 ([\d.-]+) ([\d.-]+)Z$/.exec(s.lit)
    if (!m) throw new Error(s.lit)
    const [p1, p2] = [[+m[1], +m[2]], [+m[4], +m[5]]]
    // both ends are on both circles (the two edges cross there)
    for (const p of [p1, p2]) {
      expect(Math.hypot(p[0] - sun.x, p[1] - sun.y)).toBeCloseTo(300, 0)
      expect(Math.hypot(p[0] - moon.x, p[1] - moon.y)).toBeCloseTo(280, 0)
    }
    // the Moon covers less than half of the Sun: the Sun's arc is the long way round, the Moon's the short way
    expect(m[3]).toBe('1')
    expect(m[6]).toBe('0')
    // the crossings are on the Moon's side of the Sun's centre, and one is above the line of centres, one below
    expect(p1[0]).toBeGreaterThan(sun.x)
    expect(Math.sign(p1[1] - 480)).not.toBe(Math.sign(p2[1] - 480))
    // mirrored (the Moon from the left): the same shape the other way round
    const left = eclipseShape(sun, { x: 640 - (300 + 280 - 200), y: 480, r: 280 })
    if (left.kind !== 'cut') throw new Error(left.kind)
    expect(left.lit).toMatch(/A300\.0 300\.0 0 1 1 .*A280\.0 280\.0 0 0 0 /)
    // deep under a smaller Moon (500 of the Sun's 600 px): what is left is a crescent. The Sun's arc is still the long way round (the Moon's centre is
    // only 80 px from the Sun's) and the Moon's arc inside the Sun is the long way too
    const deep = eclipseShape(sun, { x: 640 + 300 + 280 - 500, y: 480, r: 280 })
    if (deep.kind !== 'cut') throw new Error(deep.kind)
    expect(deep.lit).toMatch(/A300\.0 300\.0 0 1 1 .*A280\.0 280\.0 0 1 0 /)
    // deep under a bigger Moon: the Sun's arc is the short way round and the Moon's arc inside the Sun too (a thin crescent at the Sun's edge)
    const thin = eclipseShape(sun, { x: 640 + 60, y: 480, r: 330 })
    if (thin.kind !== 'cut') throw new Error(thin.kind)
    expect(thin.lit).toMatch(/A300\.0 300\.0 0 0 1 .*A330\.0 330\.0 0 0 0 /)
  })
})

test.describe('an eclipse in the live view (simulated Moon crossing the simulated Sun)', () => {
  // a tracking mount keeps the simulated Sun where it is: untracked it drifts 15 px a second, and on a slow machine a minute-long test sees it reach the
  // edge of the frame, where a cut disc can never be seen whole again (CI)
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    expect((await page.request.post('/api/mount/tracking', { data: { enabled: true } })).ok()).toBe(true)
  })
  test.afterEach(async ({ page }) => {
    await page.request.put('/api/camera/control', { data: { id: 'sim_eclipse', value: 0 } })
    await page.request.put('/api/optics', { data: { focal_length_mm: null, focal_multiplier: 1, pixel_size_um: null, binning: 1 } })
    await stopCapture(page)
    await page.request.post('/api/eclipse/rehearsal', { data: { action: 'stop' } }) // an error when none runs: fine
    await page.request.put('/api/eclipse', { data: { mode: 'auto', trace: true } })
    await page.request.put('/api/session-log', { data: { enabled: false } })
    await page.request.put('/api/ui', { data: { key: 'eclipse.checklist', value: {} } }) // the ticks are kept on the Pi: none left for the next test
    await page.request.post('/api/notices/ack', { data: {} }) // the trace notice would stay on the status bar for the tests after this one
  })
  const status = async (page: import('@playwright/test').Page) => (await (await page.request.get('/api/status')).json()) as { sun: { pos: { x: number; y: number }; radius: number } | null; occluder: { x: number; y: number; r: number; predicted: boolean } | null }

  test('the Moon is drawn as it covers the Sun, and the lit part follows the cut @one-viewport', async ({ page }) => {
    test.setTimeout(150_000)
    // the optics that make the simulated 300 px disc the size the engine expects
    expect((await page.request.put('/api/optics', { data: { focal_length_mm: 242, focal_multiplier: 1, pixel_size_um: null, binning: 1 } })).ok()).toBe(true)
    await page.goto('/')
    await expect.poll(async () => (await status(page)).sun?.radius ?? 0, { timeout: 30_000 }).toBeGreaterThan(250)
    expect((await status(page)).occluder).toBeNull() // no Moon yet
    await expect(page.locator('[data-moon]')).toHaveCount(0)
    // a third of the Sun covered
    await page.request.put('/api/camera/control', { data: { id: 'sim_eclipse', value: 0.17 } })
    await expect.poll(async () => (await status(page)).occluder?.r ?? 0, { timeout: 60_000 }).toBeGreaterThan(250)
    const s = await status(page)
    // the Moon's centre is to the right of the Sun's (it comes from the right) and about as big
    expect(s.occluder!.x).toBeGreaterThan(s.sun!.pos.x + 200)
    expect(s.occluder!.r).toBeGreaterThan(300)
    await expect(page.locator('[data-moon="measured"]')).toHaveCount(1)
    await expect(page.locator('[data-lit]')).toHaveCount(1)
    await expect(page.locator('[data-eclipse="cut"]')).toHaveCount(1)
    // the belief is said on the picture: a chip with the measured cover (no site is set, so there is no ephemeris check to quote)
    await expect(page.getByRole('button', { name: /Eclipse \d+% covered/ })).toBeVisible()
    expect((await status(page) as any).eclipse.state).toBe('partial')
    // on into the middle of the eclipse at the Moon's own pace (a Moon that jumped would be a different Moon): the model learns its speed while it
    // can see the bite, then the disc is covered, the Moon is carried on and drawn as predicted, and the lit part is gone
    // (the simulated Moon keeps its pace through the middle, as the real one does, and the covered moment is caught as it passes: the model carries
    // the Moon on at its speed, so it covers the Sun only while it passes the middle)
    // The covered Sun is on the screen only while the carried Moon passes the middle, a couple of seconds: a test that looks every 450 ms can look at the wrong
    // moment on a slow runner. The page itself watches (every change of the picture) and keeps the first covered moment it sees; the test only steps the
    // eclipse on and reads the record.
    await page.evaluate(() => {
      const w = window as unknown as { __covered: unknown }
      w.__covered = null
      const look = () => {
        if (w.__covered || !document.querySelectorAll('[data-eclipse="covered"]').length) return
        w.__covered = { covered: document.querySelectorAll('[data-eclipse="covered"]').length, lit: document.querySelectorAll('[data-lit]').length, moon: document.querySelectorAll('[data-moon]').length }
      }
      new MutationObserver(look).observe(document.body, { subtree: true, childList: true, attributes: true })
      look()
    })
    const seen = () => page.evaluate(() => (window as unknown as { __covered: { covered: number; lit: number; moon: number } | null }).__covered)
    let covered = false
    for (let p = 0.19; p <= 0.58 && !covered; p += 0.01) {
      await page.request.put('/api/camera/control', { data: { id: 'sim_eclipse', value: p } })
      await page.waitForTimeout(450)
      const snap = await seen()
      if (snap) {
        covered = true
        // the covered Sun, no lit part and the Moon drawn are the same moment
        expect(snap).toEqual({ covered: 1, lit: 0, moon: 1 })
      }
    }
    expect(covered, 'the Sun was seen covered by the carried Moon').toBe(true)
    // and with nothing to measure for a while, the chip says the Moon is being carried on
    await expect(page.getByRole('button', { name: /Eclipse: Moon carried on \d+:\d\d/ })).toBeVisible({ timeout: 15_000 })
    // after the last contact the Moon is gone from the picture and from the status
    await page.request.put('/api/camera/control', { data: { id: 'sim_eclipse', value: 0 } })
    // the eclipse ends when the detector has seen the whole Sun three times (it looks every couple of seconds)
    await expect(page.locator('[data-lit]')).toHaveCount(0, { timeout: 20_000 })
  })

  test('the picture shows an eclipse the ephemeris says cannot be going on: it is drawn anyway and the chip says what does not add up', async ({ page }) => {
    test.setTimeout(150_000)
    expect((await page.request.put('/api/optics', { data: { focal_length_mm: 242, focal_multiplier: 1, pixel_size_um: null, binning: 1 } })).ok()).toBe(true)
    // a site (the equator at the prime meridian: no real place), so there is an ephemeris to compare with; the real Moon is not near the real Sun now
    expect((await page.request.put('/api/site', { data: { latitude: 0, longitude: 0 } })).ok()).toBe(true)
    await page.goto('/')
    await expect.poll(async () => (await status(page)).sun?.radius ?? 0, { timeout: 30_000 }).toBeGreaterThan(250)
    await page.request.put('/api/camera/control', { data: { id: 'sim_eclipse', value: 0.17 } })
    await expect.poll(async () => (await status(page)).occluder?.r ?? 0, { timeout: 60_000 }).toBeGreaterThan(250)
    await expect(page.locator('[data-moon="measured"]')).toHaveCount(1)
    await expect.poll(async () => ((await status(page)) as any).eclipse?.warning ?? '', { timeout: 10_000 }).toContain('the ephemeris says no eclipse is possible now')
    const chip = page.getByRole('button', { name: /Eclipse \d+% covered/ })
    await expect(chip).toHaveAttribute('title', /Is the computer's clock and the site right/)
  })

  test('More, Eclipse: the mode switches the Moon off, and an eclipse starts the debug trace by itself and says so @one-viewport', async ({ page }) => {
    test.setTimeout(180_000)
    expect((await page.request.put('/api/optics', { data: { focal_length_mm: 242, focal_multiplier: 1, pixel_size_um: null, binning: 1 } })).ok()).toBe(true)
    await page.goto('/')
    await expect.poll(async () => (await status(page)).sun?.radius ?? 0, { timeout: 30_000 }).toBeGreaterThan(250)
    await page.getByRole('tab', { name: /^More/ }).click()
    const sect = page.locator("[data-tour='more-eclipse']")
    if (!(await sect.evaluate((el) => (el as HTMLDetailsElement).open))) await sect.locator('summary').click()
    await expect(page.getByRole('radio', { name: 'Auto' })).toBeChecked()
    const trace = page.getByRole('switch', { name: /Collect a debug trace for the post-mortem/ })
    await expect(trace).toBeChecked()
    // Off: a third of the Sun covered, and no Moon is fitted
    await page.getByRole('radio', { name: 'Off' }).click()
    await expect(page.getByRole('radio', { name: 'Off' })).toBeChecked()
    await page.request.put('/api/camera/control', { data: { id: 'sim_eclipse', value: 0.17 } })
    await page.waitForTimeout(5000)
    expect((await status(page)).occluder).toBeNull()
    expect(((await status(page)) as any).eclipse_settings.mode).toBe('off')
    // Auto: the Moon appears once fits agree, the trace starts by itself and the owner is told
    await page.getByRole('radio', { name: 'Auto' }).click()
    await expect(page.getByRole('radio', { name: 'Auto' })).toBeChecked()
    await expect.poll(async () => (await status(page)).occluder?.r ?? 0, { timeout: 60_000 }).toBeGreaterThan(250)
    await expect.poll(async () => ((await status(page)) as any).eclipse_settings.trace_running, { timeout: 15_000 }).toBe(true)
    await expect(page.getByText(/Collecting now: a session log with a picture every 5 s/)).toBeVisible()
    expect(JSON.stringify(((await status(page)) as any).notices)).toContain('collecting a debug trace')
    // the chip on the picture says the trace is running (More, Eclipse)
    await expect(page.getByRole('button', { name: /Eclipse \d+% covered/ })).toHaveAttribute('title', /A debug trace is being collected for the post-mortem/)
    // switched off by the owner: it is remembered, and nothing more is started
    await trace.click()
    await expect.poll(async () => ((await status(page)) as any).eclipse_settings.trace).toBe(false)
    await page.request.put('/api/session-log', { data: { enabled: false } })
    await page.request.put('/api/eclipse', { data: { mode: 'auto', trace: true } })
  })

  test('More, Eclipse: the next eclipse at the site, the checklist, and ticks that are kept', async ({ page }) => {
    test.setTimeout(60_000)
    // a place with an eclipse in the next years whatever the date (the equator at the prime meridian: no real place)
    expect((await page.request.put('/api/site', { data: { latitude: 25.5, longitude: 33.16 } })).ok()).toBe(true)
    await page.request.put('/api/ui', { data: { key: 'eclipse.checklist', value: {} } })
    await page.goto('/')
    await page.getByRole('tab', { name: /^More/ }).click()
    const sect = page.locator("[data-tour='more-eclipse']")
    if (!(await sect.evaluate((el) => (el as HTMLDetailsElement).open))) await sect.locator('summary').click()
    await expect(page.getByRole('heading', { name: 'Next eclipse at your site' })).toBeVisible()
    await expect(page.getByText(/(Total|Annular|Partial) eclipse, in \d+ days?/)).toBeVisible({ timeout: 15_000 })
    await expect(page.getByText('First contact', { exact: true })).toBeVisible()
    await expect(page.getByText(/Good to about 3 seconds/)).toBeVisible()
    // what the app checks itself
    const list = page.getByRole('list', { name: 'Eclipse checklist' })
    await expect(list.getByText('The site is set.')).toBeVisible()
    await expect(list.getByText('Eclipse mode is auto.')).toBeVisible()
    await expect(list.getByText(/The debug trace will start by itself/)).toBeVisible()
    // what only the owner can say: ticks, kept on the Pi
    const plan = list.getByRole('checkbox', { name: /Exposure and gain are decided/ })
    await expect(plan).not.toBeChecked()
    await plan.click()
    await expect(plan).toBeChecked()
    await page.waitForTimeout(800) // the setting is saved a moment after it changes
    await page.reload()
    await page.getByRole('tab', { name: /^More/ }).click()
    if (!(await sect.evaluate((el) => (el as HTMLDetailsElement).open))) await sect.locator('summary').click()
    await expect(page.getByRole('list', { name: 'Eclipse checklist' }).getByRole('checkbox', { name: /Exposure and gain are decided/ })).toBeChecked()
    await page.getByRole('button', { name: /Clear my ticks/ }).click()
    await expect(page.getByRole('list', { name: 'Eclipse checklist' }).getByRole('checkbox', { name: /Exposure and gain are decided/ })).not.toBeChecked()
  })

  test('More, Eclipse: a rehearsal plays an eclipse on the simulated camera and can be stopped @one-viewport', async ({ page }) => {
    test.setTimeout(150_000)
    expect((await page.request.put('/api/optics', { data: { focal_length_mm: 242, focal_multiplier: 1, pixel_size_um: null, binning: 1 } })).ok()).toBe(true)
    await page.goto('/')
    await expect.poll(async () => (await status(page)).sun?.radius ?? 0, { timeout: 30_000 }).toBeGreaterThan(250)
    await page.getByRole('tab', { name: /^More/ }).click()
    const sect = page.locator("[data-tour='more-eclipse']")
    if (!(await sect.evaluate((el) => (el as HTMLDetailsElement).open))) await sect.locator('summary').click()
    await expect(page.getByRole('heading', { name: 'Rehearse an eclipse' })).toBeVisible()
    await page.getByRole('radio', { name: '1 min', exact: true }).click()
    await page.getByRole('radio', { name: '30×', exact: true }).click()
    await expect(page.getByText(/It takes about \d+ min at this speed/)).toBeVisible()
    await page.getByRole('button', { name: 'Start the rehearsal' }).click()
    await expect(page.getByText(/\d+:\d\d left/)).toBeVisible()
    // the chip says what is believed, as it would on the day (the Moon starts 20 s in and is drawn once three fits agree)
    // The rehearsal runs on the wall clock (20 s before first contact, then the Moon crosses in about 42 s at 30x): a machine under load sees fewer frames, so the
    // chip is given the whole crossing and more, and a slower pace than 60x keeps the Moon on the Sun long enough for three fits to agree on a busy runner.
    await expect(page.getByRole('button', { name: /Eclipse \d+% covered/ })).toBeVisible({ timeout: 100_000 })
    await page.getByRole('button', { name: 'Stop the rehearsal' }).click()
    await expect(page.getByRole('button', { name: 'Start the rehearsal' })).toBeVisible()
    // stopped: the Moon is gone from the simulated sky, and the eclipse is over
    await expect.poll(async () => (await status(page)).occluder, { timeout: 30_000 }).toBeNull()
  })
})

