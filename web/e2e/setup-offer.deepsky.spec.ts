import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { listView, openAdvanced } from './equipment-list'

// The first real night (2026-12-22): two switches for "deep sky", and a guide focal length lost when the card redrew.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done', mode: 'solar' } }) // the Beta notice not read yet
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/guide-camera/disconnect')
  await put(page, '/profile', { id: 'sun_ha' })
  await put(page, '/box', { mode: 'solar' })
  await page.request.post('/api/notices/ack')
})

test('the solar screen offers the deep-sky screen when the profile is Deep sky, and switches only on the tap', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(page.getByTestId('deepsky-screen-offer')).toHaveCount(0)
  await page.locator('.profile-setup summary').click()
  await page.getByLabel('What are you imaging?').selectOption('deep_sky')
  const offer = page.getByTestId('deepsky-screen-offer')
  await expect(offer).toBeVisible()
  expect((await status(page)).box.mode).toBe('solar')
  await offer.getByRole('button', { name: 'Switch to the deep-sky screen' }).click()
  // Deep sky is Beta: the first switch of a computer is asked once
  await expect(offer.getByTestId('deepsky-beta-ask')).toBeVisible()
  expect((await status(page)).box.mode).toBe('solar')
  await offer.getByTestId('deepsky-beta-ok').click()
  await expect(page.getByTestId('deepsky')).toBeVisible()
})

test('a guide focal length typed by hand survives an exposure preset', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'read only on a phone')
  await put(page, '/box', { mode: 'deepsky' })
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/equipment')
  await page.getByTestId('eq-row-guide_camera').click()
  const g = panel(page, 'device_inspector').locator('[data-device="guide_camera"]')
  await g.getByRole('button', { name: /^Connect Simulated guide camera/ }).click()
  await openAdvanced(g)
  const focal = g.getByLabel('Focal length of the guide scope (mm)')
  await focal.fill('137')
  await g.getByRole('button', { name: '2 s' }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.exposure_s).toBe(2)
  await expect(g.getByRole('button', { name: '2 s' })).toHaveAttribute('aria-pressed', 'true')
  await expect(focal).toHaveValue('137')
  await g.getByRole('button', { name: 'Apply' }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.focal_mm).toBe(137)
})
