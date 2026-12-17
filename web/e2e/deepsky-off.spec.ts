import { expect, test } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'

// SKYCTL_DEEPSKY unset (the normal test server): the app is as it was before the deep-sky preview existed.
test.beforeEach(async ({ page }) => { await page.goto('/'); await resetSimulators(page) })

test('without the variable the status, the screen and Settings know nothing of deep sky', async ({ page }) => {
  const status = await (await page.request.get('/api/status')).json()
  expect(Object.keys(status)).not.toContain('deepsky')

  const scripts: string[] = []
  page.on('request', (r) => { if (r.resourceType() === 'script' || r.resourceType() === 'stylesheet') scripts.push(r.url()) })
  await page.goto('/')
  await expect(page.getByTestId('settings-gear')).toBeVisible()
  await openSettings(page, 'help')
  await expect(page.getByTestId('settings-row-deepsky')).toHaveCount(0)
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
  expect(scripts.filter((u) => /DeepSky/i.test(u))).toEqual([])
})

test('without the variable the deep-sky address is the solar screen', async ({ page }) => {
  await page.goto('/?ui=deepsky')
  await expect(page).toHaveURL(/^[^?]*\/$/)
  await expect(page.getByTestId('settings-gear')).toBeVisible()
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
})
