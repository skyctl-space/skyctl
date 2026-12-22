import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The first real night (2026-12-22): the camera list read before the camera was there said "no cameras found" until a reload.
test.beforeEach(async ({ page }) => { await page.goto('/'); await resetSimulators(page) })

test('a camera list that came back empty is looked at again by itself', async ({ page }) => {
  await page.request.post('/api/camera/close')
  let calls = 0
  await page.route('**/api/cameras', async (route) => {
    calls += 1
    if (calls === 1) await route.fulfill({ json: [] })
    else await route.continue()
  })
  await page.reload()
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(page.locator('#cam-pick')).toContainText('no cameras found')
  await expect(page.locator('#cam-pick')).toContainText('[simulator]', { timeout: 15_000 })
})
