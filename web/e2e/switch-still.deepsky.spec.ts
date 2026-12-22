import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// First-night hardening B2: where Still is needed (here the autofocus of the Equipment screen), the reason has a one-tap "Switch to Still" beside it, so nobody
// has to find the Video / Still switch under the Monitor's picture first.
const mode = async (page: import('@playwright/test').Page) => (await (await page.request.get('/api/status')).json()).camera.manual_exposure
test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone has no Equipment screen')
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.post('/api/focuser/close')
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
})
test.afterEach(async ({ page }) => { await page.request.put('/api/box', { data: { mode: 'solar' } }) })

test('Autofocus in Video says Still is needed and one tap switches the camera', async ({ page }) => {
  await page.goto('/#/equipment')
  await page.getByTestId('eq-row-autofocus').click()
  await expect(page.getByTestId('ds-focus-start')).toBeDisabled()
  await expect(page.locator('#ds-focus-why')).toContainText('Switch to Still')
  expect(await mode(page)).toBe(false)
  // one of it: the live view beside the task sheet keeps its reason and not a second button
  await expect(page.getByTestId('switch-to-still')).toHaveCount(1)
  await page.getByTestId('switch-to-still').click()
  await expect.poll(() => mode(page)).toBe(true)
  await expect(page.getByTestId('switch-to-still')).toHaveCount(0)
  await expect(page.getByTestId('ds-focus-start')).toBeEnabled()
})
