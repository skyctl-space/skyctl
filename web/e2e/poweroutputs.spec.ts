import { expect, Page, test } from '@playwright/test'
import { openSettings, resetSimulators, skipOnDesktopApp, stopCapture, tool } from './reset'

/**
 * The 12 V outputs (ADR 0095) against the real server with a simulated box of four ports (SKYCTL_POWER_SIM=1; see playwright.config.ts). Real ports and
 * the sysfs driver are not covered here (the driver is tested on a folder of files in crates/core).
 */
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api/power/outputs/${path}`, { data })
const card = (page: Page) => page.getByTestId('powerout-card')
const port = (page: Page, id: string) => card(page).getByTestId(`port-${id}`)
const sw = (page: Page, id: string) => port(page, id).getByRole('switch')
const openCard = async (page: Page) => {
  await (await tool(page, page.getByTestId('powerout-open'))).click()
  await expect(card(page)).toBeVisible()
}

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await skipOnDesktopApp(page, 'Switching the 12 V ports')
  const roles = [['dc1', 'Mount', 'mount'], ['dc2', 'Camera', 'camera'], ['dc3', 'Dew heater, main', 'dew_heater'], ['dc4', '', 'none']]
  for (const [id, name, role] of roles) {
    expect((await put(page, `${id}/config`, { name, role, boot_on: false })).ok()).toBe(true)
    expect((await put(page, id, { on: false })).ok()).toBe(true)
  }
  expect((await put(page, 'dc3', { on: true, duty: 40 })).ok()).toBe(true)
  for (const id of ['dc1', 'dc2']) expect((await put(page, id, { on: true })).ok()).toBe(true)
})
test.afterEach(async ({ page }) => { await stopCapture(page) })

test('the card switches ports, dims the heater, and asks before the mount loses power', async ({ page }) => {
  await page.goto('/')
  await openCard(page)
  await expect(sw(page, 'dc4')).not.toBeChecked()
  await sw(page, 'dc4').click()
  await expect(sw(page, 'dc4')).toBeChecked()
  await port(page, 'dc3').getByRole('button', { name: 'More power to Dew heater, main' }).click()
  await expect.poll(async () => (await status(page)).power_outputs.ports[2].duty).toBe(45)

  await sw(page, 'dc1').click()
  await expect(card(page).getByRole('alertdialog')).toContainText('Switch off the mount’s port?')
  await card(page).getByRole('button', { name: 'Cancel' }).click()
  await expect(sw(page, 'dc1')).toBeChecked()
  await sw(page, 'dc1').click()
  await card(page).getByRole('button', { name: 'Switch off' }).click()
  await expect(sw(page, 'dc1')).not.toBeChecked()
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
})

test('while recording the mount and camera ports are locked, on the screen and by the server, and the heater is not', async ({ page }) => {
  await page.goto('/')
  await openCard(page)
  expect((await page.request.post('/api/capture/sequence', { data: { name: 'ports', frames: 3000, format: 'ser' } })).ok()).toBe(true)
  await expect(sw(page, 'dc1')).toBeDisabled()
  await expect(port(page, 'dc1')).toContainText('the mount would stop')
  await expect(port(page, 'dc2')).toContainText('the camera would drop out')
  await expect(sw(page, 'dc3')).toBeEnabled()
  const refused = await put(page, 'dc1', { on: false })
  expect(refused.status()).toBe(409)
  expect((await status(page)).power_outputs.ports[0].on).toBe(true)
  await stopCapture(page)
  await expect(sw(page, 'dc1')).toBeEnabled()
})

test('Settings keeps the names and uses', async ({ page }) => {
  await page.goto('/')
  const pg = await openSettings(page, 'power')
  await expect(pg).not.toContainText('At power-on')
  await pg.getByTestId('port-row-dc1').click()
  const editor = pg.getByTestId('port-editor')
  await editor.getByLabel('Name').fill('My mount')
  await editor.getByLabel('Name').press('Enter')
  await expect(pg.getByTestId('port-row-dc1')).toContainText('My mount')
  await expect(pg.getByTestId('port-row-dc1')).toContainText('Mount')
})

test('one control per port: Settings and the rail switch it now, keep it for the next power-on, and agree', async ({ page }) => {
  await page.goto('/')
  const pg = await openSettings(page, 'power')
  const live = pg.getByTestId('port-dc2').getByRole('switch')
  await expect(live).toBeChecked() // the beforeEach left dc2 (the camera's) on; the mount's would ask first
  await live.click()
  await expect(live).not.toBeChecked()
  await expect.poll(async () => { const p = (await status(page)).power_outputs.ports[1]; return [p.on, p.boot_on] }).toEqual([false, false])
  await live.click()
  await expect.poll(async () => { const p = (await status(page)).power_outputs.ports[1]; return [p.on, p.boot_on] }).toEqual([true, true])
  // a reload shows it still on, from the server
  await page.reload()
  const again = (await openSettings(page, 'power')).getByTestId('port-dc2').getByRole('switch')
  await expect(again).toBeChecked()
  // and the rail's card, which also keeps it
  await page.keyboard.press('Escape')
  await openCard(page)
  await expect(sw(page, 'dc3')).toBeChecked()
  await sw(page, 'dc3').click()
  await expect.poll(async () => { const p = (await status(page)).power_outputs.ports[2]; return [p.on, p.boot_on] }).toEqual([false, false])
})
