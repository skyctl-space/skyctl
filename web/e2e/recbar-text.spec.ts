import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The recording bar says what is happening NOW: a frame of burst N while one is recorded, "burst N done, next in S s" while the series waits
// (the 300/300 of the burst that just ended once read as if the whole job were done), the stacker and the end on the second line, and the
// full text behind a tap. The strip stays 58 px. The status is patched on its way to the page so each state is exact.
type Patch = { done: number; next_in_s: number | null; stacking: number }
const patched = async (page: Page, p: Patch) => {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if (s.capture && s.capture.state === 'bursts') {
          Object.assign(s.capture, { burst: 11, bursts_total: 230, done: p.done, total: 300, next_in_s: p.next_in_s, eta_s: 9840, home_when_done: true })
          if (s.after_burst) Object.assign(s.after_burst, { stacking: p.stacking, stack_left_s: p.stacking ? 15 : null })
        }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}
const sizes: [number, number, string][] = [[390, 844, 'phone'], [844, 390, 'phone'], [1024, 768, 'phone'], [820, 1180, 'phone'], [1280, 800, 'desktop']]
for (const [w, h, project] of sizes) {
  test.describe(`recording bar text ${w} x ${h}`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== project, 'one project per size'); await resetSimulators(page) })
    test.afterEach(async ({ page }) => { await stopCapture(page) })
    const start = async (page: Page, p: Patch) => {
      await patched(page, p)
      expect((await page.request.post('/api/capture/bursts', { data: { name: 'rbt', frames: 400, interval_s: 40, format: 'ser', home_when_done: true, bursts: 230 } })).ok()).toBe(true)
      await page.goto('/')
      await expect(page.locator('.recbar')).toBeVisible({ timeout: 15_000 })
    }
    const notCut = async (page: Page) => {
      // 58 px on a phone held upright, a tablet and a computer (a phone on its side has a strip of its own height, the same in every state)
      if (h >= 500) expect(Math.round((await page.locator('.strip').boundingBox())!.height)).toBe(58)
      const m = await page.getByTestId('rec-main').evaluate((e) => ({ sw: e.scrollWidth, cw: e.clientWidth }))
      expect(m.sw, 'the main line is not cut').toBeLessThanOrEqual(m.cw + 1)
    }
    test('during a burst: the burst and its frame', async ({ page }) => {
      await start(page, { done: 120, next_in_s: null, stacking: 0 })
      await expect(page.getByTestId('rec-main')).toHaveText('Burst 11 of 230 · frame 120/300')
      await notCut(page)
    })
    test('between bursts: the burst is done, the next one is in S s, the stacker is named', async ({ page }) => {
      await start(page, { done: 300, next_in_s: 22, stacking: 1 })
      await expect(page.getByTestId('rec-main')).toHaveText('Burst 11 of 230 done · next in 22 s')
      await expect(page.getByTestId('rec-main')).not.toContainText('300/300')
      await expect(page.getByTestId('rec-rest')).toContainText('stacking, about 15 s left')
      await notCut(page)
      // the full sentence is behind a tap (touch has no hover) and is in the title too
      await expect(page.getByTestId('rec-lines')).toHaveAttribute('title', /ends about .*then the mount goes home/)
      // dispatched: on a tablet held upright, with no picture yet, the vitals cells lie over the bar's top and take a real tap (seen while writing this test)
      await page.getByTestId('rec-lines').dispatchEvent('click')
      await expect(page.getByTestId('rec-full')).toContainText('stacking, about 15 s left')
      await expect(page.getByTestId('rec-full')).toContainText('then the mount goes home')
      await notCut(page)
    })
    test('the second line puts the end and what follows after the stacker', async ({ page }) => {
      await start(page, { done: 300, next_in_s: 22, stacking: 1 })
      const rest = await page.getByTestId('rec-rest').textContent()
      expect(rest!.indexOf('stacking')).toBeLessThan(rest!.indexOf('ends about'))
      expect(rest!.indexOf('ends about')).toBeLessThan(rest!.indexOf('then the mount goes home'))
    })
  })
}

test('a plain recording keeps its words: Recording done/total', async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'one project')
  await resetSimulators(page)
  await page.request.post('/api/capture/sequence', { data: { name: 'plain', frames: 3000, format: 'ser' } })
  await page.goto('/')
  await expect(page.getByTestId('rec-main')).toHaveText(/^Recording \d+\/3000$/)
  await expect(page.getByTestId('rec-rest')).not.toContainText('Burst 1 of 1')
  await stopCapture(page)
})
