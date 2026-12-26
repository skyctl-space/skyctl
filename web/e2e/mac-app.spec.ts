import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Mac app's window (desktop/shell marks it with `__SKYCTL_SHELL__`) and the first-run step of the colour sky picture.
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }); await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done' } }) })

test('in the Mac app window the location button is greyed with its reason', async ({ page }) => {
  await page.addInitScript(() => { (window as { __SKYCTL_SHELL__?: string }).__SKYCTL_SHELL__ = 'macos' })
  await page.goto('/#settings/site')
  const button = page.getByRole('button', { name: "Use this device's location" })
  await expect(button).toBeDisabled()
  await expect(page.locator(`[id="${await button.getAttribute('aria-describedby')}"]`)).toContainText('The Mac app window cannot read')
})

test('the setup offers the colour sky picture where it can be downloaded and is missing, and downloads only when asked', async ({ page }) => {
  const calls: string[] = []
  const state = { available: true, installed: null, latest: false, version: '0.1.0', total_bytes: 83_667_928, done_bytes: 0, phase: 'idle', paused: false, error: null }
  await page.route('**/api/sky/colour**', (r) => { calls.push(r.request().method()); return r.fulfill({ json: state }) })
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'location' } })
  await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
  await page.goto('/')
  await page.getByRole('button', { name: 'Skip', exact: true }).click()
  await page.getByRole('button', { name: 'Skip for now' }).click()
  await page.getByTestId('skip-anyway').click()
  await expect(page.getByTestId('setup-phone')).toBeVisible()
  await page.getByRole('button', { name: 'Next', exact: true }).click()
  const step = page.getByTestId('setup-colour')
  await expect(step.getByRole('button', { name: 'Download the colour picture (84 MB)' })).toBeEnabled()
  expect(calls.filter((m) => m !== 'GET')).toEqual([])
  await page.getByRole('button', { name: 'Skip', exact: true }).click()
  await expect(page.getByTestId('setup-done')).toBeVisible()
  expect(calls.filter((m) => m !== 'GET')).toEqual([])
})
