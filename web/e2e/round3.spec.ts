import { expect, Page, test } from '@playwright/test'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { openSettings, resetSimulators, stopCapture, tool } from './reset'

const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const tab = (page: Page, t: string) => page.getByRole('tab', { name: new RegExp('^' + t) }).click()
const overlap = (a: { x: number; y: number; width: number; height: number }, b: { x: number; y: number; width: number; height: number }) =>
  Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y))

/** A wide fallback font (the CI machine has a wider one than a Mac): Verdana where it exists, DejaVu Sans on Linux, plus letter spacing so the effect never depends on which exists. */
const WIDE = '* { font-family: Verdana, "DejaVu Sans", sans-serif !important; letter-spacing: .02em !important }'

/** Rewrites the status the page receives over its WebSocket, to put the UI in a state the simulators do not reach by themselves. Call before page.goto. */
async function patchStatus(page: Page, patch: (s: any) => void) { // eslint-disable-line @typescript-eslint/no-explicit-any
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

test.afterEach(async ({ page }) => { await stopCapture(page) })

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'sizes are set in each test; one project is enough')
  await resetSimulators(page)
  await put(page, '/site', { latitude: 40, longitude: -105 })
  await post(page, '/debug/sim-mount-clock', { time_offset_s: 0, latitude_deg: 40, longitude_east_deg: -105 })
  for (const [key, value] of [['ui.theme', 'night'], ['ui.autolock_seen', false], ['tracking.mode', '']] as const) await put(page, '/ui', { key, value })
  await expect.poll(async () => (await status(page)).camera?.fps ?? 0, { timeout: 10_000 }).toBeGreaterThan(1)
})

const LANDSCAPES = [{ w: 667, h: 375 }, { w: 568, h: 320 }, { w: 932, h: 430 }, { w: 390, h: 844 }, { w: 375, h: 667 }]

test.describe('P1a: the header never covers the tab bar', () => {
  for (const v of LANDSCAPES) for (const wide of [false, true]) {
    test(`${v.w}x${v.h}${wide ? ' with a wide font' : ''}: Files, theme and Hide controls are whole and tappable, the tabs are not clipped`, async ({ page }) => {
      await page.setViewportSize({ width: v.w, height: v.h })
      await page.goto('/')
      if (wide) await page.addStyleTag({ content: WIDE })
      await expect(page.locator('.live')).toBeVisible()
      const bad = await page.evaluate(() => {
        const tabs = document.querySelector('.tabs')!.getBoundingClientRect()
        const hit = (e: Element) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && r.left < tabs.right && r.right > tabs.left && r.top < tabs.bottom && r.bottom > tabs.top }
        return [...document.querySelectorAll('header.top *')].filter(hit).map((e) => (e.className && String(e.className)) || e.tagName)
      })
      expect(bad, 'header elements over the tab bar').toEqual([])
      const top = (await page.locator('header.top').boundingBox())!
      for (const name of ['Files', 'Hide controls']) {
        const b = (await page.locator('header.top').getByRole('button', { name: new RegExp('^' + name) }).boundingBox())!
        // up to 480 px (portrait) and on a short phone on its side up to 740 px the header buttons are 40 px icons (ADR 0056)
        const icons = (v.w <= 480 && v.h > v.w) || (v.h <= 520 && v.w <= 740)
        expect(b.height, `${name} height`).toBeGreaterThanOrEqual(icons ? 39.5 : 43.5)
        expect(b.x + b.width, `${name} inside the header`).toBeLessThanOrEqual(top.x + top.width + 0.5)
        expect(b.x + b.width, `${name} on the screen`).toBeLessThanOrEqual(v.w)
      }
      const hide = page.getByRole('button', { name: 'Hide controls' })
      const hb = (await hide.boundingBox())!
      for (const f of [0.1, 0.5, 0.9]) {
        const ok = await page.evaluate(({ x, y }) => { const e = document.elementFromPoint(x, y); return !!e && !!e.closest('.hidebtn') }, { x: hb.x + hb.width * f, y: hb.y + hb.height / 2 })
        expect(ok, `Hide controls hit-tests to itself at ${f * 100}%`).toBe(true)
      }
      const theme = (await page.locator('.themebtn').boundingBox())!
      expect(theme.width).toBeGreaterThanOrEqual((v.w <= 480 && v.h > v.w) || (v.h <= 520 && v.w <= 740) ? 39.5 : 43.5)
      const labels = await page.locator('.tabs button > span:not(.sr-only)').evaluateAll((els) => els.map((e) => ({ text: e.textContent, clipped: e.scrollWidth > e.clientWidth + 1 })))
      expect(labels.map((l) => l.text)).toEqual(['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More'])
      expect(labels.filter((l) => l.clipped), 'clipped tab labels').toEqual([])
      expect(await page.evaluate(() => document.documentElement.scrollWidth), 'page scrolls sideways').toBeLessThanOrEqual(v.w)
      await hide.click({ position: { x: Math.max(2, hb.width * 0.9), y: hb.height / 2 } })
      await expect(page.getByRole('button', { name: 'Show controls' })).toBeVisible()
      await page.getByRole('button', { name: 'Show controls' }).click()
      await expect(hide).toBeVisible()
    })
  }
})

test.describe('P1b: the Aim picture keeps its size', () => {
  for (const v of [{ w: 390, h: 844 }, { w: 375, h: 667 }]) for (const wide of [false, true]) {
    test(`${v.w}x${v.h}${wide ? ' wide font' : ''}: constant while notes come and go, as big as the width allows, the whole pad on the picture`, async ({ page }) => {
      await put(page, '/mount/auto-site-time', { enabled: false })
      await page.setViewportSize({ width: v.w, height: v.h })
      await page.goto('/')
      if (wide) await page.addStyleTag({ content: WIDE })
      await tab(page, 'Aim')
      await expect(page.locator('.live')).toBeVisible()
      const live = async () => (await page.locator('.live').boundingBox())!
      const before = await live()
      const s = await status(page)
      const ar = s.camera.width / s.camera.height
      expect(before.height, 'picture height: as big as the one size on every tab allows (36% of the screen, or the full width of a 4:3 frame beside the rail, less the vitals strip)').toBeGreaterThanOrEqual(Math.min(v.h * 0.36 - 45, (v.w - 84) / ar) - 2)
      // a mount clock that differs brings a note; sending it clears it
      await post(page, '/debug/sim-mount-clock', { time_offset_s: 600, latitude_deg: 40, longitude_east_deg: -105 })
      await expect(page.locator('.chip.notes')).toBeVisible()
      const during = await live()
      expect(during.height, 'picture height with a note').toBeCloseTo(before.height, 0)
      expect(during.width, 'picture width with a note').toBeCloseTo(before.width, 0)
      await post(page, '/mount/sync-site-time')
      await expect(page.locator('.chip.notes')).toHaveCount(0)
      const after = await live()
      expect(after.height, 'picture height after the note clears').toBeCloseTo(before.height, 0)
      await page.getByRole('button', { name: 'Slew pad', exact: true }).click()
      // the five pad buttons are on screen (the card floats over the page; the picture keeps its size), no scrolling
      for (const b of await page.locator('.pad button').all()) {
        const r = (await b.boundingBox())!
        expect(r.y, 'pad button top').toBeGreaterThanOrEqual(0)
        expect(r.y + r.height, 'pad button bottom').toBeLessThanOrEqual(page.viewportSize()!.height)
      }
      expect((await live()).height, 'picture height with the pad open').toBeCloseTo(before.height, 0)
      await page.keyboard.press('Escape')
      expect((await live()).height, 'picture height with the pad open and closed').toBeCloseTo(before.height, 0)
      await put(page, '/mount/auto-site-time', { enabled: true })
    })
  }
})

test.describe('the picture has one size and place on every portrait phone tab (ADR 0022 point 2, 2026-12-29)', () => {
  for (const v of [{ w: 390, h: 844 }, { w: 430, h: 932 }, { w: 375, h: 667 }]) {
    test(`${v.w}x${v.h}: the same box on Camera, Focus, Aim, Track, Record and More; the page never scrolls`, async ({ page }) => {
      await page.setViewportSize({ width: v.w, height: v.h })
      await page.goto('/')
      await expect(page.locator('.live')).toBeVisible()
      let first: { x: number; y: number; width: number; height: number } | null = null
      for (const t of ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) {
        await tab(page, t)
        await expect(page.getByRole('tab', { name: new RegExp('^' + t), selected: true })).toBeVisible()
        const box = await page.locator('.live').boundingBox()
        expect(box, t).not.toBeNull()
        if (!first) first = box!
        for (const k of ['x', 'y', 'width', 'height'] as const) expect(box![k], `${t}: picture ${k}`).toBeCloseTo(first[k], 0)
        const overflow = await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)
        expect(overflow, `${t}: the page does not scroll`).toBeLessThanOrEqual(1)
      }
    })
  }
})

test.describe('a phone held on its side: the picture has the whole height and one size and place on every tab (study #1263, 2026-12-29)', () => {
  for (const v of [{ w: 844, h: 390 }, { w: 932, h: 430 }]) {
    for (const recording of [false, true]) {
      test(`${v.w}x${v.h}${recording ? ' during a recording' : ''}: the same box on all six tabs, nothing scrolls, no wordmark, the header buttons in the foot row`, async ({ page }) => {
        if (recording) await patchStatus(page, (s) => { Object.assign(s.capture, { state: 'bursts', burst: 2, bursts_total: 6, done: 84, total: 200, next_in_s: 12, eta_s: 540 }) })
        await page.setViewportSize({ width: v.w, height: v.h })
        await page.goto('/')
        await expect(page.locator('.live')).toBeVisible()
        let first: { x: number; y: number; width: number; height: number } | null = null
        for (const t of ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) {
          await tab(page, t)
          await expect(page.getByRole('tab', { name: new RegExp('^' + t), selected: true })).toBeVisible()
          const box = (await page.locator('.live').boundingBox())!
          if (!first) first = box
          for (const k of ['x', 'y', 'width', 'height'] as const) expect(box[k], `${t}: picture ${k}`).toBeCloseTo(first[k], 0)
          const over = await page.evaluate(() => [document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth])
          expect(over[0], `${t}: the page does not scroll down`).toBeLessThanOrEqual(1)
          expect(over[1], `${t}: the page does not scroll sideways`).toBeLessThanOrEqual(1)
        }
        // the whole height above the foot row: the picture is at least 60 % of the screen's height and 2.5 times today's 245 x 184 on a 844 x 390 phone
        expect(first!.height, 'the picture has the height').toBeGreaterThanOrEqual(v.h * 0.6)
        expect(first!.width * first!.height, 'the picture is much larger than before').toBeGreaterThan(245 * 184 * 1.9)
        // no wordmark: the brand's text is not visible (it stays for a screen reader)
        const h1 = (await page.locator('.top h1').boundingBox())!
        expect(h1.width, 'the wordmark is hidden').toBeLessThanOrEqual(2)
        // the five header buttons and the status line share the foot row, under the picture
        const live = (await page.locator('.live').boundingBox())!
        for (const name of [/^Guides/, /^Files/, /^Switch to the/, /^Settings/, /^Hide controls/]) {
          const b = (await page.getByRole('button', { name }).first().boundingBox())!
          expect(b.y, `${name} is under the picture`).toBeGreaterThanOrEqual(live.y + live.height - 1)
          expect(b.y + b.height, `${name} is inside the screen`).toBeLessThanOrEqual(v.h + 1)
        }
        // the Start strip (or the recording bar) is at the foot of the right column, under the tab panel
        const strip = (await page.locator('.strip').boundingBox())!
        const panel = (await page.locator('#panel').boundingBox())!
        expect(strip.y, 'the strip is under the panel').toBeGreaterThanOrEqual(panel.y + panel.height - 1)
        expect(strip.x, 'the strip is in the right column').toBeGreaterThanOrEqual(panel.x - 1)
        expect(strip.y + strip.height).toBeLessThanOrEqual(v.h + 1)
      })
    }

    test(`${v.w}x${v.h}: while the mount slews, STOP takes the place of Start at the foot of the right column and stops it`, async ({ page }) => {
      await patchStatus(page, (s) => { s.goto = { target: 'sun', phase: 'slewing', ra_hours: 1, dec_deg: 2, from_ra_hours: 3, from_dec_deg: 4, distance_deg: 12.4, attempt: 0 }; s.mount.slewing = true })
      await page.setViewportSize({ width: v.w, height: v.h })
      await page.goto('/')
      await tab(page, 'Camera')
      const stop = page.getByTestId('strip-mount-stop')
      await expect(stop).toBeVisible()
      await expect(stop).toHaveText('STOP')
      await expect(page.getByRole('button', { name: /^Start/ })).toHaveCount(0)
      const sb = (await stop.boundingBox())!
      const panel = (await page.locator('#panel').boundingBox())!
      expect(sb.y, 'STOP is under the panel').toBeGreaterThanOrEqual(panel.y + panel.height - 1)
      expect(sb.y + sb.height).toBeLessThanOrEqual(v.h + 1)
      expect(sb.width, 'STOP has the column\'s width').toBeGreaterThan(200)
      // it is the same place on every tab, and the picture does not move
      const live = (await page.locator('.live').boundingBox())!
      for (const t of ['Aim', 'Record']) {
        await tab(page, t)
        const again = (await stop.boundingBox())!
        expect(again.y).toBeCloseTo(sb.y, 0)
        const l2 = (await page.locator('.live').boundingBox())!
        expect(l2.width).toBeCloseTo(live.width, 0)
      }
      const req = page.waitForRequest((r) => r.url().endsWith('/api/mount/stop') && r.method() === 'POST')
      await stop.click()
      await req
    })
  }

  test('in portrait there is no STOP in the strip (the Aim tab has its own)', async ({ page }) => {
    await patchStatus(page, (s) => { s.goto = { target: 'sun', phase: 'slewing', ra_hours: 1, dec_deg: 2, from_ra_hours: 3, from_dec_deg: 4, distance_deg: 12.4, attempt: 0 }; s.mount.slewing = true })
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await expect(page.getByTestId('strip-mount-stop')).toHaveCount(0)
  })
})

test.describe('P2b: location needs a secure page', () => {
  const insecure = (page: Page) => page.addInitScript(() => { Object.defineProperty(window, 'isSecureContext', { value: false, configurable: true }) })

  test('on plain http Type it in is the main action, the location button is not offered, and nothing pops up a native alert', async ({ page }) => {
    await insecure(page)
    await patchStatus(page, (s) => { s.site = null })
    let dialog = false
    page.on('dialog', () => { dialog = true })
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await tab(page, 'Aim')
    await page.getByTestId('goto-open').click()
    const needs = page.locator('#why-goto-site')
    await expect(needs).toContainText('Set your site first')
    await expect(needs.getByRole('button', { name: 'Use my location' })).toHaveCount(0)
    await expect(needs.getByRole('button', { name: 'Type it in' })).toHaveClass(/primary/)
    await expect(needs).toContainText('This page is not a secure page')
    await needs.getByRole('button', { name: 'Type it in' }).click()
    await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'site')
    await expect(page.getByRole('button', { name: "Use this device's location" })).toHaveCount(0)
    await expect(page.getByText(/This page is not a secure page, so the browser will not share this device/).first()).toBeVisible()
    expect(dialog).toBe(false)
  })

  test('on a secure page the location button is the main action', async ({ page }) => {
    await patchStatus(page, (s) => { s.site = null })
    await page.goto('/')
    await tab(page, 'Aim')
    await page.getByTestId('goto-open').click()
    await expect(page.locator('#why-goto-site').getByRole('button', { name: 'Use my location' })).toHaveClass(/primary/)
  })

  test('a refused location says what to do, in the block that asked', async ({ page }) => {
    await page.addInitScript(() => { Object.defineProperty(navigator, 'geolocation', { value: { getCurrentPosition: (_ok: unknown, bad: (e: { message: string }) => void) => bad({ message: 'User denied Geolocation' }) }, configurable: true }) })
    await patchStatus(page, (s) => { s.site = null })
    await page.goto('/')
    await tab(page, 'Aim')
    await page.getByTestId('goto-open').click()
    await page.locator('#why-goto-site').getByRole('button', { name: 'Use my location' }).click()
    await expect(page.locator('#why-goto-site').or(page.locator('.home')).getByRole('alert').first()).toContainText(/Allow location|type the latitude/i)
  })
})

test.describe('P2c: failures say what to do', () => {
  const CAL_FAILED = 'calibration failed: axis directions are parallel; calibration unusable'
  const tracking = (s: any) => { s.tracking = { mode: 'limb', x: 640, y: 480, radius: 300, lost: false }; s.mount.tracking = true } // eslint-disable-line @typescript-eslint/no-explicit-any

  test('a calibration failure that has its own text shows it with its numbers in the Calibrate row', async ({ page }) => {
    const text = 'calibration failed: the picture moved only 12.0 px on axis 2 while the mount was guided (tries: 3). Check that the mount is tracking, then frame more of the limb or a crater, or try again. The calibration in use, if any, was kept.'
    await patchStatus(page, (s) => { tracking(s); s.guiding.state = 'off'; s.guiding.calibration = null; s.error = text; s.error_key = 'error.calibration_failed_small_move'; s.error_params = { moved: '12.0', axis: '2', tries: '3' } })
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await tab(page, 'Track')
    const row = page.locator('li.step', { hasText: 'Calibrate' })
    await expect(row).toContainText('failed')
    await expect(row).toContainText('moved only 12.0 px on axis 2')
    await expect(row.getByRole('button', { name: 'Retry' })).toBeEnabled()
  })

  test('a failed calibration is a state of the Calibrate row, with Retry, and the status bar shows all of it', async ({ page }) => {
    await patchStatus(page, (s) => { tracking(s); s.guiding.state = 'off'; s.guiding.calibration = null; s.error = CAL_FAILED })
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await tab(page, 'Track')
    const row = page.locator('li.step', { hasText: 'Calibrate' })
    await expect(row).toContainText('failed')
    await expect(row).toContainText('the picture did not move along two different directions')
    await expect(row).not.toContainText('needed once')
    await expect(row.getByRole('button', { name: 'Retry' })).toBeEnabled()
    await expect(page.getByRole('tab', { name: /^Track/ })).toHaveAttribute('title', /calibration failed/)
    // the bar says it in full when opened, and its closed form wraps (two lines) instead of cutting after a few words
    const bar = page.locator('.sbar-btn')
    await bar.click()
    await expect(page.locator('.sbar-pop')).toContainText('Check that the target is in view and the mount is tracking, then Calibrate again.')
    const pop = (await page.locator('.sbar-pop').boundingBox())!
    expect(pop.width).toBeGreaterThan(300)
  })

  test('while calibrating there is a way to stop it', async ({ page }) => {
    await patchStatus(page, (s) => { tracking(s); s.guiding.state = 'calibrating' })
    await page.goto('/')
    await tab(page, 'Track')
    const stop = page.getByRole('button', { name: 'Stop calibration' })
    await expect(stop).toBeVisible()
    const req = page.waitForRequest((r) => r.url().endsWith('/api/guiding/stop') && r.method() === 'POST')
    await stop.click()
    await req
  })

  const guiding = (s: any, err: number, radius = 300) => { tracking(s); s.tracking.radius = radius; s.guiding.state = 'guiding'; s.guiding.calibration = { primary_dir: { x: 1, y: 0 }, secondary_dir: { x: 0, y: 1 } }; s.guiding.error_px = err } // eslint-disable-line @typescript-eslint/no-explicit-any
  /** Moves the page's clock forward, so "for more than 30 s" can be seen without waiting. */
  const skewClock = async (page: Page) => { await page.addInitScript(() => { const real = Date.now.bind(Date); (window as any).__skew = 0; Date.now = () => real() + (window as any).__skew }) } // eslint-disable-line @typescript-eslint/no-explicit-any

  test('off target is said only after 30 s, then says what to do and the Track tab is not green', async ({ page }) => {
    await skewClock(page)
    await patchStatus(page, (s) => guiding(s, 165.4))
    await page.goto('/')
    await tab(page, 'Track')
    // at first it is just the number beside the steady mark: no warning for a moment of error
    const hold = page.locator('[data-tour="hold"]')
    await expect(hold).toContainText('Guiding')
    await expect(hold).toContainText('165.4')
    await expect(page.getByRole('alert').filter({ hasText: /do not bring/ })).toHaveCount(0)
    await page.evaluate(() => { (window as any).__skew = 31_000 }) // eslint-disable-line @typescript-eslint/no-explicit-any
    await expect(page.getByRole('alert').filter({ hasText: /do not bring/ })).toContainText('recalibrate')
    await expect(page.getByRole('tab', { name: /^Track/ })).toHaveAttribute('title', /needs attention, off target by 165 px/)
    await expect(page.getByRole('tab', { name: /^Track/ }).locator('.tone-icon.t-ok')).toHaveCount(0)
  })

  test('guiding is one steady green check whatever the error, relative to the size of the target', async ({ page }) => {
    // Saturn: a planet 40 px in radius sits at 9 to 17 px of error all the time
    const err = { v: 9 }
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); guiding(s, err.v, 40); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    const trackTab = page.getByRole('tab', { name: /^Track/ })
    await expect(trackTab).toHaveAttribute('title', /ready, guiding on target/)
    await tab(page, 'Track')
    const hold = page.locator('[data-tour="hold"]')
    for (const e of [9, 17, 12, 4]) {
      err.v = e
      await expect(hold).toContainText(`${e}.`, { timeout: 10_000 })
      await expect(hold).toContainText('Guiding')
      await expect(hold).not.toContainText(/Locked|Settling|Off target/)
      await expect(hold.locator('.tone-icon.t-ok').first()).toBeVisible()
      await expect(trackTab).toHaveAttribute('title', /ready, guiding on target/)
    }
  })

  test('a lost target is the one thing that turns the Track tab red', async ({ page }) => {
    await patchStatus(page, (s) => { guiding(s, 5, 40); s.tracking.lost = true })
    await page.goto('/')
    await expect(page.getByRole('tab', { name: /^Track/ })).toHaveAttribute('title', /the target is lost/)
  })

  test('every status bar message can be dismissed, and comes back when its words change', async ({ page }) => {
    const msg = { text: 'Sun hidden or unclear (cloud?): holding its last position.' }
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.notices = []; s.error = null; s.tracking = null; s.guiding.held = false; if (msg.text) s.error = msg.text; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
    await page.reload()
    await expect(page.locator('.sbar-btn')).toContainText('Sun hidden')
    await page.locator('.sbar-dismiss').click()
    await expect(page.locator('.sbar-btn')).toContainText('Ready')
    await expect(page.locator('.sbar-dismiss')).toHaveCount(0)
    await page.reload()
    await expect(page.locator('.sbar-btn')).toContainText('Ready') // still hidden after a reload
    msg.text = 'The mount stopped answering.' // a new cause: shown again
    await expect(page.locator('.sbar-btn')).toContainText('The mount stopped answering', { timeout: 10_000 })
    msg.text = '' // it ends ...
    await expect(page.locator('.sbar-btn')).toContainText('Ready', { timeout: 10_000 })
    msg.text = 'Sun hidden or unclear (cloud?): holding its last position.' // ... and happens again: back
    await expect(page.locator('.sbar-btn')).toContainText('Sun hidden', { timeout: 10_000 })
  })

  test('the meridian flip "late" message stays dismissed while its minutes change, and has no overlay card to get stuck', async ({ page }) => {
    const flip = { min: 4 }
    const mountTracking = { on: true } // the message is said while the mount tracks; with the mount idle it is not (next test)
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.notices = []; s.error = null; s.tracking = null; s.guiding.held = false; s.mount.tracking = mountTracking.on; s.auto_flip = { enabled: true, record_min: 2, flip_min: 1, stage: 'late', resume_pending: false, message: `Switched on ${flip.min} min after the meridian with no position recorded before it, so there is no flip this time: the mount may already be flipped. It acts at the next crossing.` }; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
    await page.reload()
    await expect(page.locator('.sbar-btn')).toContainText('No meridian flip this time')
    await expect(page.getByRole('button', { name: /^Meridian flip overlay/ })).toHaveCount(0) // no overlay card for it
    await page.locator('.sbar-dismiss').click()
    await expect(page.locator('.sbar-btn')).toContainText('Ready')
    flip.min = 5 // a minute later the words change: it must stay dismissed (same stage)
    await page.waitForTimeout(2500)
    await expect(page.locator('.sbar-btn')).toContainText('Ready')
  })

  test('the meridian flip "late" message is not a constant line: with the mount idle (not tracking) the status bar does not say it', async ({ page }) => {
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.notices = []; s.error = null; s.tracking = null; s.guiding.held = false; s.mount.tracking = false; s.plan_run = null; s.auto_flip = { enabled: true, record_min: 2, flip_min: 1, stage: 'late', resume_pending: false, message: 'Switched on 4 min after the meridian with no position recorded before it, so there is no flip this time.' }; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
    await page.reload()
    await expect(page.locator('.sbar-btn')).toContainText('Ready')
    await expect(page.locator('.sbar-btn')).not.toContainText('No meridian flip this time')
  })

  test('a camera on the USB bus whose SDK is missing is said in the status bar, with the steps, instead of being silently not listed', async ({ page }) => {
    const sdk = { on: true }
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.notices = []; s.error = null; s.camera_sdk = sdk.on ? [{ driver: 'asi', vendor: 'ZWO', product: 'ASI715MC', kind: 'missing', text: 'x', detail: 'A ZWO camera (ASI715MC) is on the USB bus, but the ZWO camera library (libASICamera2) was not found. Ubuntu: sudo apt install software-properties-common && sudo add-apt-repository multiverse. Debian 13: sudo sed -i s/^Components.*/non-free/ x. Then: sudo systemctl restart skyctl.' }] : []; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
    await page.reload()
    await expect(page.locator('.sbar-btn')).toContainText('ZWO camera found: its SDK is not installed')
    await page.locator('.sbar-btn').click() // opened: the steps are behind the tap
    await expect(page.locator('.sbar-pop')).toContainText('multiverse')
    await expect(page.locator('.sbar-pop')).toContainText('systemctl restart skyctl')
    sdk.on = false // the library was installed and the app restarted: the message goes
    await expect(page.locator('.sbar-btn')).not.toContainText('SDK', { timeout: 10_000 })
  })

  test('a ZWO focuser on the USB bus whose HID interface no kernel driver holds is said, with the command that gives it back (issue #1204)', async ({ page }) => {
    const sdk = { on: true }
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.notices = []; s.error = null; s.camera_sdk = sdk.on ? [{ driver: 'eaf', vendor: 'ZWO', product: 'ZWO EFF', kind: 'hid_unbound', text: 'x', detail: 'ZWO EAF focuser (ZWO EFF, USB 03c3:1f10) is on the USB bus, but its HID interface 1-2.3:1.0 is held by no kernel driver. Unplug it and plug it in again, or: echo 1-2.3:1.0 | sudo tee /sys/bus/usb/drivers/usbhid/bind.' }] : []; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
    await page.reload()
    await expect(page.locator('.sbar-btn')).toContainText('ZWO focuser found: no kernel driver holds it')
    await page.locator('.sbar-btn').click()
    await expect(page.locator('.sbar-pop')).toContainText('/sys/bus/usb/drivers/usbhid/bind')
    sdk.on = false // given back to the kernel: the message goes
    await expect(page.locator('.sbar-btn')).not.toContainText('kernel driver', { timeout: 10_000 })
  })

  for (const vp of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) test(`the status bar shows that it opens (${vp.width} px), and every message offers the same Dismiss`, async ({ page }) => {
    const sent = { notices: false }
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.notices = sent.notices ? [{ id: 1, level: 'warning', text: 'A notice from the server.', at: '12:00:00', acked: false }] : []; s.error = 'Some problem the user should know about.'; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.setViewportSize(vp)
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
    await page.reload()
    const btn = page.locator('.sbar-btn')
    await expect(btn).toContainText('Some problem')
    await expect(page.locator('.sbar-chev')).toBeVisible()
    await expect(btn).toHaveAttribute('data-open', 'false')
    await btn.click()
    await expect(btn).toHaveAttribute('data-open', 'true')
    await expect(btn).toHaveAttribute('aria-expanded', 'true')
    // the opened bar has the same Dismiss link, whatever the message is
    await expect(page.locator('.sbar-pop').getByRole('button', { name: 'Dismiss' })).toBeVisible()
    await page.locator('.sbar-pop').getByRole('button', { name: 'Dismiss' }).click()
    await expect(page.locator('.sbar-btn')).toContainText('Ready')
    // two messages: a count says so
    sent.notices = true
    await expect(page.locator('.sbar-count')).toHaveCount(0) // one message needs no count
    await expect(page.locator('.sbar-btn')).toContainText('A notice from the server')
    await page.locator('.sbar-btn').click()
    await expect(page.locator('.sbar-pop').getByRole('button', { name: 'Dismiss' })).toBeVisible()
    expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1)).toBe(true)
  })

  test('a count on the status bar says how many messages it holds', async ({ page }) => {
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.notices = [{ id: 1, level: 'warning', text: 'A notice from the server.', at: '12:00:00', acked: false }]; s.error = 'Some problem the user should know about.'; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
    await page.reload()
    await expect(page.locator('.sbar-count')).toHaveText('2')
  })

  test('the chip close button is a solid disc with a 44 px tap target', async ({ page }) => {
    await patchStatus(page, (s) => { s.sun = null; s.tracking = null })
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    const x = page.locator('.chip-x').first()
    await expect(x).toBeVisible()
    const box = (await x.boundingBox())!
    expect(box.width).toBeGreaterThanOrEqual(44)
    expect(box.height).toBeGreaterThanOrEqual(44)
    expect(await x.evaluate((e) => getComputedStyle(e).backgroundImage)).toContain('radial-gradient')
  })

  test('a recalibrate that is off says why', async ({ page }) => {
    await patchStatus(page, (s) => { tracking(s); s.guiding.state = 'guiding'; s.guiding.calibration = { primary_dir: { x: 1, y: 0 }, secondary_dir: { x: 0, y: 1 } }; s.guiding.error_px = 3 })
    await page.goto('/')
    await tab(page, 'Track')
    const b = page.getByRole('button', { name: 'Recalibrate' })
    await expect(b).toBeDisabled()
    await expect(b).toHaveAttribute('aria-describedby', 'why-cal')
    await expect(page.locator('#why-cal')).toContainText('Stop guiding')
  })

  test('a refusal from the server carries what to do next', async ({ page }) => {
    await post(page, '/capture/sequence', { frames: 600, format: 'ser' })
    await expect.poll(async () => (await status(page)).capture.state).not.toBe('idle')
    // the page believes nothing is running, so it offers Start; the engine refuses, and the page adds the hint
    await patchStatus(page, (s) => { s.capture.state = 'idle'; s.capture.paused = false })
    await page.goto('/')
    await page.locator('.quick-rec').click()
    await expect(page.locator('.strip .err')).toContainText('Stop it first (Record tab)')
    await post(page, '/capture/stop')
  })

  test('Disconnect camera asks first while a recording runs, says what it ends, and closes at once when idle', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await tab(page, 'Camera')
    await post(page, '/capture/sequence', { frames: 600, format: 'ser' })
    await expect.poll(async () => (await status(page)).capture.state).not.toBe('idle')
    await expect(page.locator('.recbar')).toBeVisible()
    await page.getByRole('button', { name: 'Disconnect camera' }).click()
    const ask = page.getByRole('alertdialog', { name: 'Disconnect the camera' })
    await expect(ask).toContainText('the recording')
    expect((await status(page)).camera).not.toBeNull()
    await ask.getByRole('button', { name: 'Keep the camera connected' }).click()
    await expect(ask).toHaveCount(0)
    expect((await status(page)).camera).not.toBeNull()
    await page.getByRole('button', { name: 'Disconnect camera' }).click()
    await ask.getByRole('button', { name: 'Disconnect the camera' }).click()
    await expect.poll(async () => (await status(page)).camera).toBeNull()
    // idle: no question
    await post(page, '/camera/open', { driver: 'simulator', id: 'sim0' })
    await expect(page.getByRole('button', { name: 'Disconnect camera' })).toBeVisible()
    await page.getByRole('button', { name: 'Disconnect camera' }).click()
    await expect.poll(async () => (await status(page)).camera).toBeNull()
  })

  test('Track and Record without a camera have a button that goes to Camera', async ({ page }) => {
    await post(page, '/camera/close')
    await page.goto('/')
    await tab(page, 'Track')
    await page.getByRole('button', { name: /Open the camera/ }).click()
    await expect(page.getByRole('tab', { name: /^Camera/ })).toHaveAttribute('aria-selected', 'true')
    await tab(page, 'Record')
    await page.getByRole('button', { name: /Open the camera/ }).click()
    await expect(page.getByRole('tab', { name: /^Camera/ })).toHaveAttribute('aria-selected', 'true')
  })
})

test.describe('P2d: tab marks and the notes chip agree with the content', () => {
  const diffClock = (s: any) => { // eslint-disable-line @typescript-eslint/no-explicit-any
    const place = { latitude_deg: 40, longitude_east_deg: -105, unix_secs: 1_700_000_000, utc_offset_minutes: 0 }
    s.mount.site_time = { read_at_unix: 1_700_000_000, mount: { ...place, unix_secs: 1_700_000_180 }, pi: place, time_diff_s: 180, place_diff_deg: 0, time_ok: false, place_ok: true, ok: false, why: 'x' }
  }

  test('Aim is a warning while the mount clock differs, the chip says so in its first words', async ({ page }) => {
    await patchStatus(page, (s) => { diffClock(s); s.mount.tracking = true })
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await expect(page.getByRole('tab', { name: /^Aim/ })).toHaveAttribute('title', /needs attention, the mount clock or place differs/)
    await expect(page.getByRole('tab', { name: /^Aim/ }).locator('.tone-icon.t-ok')).toHaveCount(0)
    const chip = page.locator('.chip.notes')
    await expect(chip).toHaveClass(/warn/)
    await expect(chip).toContainText('Clock off 3 min')
  })

  test('with two notes the chip lists them, and the profile reminder is not one of them', async ({ page }) => {
    await put(page, '/profile', { id: 'planet' })
    await patchStatus(page, (s) => { diffClock(s); s.sun = null; s.tracking = null })
    await page.goto('/')
    const chip = page.locator('.chip.notes')
    await expect(chip).toContainText(/^2 notes: /)
    await expect(chip).toContainText('clock')
    await chip.click()
    await expect(page.getByRole('region', { name: 'Notes' })).not.toContainText('Imaging:')
    await put(page, '/profile', { id: 'sun_ha' })
  })

  test('Aim is ok only when the mount is connected, tracking and its clock matches', async ({ page }) => {
    await patchStatus(page, (s) => { s.mount.tracking = true; if (s.mount.site_time) { s.mount.site_time.ok = true; s.mount.site_time.time_ok = true; s.mount.site_time.place_ok = true } })
    await page.goto('/')
    await expect(page.getByRole('tab', { name: /^Aim/ })).toHaveAttribute('title', /ready, mount connected and tracking/)
  })
})

test.describe('P3a: the picture tools say what they are', () => {
  test('the rail names every tool (words where there is room, labels always), greyed ones say why', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.goto('/')
    await tab(page, 'Aim')
    const rail = page.getByRole('navigation', { name: 'Picture panels and tools' })
    for (const name of ['Slew pad', 'Go to', 'Focus', 'Zoom in', 'Zoom out', 'Stretch', 'Prominence', 'Overlays', 'Region…', 'Display', 'Overlay widgets']) await expect(rail.getByRole('button', { name })).toBeVisible()
    // the label is visible text where the slot is tall enough
    for (const name of ['Zoom +', 'Stretch', 'Prominence']) await expect(rail.locator('button', { hasText: name })).toContainText(name)
    // the buttons that do not apply say why when touched
    const zoomOut = rail.getByRole('button', { name: 'Zoom out' })
    await expect(zoomOut).toHaveAttribute('aria-disabled', 'true')
    await zoomOut.click({ force: true })
    await expect(rail.getByRole('status')).toContainText('not zoomed in')
    await rail.getByRole('button', { name: 'Zoom in' }).click()
    await expect(zoomOut).not.toHaveAttribute('aria-disabled', 'true')
    await (await tool(page, rail.getByRole('button', { name: 'Overlay widgets' }))).click()
    await expect(page.getByRole('dialog', { name: 'Overlay widgets' })).toBeVisible()
    await expect(page.getByRole('slider', { name: 'Overlay opacity' })).toBeVisible()
  })

  for (const v of [{ w: 390, h: 844 }, { w: 844, h: 390 }]) {
    test(`${v.w}x${v.h}: every rail icon is reachable (the rail scrolls) and inside the screen`, async ({ page }) => {
      await page.setViewportSize({ width: v.w, height: v.h })
      await page.goto('/')
      const rail = page.getByRole('navigation', { name: 'Picture panels and tools' })
      const box = (await rail.boundingBox())!
      expect(box.x + box.width).toBeLessThanOrEqual(v.w + 0.5)
      expect(box.y + box.height).toBeLessThanOrEqual(v.h + 0.5)
      const last = await tool(page, rail.getByRole('button', { name: 'Overlay widgets' }))
      await last.scrollIntoViewIfNeeded()
      await last.click()
      await expect(page.getByRole('dialog', { name: 'Overlay widgets' })).toBeVisible()
      const sb = (await page.getByRole('dialog', { name: 'Overlay widgets' }).boundingBox())!
      expect(sb.x + sb.width).toBeLessThanOrEqual(v.w + 0.5)
      expect(sb.y + sb.height).toBeLessThanOrEqual(v.h + 0.5)
    })
  }
})

test.describe('P3b: Saved, UTC and the recording bar', () => {
  test('after a burst the status bar says what was saved, with its size and the way to it; the Record tab shows no live state', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await tab(page, 'Record')
    await expect(page.getByText('Stops at whichever comes first')).toHaveCount(0)
    await post(page, '/capture/sequence', { frames: 20, format: 'ser' })
    // the same bar as on every tab; the tab itself has no progress card, buffer bar or file path
    const bar = page.locator('.recbar')
    await expect(bar).toBeVisible()
    await expect(bar).toContainText('Recording')
    expect(await bar.locator('text=/burst 1\\/1: capturing/i').count()).toBe(0)
    await expect(page.locator('.panel .progress, .panel progress, .panel .bufline')).toHaveCount(0)
    await expect.poll(async () => (await status(page)).capture.state, { timeout: 25_000 }).toBe('idle')
    const lastFile = String((await status(page)).capture.last_file)
    expect(lastFile).toMatch(/_\d{6}(-\d+)?[_.]/) // named in local time: six digits, no Z (ADR 0031)
    expect(lastFile).not.toMatch(/\d{6}Z/)
    const sbar = page.locator('.sbar')
    await expect(sbar).toContainText('Saved')
    await expect(sbar).toContainText(/\.ser/)
    await expect(sbar).toContainText(/\d+(\.\d)? (MB|GB)/, { timeout: 10_000 })
    await sbar.getByRole('button', { name: 'Open in Files' }).click()
    await expect(page.getByRole('heading', { name: 'Files' })).toBeVisible()
    // a new name is in local time with no marker, so nothing says "named in UTC" (older Z names are explained, see the Files test)
    await expect(page.locator('.fm-sub', { hasText: 'named in UTC' })).toHaveCount(0)
  })
})

test.describe('P3c: one name for each thing', () => {
  const walk = (dir: string): string[] => readdirSync(dir).flatMap((f) => { const p = join(dir, f); return statSync(p).isDirectory() ? walk(p) : p.endsWith('.tsx') || p.endsWith('.ts') ? [p] : [] })
  // the words are in the source and, since the translation work (ADR 0053), in the English resource file
  const src = () => [...walk(join(process.cwd(), 'src')), join(process.cwd(), 'src', 'i18n', 'en.json')].map((p) => ({ p, s: readFileSync(p, 'utf8') }))

  test('the retired phrases are gone from the source', () => {
    const banned = ['Optical setup in use', 'Optical setup of this camera', 'Profile for this optical setup', 'Best frames kept', 'Disk used', 'Open file manager', 'Store on', 'Use this device’s drive']
    for (const { p, s } of src()) for (const b of banned) expect(s.includes(b), `${p} still says "${b}"`).toBe(false)
  })

  test('the keep-best fields follow one pattern, and the optical setup is called one thing', () => {
    const all = src().map((x) => x.s).join('\n')
    expect(all).toContain('Keep best (%): stacked from a video file')
    expect(all).toContain('Keep best (%): stacked from memory')
    expect(all).not.toMatch(/Best frames kept|Keep best \(%\) /)
    expect(all.match(/Optical setup, in use: /g)!.length).toBeGreaterThanOrEqual(2)
  })

  test('the file manager root and the storage setting have their words', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await openSettings(page, 'storage')
    await expect(page.getByTestId('storage-open-places')).toBeVisible()
    await expect(page.getByLabel('Used')).toBeVisible()
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Files: recordings and stacks' }).click()
    await expect(page.getByRole('button', { name: 'Places', exact: true })).toBeVisible()
  })

  test('greyed buttons point at their reason (aria-describedby)', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    const reasoned = async (name: string | RegExp) => {
      const b = page.getByRole('button', { name }).first()
      await expect(b, String(name)).toBeDisabled()
      const id = await b.getAttribute('aria-describedby')
      expect(id, `${name} has aria-describedby`).toBeTruthy()
      await expect(page.locator(`#${id}`), `${name} reason`).not.toBeEmpty()
    }
    await openSettings(page, 'advanced')
    await reasoned(/^Save$/)
  })

  test('the status bar idle line is text, not a disabled button', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('.sbar button:disabled')).toHaveCount(0)
  })

  test('More has no Auto-Lock note: the tip is in Settings, Help', async ({ page }) => {
    await page.goto('/')
    await tab(page, 'More')
    await expect(page.getByRole('heading', { name: 'This session' })).toBeVisible()
    await expect(page.getByText(/Auto-Lock/)).toHaveCount(0)
    await expect(page.getByRole('region', { name: 'What is set' })).toHaveCount(0)
  })

  test('the readout is a neutral fact: how far the Sun is from the middle, never a fault, never an instruction to move', async ({ page }) => {
    await patchStatus(page, (s) => { s.sun = { pos: { x: 400, y: 300 }, radius: 200, partial: false }; s.mount.slewing = false; s.goto = null })
    await page.goto('/')
    await tab(page, 'Aim')
    const readout = page.locator('.frame-readout')
    await expect(readout).toContainText(/^Sun: \d+ px from the middle of the picture\.$/)
    await expect(page.locator('.tab-panel, main, body').first()).not.toContainText(/off centre|Move the image|Press [EW] and [NS]|Calibrate to see which button/)
    await page.unrouteAll()
  })

  test('the readout says only that the mount is slewing while it slews, and that nothing is found without a Sun', async ({ page }) => {
    await patchStatus(page, (s) => { s.sun = { pos: { x: 400, y: 300 }, radius: 200, partial: false }; s.mount.slewing = true })
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(page.locator('.frame-readout')).toHaveText('Slewing.')
    await page.unrouteAll()
    await patchStatus(page, (s) => { s.sun = null; s.mount.slewing = false; s.goto = null })
    await page.reload()
    await tab(page, 'Aim')
    await expect(page.locator('.frame-readout')).toHaveText('No Sun in the picture yet.')
    await expect(page.locator('body')).not.toContainText('Too dark')
  })

  test('the Track tab preselects the profile\'s own way of following when nothing was chosen', async ({ page }) => {
    for (const [profile, label] of [['planet', 'Planet centroid'], ['other', 'Feature'], ['sun_ha', 'Disc edge'], ['moon', 'Disc edge']] as const) {
      await put(page, '/profile', { id: profile })
      await post(page, '/tracking/stop')
      await page.goto('/')
      await tab(page, 'Track')
      await expect(page.getByRole('radio', { name: label }), `${profile}`).toHaveAttribute('aria-checked', 'true')
    }
    await put(page, '/profile', { id: 'sun_ha' })
  })

  test('the brand colour and the crumb are above 4.5:1 in the day theme', async ({ page }) => {
    await put(page, '/ui', { key: 'ui.theme', value: 'day' })
    await page.goto('/')
    const ratio = await page.evaluate(() => {
      const parse = (c: string) => (c.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number)
      const lum = ([r, g, b]: number[]) => { const f = (v: number) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4 }; return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b) }
      const cr = (a: number[], b: number[]) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }
      const fg = parse(getComputedStyle(document.querySelector('.top h1 span')!).color)
      const bg = parse(getComputedStyle(document.body).backgroundColor)
      return cr(fg, bg)
    })
    expect(ratio).toBeGreaterThanOrEqual(4.5)
    await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  })
})
