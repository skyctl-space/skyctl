import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Image history panel of the Deep sky screen on the simulators: with no run it says so, and the route answers 404 for a run that is not there.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('with no run the Image history says so, and the frames route has no such run', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  expect((await page.request.get('/api/run/active/frames')).status()).toBe(404)
  expect((await page.request.get('/api/run/run_nothing/frames')).status()).toBe(404)
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  const p = page.locator('[data-panel="ds.image_history"]')
  await expect(p).toBeVisible()
  const toggle = page.getByTestId('pc-ds.image_history')
  if ((await toggle.getAttribute('aria-expanded')) === 'false') await toggle.click()
  await expect(p.getByTestId('ds-history-none')).toContainText('There is no run to show')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})
