import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { listView } from './equipment-list'

// The first real night (2026-12-22): the camera was left at solar settings with nothing said, and a dark took whatever exposure another screen had set.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const control = async (page: Page, id: string) => ((await status(page)).camera.controls as { id: string; value: number }[]).find((c) => c.id === id)!.value
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

let was: Record<string, number> = {}
test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  was = { gain: await control(page, 'gain'), offset: await control(page, 'offset') }
})
test.afterEach(async ({ page }) => {
  await stopCapture(page)
  // gain and offset back under Deep sky, so no other test meets the "not set under Deep sky" line
  await put(page, '/profile', { id: 'deep_sky' })
  for (const [id, value] of Object.entries(was)) await put(page, '/camera/control', { id, value })
  await put(page, '/profile', { id: 'sun_ha' })
  // 16-bit again (leaving Deep sky put back the 8-bit this test started from): the specs after this one expect the simulator's default
  await put(page, '/camera/control', { id: 'high_bit_depth', value: 1 })
  await put(page, '/box', { mode: 'solar' })
  await page.request.post('/api/notices/ack')
})

/** The camera as solar imaging leaves it, then the Deep sky profile and screen. */
async function solarThenDeepSky(page: Page) {
  await put(page, '/camera/control', { id: 'gain', value: 299 })
  await put(page, '/camera/control', { id: 'offset', value: 12 })
  await put(page, '/camera/control', { id: 'high_bit_depth', value: 0 })
  await put(page, '/profile', { id: 'deep_sky' })
  await put(page, '/box', { mode: 'deepsky' })
}

test('choosing Deep sky turns 16-bit on and points at the solar gain and offset until they are kept', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads the devices')
  await solarThenDeepSky(page)
  await expect.poll(() => control(page, 'high_bit_depth')).toBe(1)
  expect(await control(page, 'gain')).toBe(299)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/equipment')
  await page.getByTestId('eq-row-camera').click()
  const line = panel(page, 'device_inspector').getByTestId('gain-check')
  await expect(line).toContainText('Gain 299 and offset 12 were not set under Deep sky')
  await line.getByRole('button', { name: 'Keep for Deep sky' }).click()
  await expect(line).toHaveCount(0)
  expect(await control(page, 'gain')).toBe(299)
})

test('a dark has its own exposure choice and says the gain and offset it is taken with', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone does not show this panel')
  await solarThenDeepSky(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/equipment')
  await page.getByTestId('eq-row-calibration').click()
  const p = panel(page, 'device_inspector')
  await p.locator('[data-step="dark"]').getByRole('button', { name: 'Take new' }).click()
  const take = p.getByTestId('take-dark')
  await expect(take.getByTestId('gain-check')).toContainText('Gain 299 and offset 12')
  await take.getByRole('button', { name: 'Keep for Deep sky' }).click()
  await expect(take.getByTestId('dark-gain')).toHaveText('The camera is at gain 299, offset 12.')
  // (the simulator's longest exposure is 2 s: the list holds what the camera can do)
  await take.getByLabel('Dark exposure').selectOption('2')
  await expect.poll(() => control(page, 'exposure_us')).toBe(2_000_000)
})
