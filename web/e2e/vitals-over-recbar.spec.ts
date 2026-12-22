import { expect, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Issue #1024: with no picture yet (the stream has not delivered a frame) the vitals cells must not lie over the recording bar and take its taps.
// The picture's stream is held back so there is no frame, whatever the machine's speed.
const SIZES = [[820, 1180], [1180, 820], [390, 844], [844, 390], [320, 640]] as const
for (const [w, h] of SIZES) {
  test.describe(`${w} x ${h} no picture`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== 'phone', 'touch layouts only'); await resetSimulators(page) })
    test.afterEach(async ({ page }) => { await stopCapture(page); await page.request.put('/api/capture/after-burst', { data: { mode: 'video' } }) })
    test('the recording bar is tapped for real and the vitals do not cover it', async ({ page }) => {
      await page.route('**/stream.mjpg*', () => { /* never answered: no picture */ })
      expect((await page.request.post('/api/capture/bursts', { data: { name: 'bar', frames: 400, interval_s: 40, format: 'ser', bursts: 400 } })).ok()).toBe(true)
      await page.goto('/')
      const bar = page.locator('.recbar')
      await expect(bar).toBeVisible({ timeout: 15_000 })
      const vitals = page.getByTestId('vitals')
      await expect(vitals).toBeVisible()
      await page.waitForTimeout(500) // the layout settles
      if (process.env.VITALS_SHOTS) await page.screenshot({ path: `${process.env.VITALS_SHOTS}/${w}x${h}.png` })
      const b = (await bar.boundingBox())!
      const v = (await vitals.boundingBox())!
      // the two boxes do not overlap (the vitals are above the bar, or beside it, never on it)
      const overlap = Math.min(b.x + b.width, v.x + v.width) - Math.max(b.x, v.x) > 1 && Math.min(b.y + b.height, v.y + v.height) - Math.max(b.y, v.y) > 1
      expect(overlap, `bar ${JSON.stringify(b)} vitals ${JSON.stringify(v)}`).toBe(false)
      // the topmost thing at the bar's tap targets is the bar's own
      for (const sel of ['.recbar .t2', '.recbar .rec-stop']) {
        const r = (await page.locator(sel).first().boundingBox())!
        const own = await page.evaluate(([x, y, s]) => { const e = document.elementFromPoint(x as number, y as number); return !!e && !!e.closest(s as string) }, [r.x + r.width / 2, r.y + r.height / 2, sel])
        expect(own, `${sel} is covered`).toBe(true)
      }
      // a real tap on the bar's text reaches it (nothing is dispatched)
      await page.locator('.recbar .t2').first().click({ timeout: 5000 })
    })
  })
}
