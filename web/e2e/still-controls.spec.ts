import { expect, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The owner's report (2026-12-18): with the tracker on, Still was refused, the page stayed on "Still" and the strip showed neither Snap nor Expose.
// Then (2026-12-22): Still is always available; with tracking or guiding running a press asks first, and says what it stops and that Video does not bring it back.
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await page.request.post('/api/tracking/stop'); await stopCapture(page) })
const tracking = async (page: import('@playwright/test').Page) => ((await (await page.request.get('/api/status')).json()) as { tracking: unknown }).tracking != null
const startTracking = async (page: import('@playwright/test').Page) => {
  await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
  await expect.poll(() => tracking(page), { timeout: 15_000 }).toBe(true)
}

test('with nothing running Still switches at once, no dialog', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('radio', { name: 'Still' }).click()
  await expect(page.getByRole('radio', { name: 'Still' })).toHaveAttribute('aria-checked', 'true', { timeout: 15_000 })
  await expect(page.getByTestId('still-ask')).toHaveCount(0)
  await page.getByRole('radio', { name: 'Video' }).click()
})

test('Keep Video changes nothing while tracking runs', async ({ page }) => {
  await startTracking(page)
  await page.goto('/')
  const still = page.getByRole('radio', { name: 'Still' })
  await expect(page.getByTestId('quick-snap')).toBeEnabled({ timeout: 15_000 })
  await expect(still).toBeEnabled()
  await still.click()
  const ask = page.getByTestId('still-ask')
  await expect(ask).toContainText('stops tracking and guiding')
  await expect(ask).toContainText('start tracking again')
  const keep = page.getByTestId('still-keep-video')
  expect((await keep.boundingBox())!.height).toBeGreaterThanOrEqual(43)
  await keep.click()
  await expect(ask).toHaveCount(0)
  await expect(page.getByRole('radio', { name: 'Video' })).toHaveAttribute('aria-checked', 'true')
  expect(await tracking(page)).toBe(true)
  expect(((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure).toBe(false)
})

test('Switch to Still stops tracking and switches; Snap is replaced by Save, Expose is there', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('rf.exposureMode', 'long')) // the page remembers Still from before
  await startTracking(page)
  await page.goto('/')
  const still = page.getByRole('radio', { name: 'Still' })
  await expect(page.getByTestId('quick-snap')).toBeVisible({ timeout: 15_000 }) // the page follows the server (Video)
  await still.click()
  const proceed = page.getByTestId('still-proceed')
  expect((await proceed.boundingBox())!.height).toBeGreaterThanOrEqual(43)
  await proceed.click()
  await expect(still).toHaveAttribute('aria-checked', 'true', { timeout: 15_000 })
  await expect(page.getByTestId('still-ask')).toHaveCount(0)
  await expect(page.getByRole('button', { name: /^Expose/ })).toBeEnabled({ timeout: 15_000 })
  await expect(page.getByRole('button', { name: /^Save/ })).toBeVisible()
  expect(await tracking(page)).toBe(false)
  expect(((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure).toBe(true)
  // back to Video: tracking is not started again by itself
  await page.getByRole('radio', { name: 'Video' }).click()
  await expect(page.getByRole('radio', { name: 'Video' })).toHaveAttribute('aria-checked', 'true', { timeout: 15_000 })
  expect(await tracking(page)).toBe(false)
})
