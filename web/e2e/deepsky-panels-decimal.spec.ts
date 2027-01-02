import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { listView, openAdvanced } from './equipment-list'

// A number field shows and reads numbers in the APP's language, never the computer's: the browser here is German (decimal comma) and the page is English.
test.use({ locale: 'de-DE' })

const status = async (page: Page) => (await page.request.get('/api/status')).json()
const row = (page: Page) => page.locator('[data-panel="ds.device_inspector"]').locator('[data-device="guide_camera"]')

test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.post('/api/notices/ack')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('the pixel size reads 4.5 in an English page on a machine with a decimal comma, and takes 3.76', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'read only on a phone')
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('eq-row-guide_camera').click()
  const g = row(page)
  await g.getByRole('button', { name: /^Connect Simulated guide camera/ }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.connected).toBe(true)
  await page.request.put('/api/guide-camera/settings', { data: { pixel_um: 4.5 } })
  await openAdvanced(g)
  const pixel = g.getByLabel('Pixel size (µm)')
  await expect(pixel).toHaveValue('4.5')
  // no number field anywhere on the screen: the browser's own decimal mark never shows
  await expect(page.locator('input[type=number]')).toHaveCount(0)
  await pixel.fill('3.76')
  await expect(pixel).toHaveValue('3.76')
  await g.getByRole('button', { name: 'Apply' }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.pixel_um).toBeCloseTo(3.76, 2)
  // a comma typed is read too, and the field keeps the page's mark
  await pixel.fill('2,9')
  await g.getByRole('button', { name: 'Apply' }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.pixel_um).toBeCloseTo(2.9, 2)
  await expect(pixel).toHaveValue('2.9')
  await g.getByRole('button', { name: 'Disconnect' }).click()
})
