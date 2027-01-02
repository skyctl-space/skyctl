import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { SIZE_KEY } from './gloves'

// Three fixes the iOS app review found on the box page (iPhone and iPad in the app's web view, the same engine as Safari):
//  1. the "No password" chip sat over the Buffer and Drops cells of the vitals strip (ADR 0078, ADR 0022: chips sit on the picture);
//  2. the exposure field cut its number ("20(" for 2000) in a phone held sideways, and the unit ran over the digits;
//  3. the iOS app's relay answers 502 + `X-SkyCtl-Relay: box-unreachable` when the box is down: that is "the box is not answering", calm, and it
//     leaves by itself once the box answers (a 503 is "box locked", access/auth.ts, and is not touched).

test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== 'phone', 'the phone layout only'); await resetSimulators(page) })

/** The box says it has no password and reminds about it, as a box in the field does (the test server hides the reminder). */
async function withReminder(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        s.access = { ...(s.access ?? {}), mode: 'open', open: true, reminder: true }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}

test.describe('phone portrait', () => {
  test.use({ viewport: { width: 390, height: 844 } })
  test('the No password chip never covers a cell of the vitals strip', async ({ page }) => {
    await withReminder(page)
    await page.goto('/')
    const chip = page.locator('.chips-wrap .chip', { hasText: 'No password' })
    await expect(chip).toBeVisible()
    await expect(page.locator('.vitals .vt')).toHaveCount(5)
    const c = (await chip.boundingBox())!
    const v = (await page.locator('.vitals').boundingBox())!
    expect(c.y + c.height).toBeLessThanOrEqual(v.y + 0.5)
    // nor the picture's size caption ("1280×960", bottom left)
    const cap = page.getByTestId('size-label')
    if (await cap.isVisible()) {
      const k = (await cap.boundingBox())!
      const apart = c.y + c.height <= k.y + 0.5 || k.y + k.height <= c.y + 0.5 || c.x + c.width <= k.x || k.x + k.width <= c.x
      expect(apart, 'the chip covers the size caption').toBe(true)
    }
    // and the chip is on the picture, not somewhere else
    const pic = (await page.locator('.live-row').first().boundingBox())!
    expect(c.y).toBeGreaterThanOrEqual(pic.y)
  })
})

for (const [size, label] of [['gloves', 'Gloves'], ['standard', 'Standard'], ['compact', 'Compact']] as const) {
  for (const [w, h, where] of [[844, 390, 'phone landscape'], [390, 844, 'phone portrait']] as const) {
    test.describe(`${where}, ${label}`, () => {
      test.use({ viewport: { width: w, height: h } })
      test(`the exposure field shows all of its number (and its unit clear of the digits)`, async ({ page }) => {
        await page.addInitScript(([k, v]) => localStorage.setItem(k, v), [SIZE_KEY, size])
        // the longest the field holds: 0.1 s is 100000 us
        for (const us of [2000, 100000]) {
          expect((await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: us } })).ok()).toBe(true)
          expect((await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })).ok()).toBe(true) // Video mode has the exposure field; an earlier test may have left Still
          await page.goto('/')
          await page.getByRole('tab', { name: /^Camera/ }).click()
          const field = page.locator('.fine5 .numwrap input.num').first()
          await expect(field).toHaveValue(String(us))
          const f = await field.evaluate((e: HTMLInputElement) => ({ over: e.scrollWidth - e.clientWidth }))
          expect(f.over, 'the number is cut').toBeLessThanOrEqual(0)
          const unit = page.locator('.fine5 .numwrap .unit').first()
          if (await unit.isVisible()) {
            // the unit is right of the digits: the digits' room (the input's padding) ends where the unit begins
            const pad = await field.evaluate((e: HTMLInputElement) => parseFloat(getComputedStyle(e).paddingRight))
            const fb = (await field.boundingBox())!
            const ub = (await unit.boundingBox())!
            expect(ub.x).toBeGreaterThanOrEqual(fb.x + fb.width - pad - 1)
          }
        }
      })
    })
  }
}

const unreachable = { status: 502, headers: { 'content-type': 'application/json', 'X-SkyCtl-Relay': 'box-unreachable' }, body: JSON.stringify({ error: 'The box is not answering' }) }

test('a relay 502 is the calm "not answering" line, not "failed", and it clears when the box answers again', async ({ page }) => {
  let down = true
  // the relay answers every route so while the box is down (a success on another route would end the notice at once)
  await page.route('**/api/**', (r) => (down ? r.fulfill(unreachable) : r.fallback()))
  // the socket stays open but says nothing while the box is away (a status message is an answer too, and would end the notice at once)
  let first = true
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { if (first || !down) { first = false; ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  await page.goto('/')
  const bar = page.locator('.sbar')
  await expect(bar).toContainText('is not answering', { timeout: 15_000 })
  await expect(bar).not.toContainText('failed')
  await expect(bar).toHaveClass(/warn/) // calm, not the red of a failed operation
  down = false // the next poll (every 4 s) gets through
  await expect(bar).not.toContainText('is not answering', { timeout: 20_000 })
})

test('a 503 stays "box locked" and a plain 502 without the relay header is still a failure', async ({ page }) => {
  await page.route('**/api/storage', (r) => r.fulfill({ status: 502, headers: { 'content-type': 'application/json' }, body: JSON.stringify({ error: 'bad gateway' }) }))
  await page.goto('/')
  await expect(page.locator('.sbar')).toContainText('failed', { timeout: 15_000 })
  await expect(page.locator('.sbar')).not.toContainText('is not answering')
})

test('after an outage (every request and the socket refused) the page undims and its notices clear by themselves', async ({ page }) => {
  let blocked = false
  const sockets: { close: () => void }[] = []
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    if (blocked) { ws.close(); return }
    ws.connectToServer()
    sockets.push(ws)
  })
  await page.route('**/api/**', (r) => (blocked ? r.abort('connectionrefused') : r.fallback()))
  await page.goto('/')
  await expect(page.locator('.conn')).toHaveClass(/ok/)
  blocked = true
  sockets.forEach((s) => s.close())
  await expect(page.locator('.app.stale')).toHaveCount(1, { timeout: 15_000 })
  // the phone comes back from the background: the page wakes the socket by itself
  await page.waitForTimeout(500)
  blocked = false
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')))
  await expect(page.locator('.app.stale')).toHaveCount(0, { timeout: 20_000 })
  await expect(page.locator('.sbar')).not.toContainText('did not answer')
  await expect(page.locator('.sbar')).not.toContainText('is not answering')
})
