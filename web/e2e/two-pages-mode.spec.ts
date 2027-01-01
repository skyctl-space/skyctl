import { expect, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { glovesFor } from './gloves'

// Two pages that remember different modes (a PC in Video, a phone remembering Still) must settle on ONE mode and stay there: the server has one mode,
// and a page that sees another value follows it instead of sending its own back every 2 s (issue #358).
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

test('two pages in different modes settle on one mode and stop switching the camera @one-viewport', async ({ browser, page }) => {
  const manual = async () => ((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  const a = await browser.newContext({ baseURL: test.info().project.use.baseURL, ignoreHTTPSErrors: true, storageState: glovesFor(test.info().project.use.baseURL) })
  const b = await browser.newContext({ baseURL: test.info().project.use.baseURL, ignoreHTTPSErrors: true, storageState: glovesFor(test.info().project.use.baseURL) })
  await a.addInitScript(() => localStorage.setItem('rf.exposureMode', 'long'))
  await b.addInitScript(() => localStorage.setItem('rf.exposureMode', 'video'))
  const pa = await a.newPage(), pb = await b.newPage()
  await pa.goto('/'); await pb.goto('/')
  await expect(pa.getByRole('radio', { name: 'Still' })).toBeVisible()
  await expect(pb.getByRole('radio', { name: 'Video' })).toBeVisible()
  // they settle: the same mode on both pages and on the server
  await expect.poll(async () => `${await pa.getByRole('radio', { name: 'Still' }).getAttribute('aria-checked')}|${await pb.getByRole('radio', { name: 'Still' }).getAttribute('aria-checked')}`, { timeout: 15_000 }).toMatch(/^(true\|true|false\|false)$/)
  // ... and stay: the server's mode does not change over 8 s (it used to switch every 2 s)
  const seen = new Set<boolean>()
  for (let i = 0; i < 16; i++) { seen.add(await manual()); await pa.waitForTimeout(500) }
  expect(seen.size).toBe(1)
  // a button press on one page is followed by the other
  const target = !(await manual())
  await pa.getByRole('radio', { name: target ? 'Still' : 'Video' }).click()
  await expect.poll(manual, { timeout: 10_000 }).toBe(target)
  await expect(pb.getByRole('radio', { name: target ? 'Still' : 'Video' })).toHaveAttribute('aria-checked', 'true', { timeout: 10_000 })
  await a.close(); await b.close()
})
