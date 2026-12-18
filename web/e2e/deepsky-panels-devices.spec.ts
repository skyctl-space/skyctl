import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Devices, Optics and Cover panels of the Deep sky screen, on the simulators.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/flat-cover/disconnect')
  await page.request.post('/api/focuser/close')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const status = async (page: Page) => (await page.request.get('/api/status')).json()
async function equipment(page: Page) {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
}

test('a device is connected and disconnected from the list', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'read only on a phone')
  await equipment(page)
  const row = panel(page, 'devices').locator('[data-device="focuser"]')
  await row.getByRole('button', { name: /^Connect .*\[simulator\]/ }).click()
  await expect.poll(async () => !!(await status(page)).focuser).toBe(true)
  await row.getByRole('button', { name: 'Disconnect' }).click()
  await expect(row).toContainText('Not connected')
})

test('the optics panel shows the setups and the cover cap moves only after the question', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'not on a phone')
  await equipment(page)
  await expect(panel(page, 'optics').getByLabel('Optical setup')).toBeVisible()
  await page.getByTestId('pc-ds.cover').click()
  const p = panel(page, 'cover')
  await p.getByRole('button', { name: /^Connect .*\[simulator\]/ }).click()
  await expect.poll(async () => !!(await status(page)).flat_cover).toBe(true)
  const before = (await status(page)).flat_cover.cap as string
  await p.getByRole('button', { name: before === 'open' ? 'Close cap' : 'Open cap' }).click()
  const ask = p.getByRole('alertdialog')
  await expect(ask).toBeVisible()
  expect((await status(page)).flat_cover.cap).toBe(before)
  await ask.getByRole('button', { name: before === 'open' ? 'Close' : 'Open', exact: true }).click()
  await expect.poll(async () => (await status(page)).flat_cover.cap).not.toBe(before)
})

test('on a phone the device list only says what is connected', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByRole('button', { name: 'Devices' }).click()
  await expect(panel(page, 'devices')).toContainText('Camera')
  await expect(panel(page, 'devices').getByRole('button', { name: /^Connect|^Disconnect/ })).toHaveCount(0)
})
