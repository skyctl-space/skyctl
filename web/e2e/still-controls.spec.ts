import { expect, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The owner's report (2026-12-18): with the tracker on, Still was refused, the page stayed on "Still" and the strip showed neither Snap nor Expose.
// Now: Still is greyed with its reason and one action BEFORE the press; Snap stays; after the tracker stops, Still works and Expose, Save are there.
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await page.request.post('/api/tracking/stop'); await stopCapture(page) })

test('Still is greyed with its reason while tracking, never leaves the strip without Snap or Expose', async ({ page }) => {
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await page.addInitScript(() => localStorage.setItem('rf.exposureMode', 'long')) // the page remembers Still from before
  await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
  await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { tracking: unknown }).tracking !== null, { timeout: 15_000 }).toBe(true)
  await page.goto('/')
  const still = page.getByRole('radio', { name: 'Still' })
  const snap = page.getByTestId('quick-snap')
  // the page follows the server (Video): Snap is there, Still is greyed, the reason and the action are written
  await expect(snap).toBeVisible({ timeout: 15_000 })
  await expect(snap).toBeEnabled()
  await expect(still).toBeDisabled()
  await expect(page.getByTestId('still-blocked')).toContainText('Still is off while tracking or guiding runs')
  // the one explicit action stops tracking and switches
  await page.getByRole('button', { name: 'Stop tracking and switch to Still' }).click()
  await expect(still).toHaveAttribute('aria-checked', 'true', { timeout: 15_000 })
  await expect(page.getByTestId('still-blocked')).toHaveCount(0)
  await expect(page.getByRole('button', { name: /^Expose/ })).toBeEnabled({ timeout: 15_000 })
  await expect(page.getByRole('button', { name: /^Save/ })).toBeVisible()
  expect(((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure).toBe(true)
})
