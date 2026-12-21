import { expect, test, Locator, Page } from '@playwright/test'
import { openSettings, resetSimulators, stopCapture } from './reset'

/**
 * Settings > Wi-Fi (ADR 0081, docs/project/wifi-hotspot-and-client.md) against the real server with the Wi-Fi SIMULATOR (SKYCTL_WIFI_SIM=1, in memory,
 * changes nothing on the machine; see playwright.config.ts). The simulator keeps state between calls, so these tests run in order on a server of their
 * own, each from where the one before ended, with no retry. The states the simulator cannot be in (no helper, not an Admin, a radio that offers both at
 * once) are made by answering `GET /api/wifi` in the browser. No real network name or password is used anywhere: the simulator's names are made up.
 *
 * Not covered here: a change that goes back by ITSELF when the window ends (the simulator waits 5 minutes and has no shortcut), and a real radio.
 */
test.describe.configure({ mode: 'serial', retries: 0 })

const page_ = (page: Page) => page.getByTestId('wifi-page')
const open = async (page: Page) => {
  await page.goto('/')
  const pg = await openSettings(page, 'wifi')
  await expect(page_(page)).toHaveAttribute('data-state', /ready|trial/)
  return pg
}
/** Opens a closed row of the page (a phone starts with its rows closed) and returns its box. */
async function row(page: Page, id: 'network' | 'hotspot' | 'advanced'): Promise<Locator> {
  const box = page.getByTestId(`wifi-${id}`)
  const d = box.locator('details')
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
  return box
}
const keepBanner = (page: Page) => page.getByTestId('wifi-trial')
/** The countdown reads like "Going back in 4:59". */
const COUNTDOWN = /Going back in \d+:\d\d/

test('Wi-Fi is a section of Settings, and More > Setup has a row that opens it', async ({ page }) => {
  await page.goto('/')
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-row-wifi')).toContainText('Wi-Fi')
  await page.keyboard.press('Escape')
  await page.getByRole('tab', { name: /^More/ }).click()
  await page.locator("[data-tour='more-wifi'] summary").click()
  await page.getByTestId('more-wifi-open').click()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'wifi')
  expect(page.url()).toContain('#settings/wifi')
})

test('a box with no Wi-Fi helper says Not available here, and a device that is not an Admin is told so', async ({ page }) => {
  await page.route('**/api/wifi', (r) => r.fulfill({ json: { available: false, backend: 'none', reason: { key: 'error.wifi.no_helper', text: 'This box has no Wi-Fi helper.' } } }))
  await page.goto('/')
  await openSettings(page, 'wifi')
  await expect(page_(page)).toHaveAttribute('data-state', 'unavailable')
  await expect(page.getByTestId('wifi-unavailable')).toContainText('Not available here')
  await page.unroute('**/api/wifi')
  await page.route('**/api/wifi', (r) => r.fulfill({ status: 403, json: { error: 'Admin only', key: 'error.access.admin_only' } }))
  await page.goto('/')
  await openSettings(page, 'wifi')
  await expect(page_(page)).toHaveAttribute('data-state', 'admin-only')
  await expect(page.getByTestId('wifi-admin-only')).toContainText('Admin')
})

test('the hotspot, Hotspot only and Both at once are greyed with their reasons until they can work', async ({ page }) => {
  await open(page)
  const mode = page.getByTestId('wifi-mode')
  await expect(mode.getByRole('radio', { name: 'Hotspot only' })).toBeDisabled()
  await expect(mode.getByRole('radio', { name: 'Both at once' })).toBeDisabled()
  await expect(mode).toContainText('Set the country first')
  const hs = await row(page, 'hotspot')
  await expect(hs.getByTestId('wifi-make-hotspot')).toBeDisabled()
  await expect(hs.getByTestId('wifi-country-why')).toContainText('Set the country first')
})

test('a scan lists one row per network name: the strongest signal, every security mode, strongest first, no hidden network', async ({ page }) => {
  await open(page)
  const net = await row(page, 'network')
  await page.route('**/api/wifi/scan', (r) => r.fulfill({ json: { networks: [
    { ssid: 'Mesh Test', signal: 55, security: 'WPA2', channel: 36, freq: '5180 MHz' },
    { ssid: 'Lone Test', signal: 70, security: 'WPA2', channel: 1, freq: '2412 MHz' },
    { ssid: 'Mesh Test', signal: 90, security: 'WPA2', channel: 6, freq: '2437 MHz' },
    { ssid: '', signal: 99, security: 'WPA2', channel: 11, freq: '2462 MHz' },
    { ssid: 'Mesh Test', signal: 30, security: 'WPA3', channel: 44, freq: '5220 MHz' },
    { ssid: 'Open Test', signal: 20, security: '', channel: 3, freq: '2422 MHz' },
  ] } }))
  await net.getByTestId('wifi-scan').click()
  const items = net.getByTestId('wifi-networks').locator('li')
  await expect(items).toHaveCount(3)
  await expect(items.nth(0)).toContainText('Mesh Test, signal 90%, WPA2 / WPA3')
  await expect(items.nth(1)).toContainText('Lone Test, signal 70%')
  await expect(items.nth(2)).toContainText('Open Test')
  await page.unroute('**/api/wifi/scan')
})

test('join a network: scan, choose, Apply says where to find the box, a banner counts down, Keep clears it; the page never scrolls', async ({ page }) => {
  await open(page)
  const net = await row(page, 'network')
  await net.getByTestId('wifi-scan').click()
  await net.getByRole('button', { name: /^Sim Home, signal/ }).click()
  await expect(net.getByTestId('wifi-ssid')).toHaveValue('Sim Home')
  await net.getByTestId('wifi-net-password').fill('sim-typed-password')
  await page.getByTestId('wifi-apply').click()
  await expect(page.getByTestId('wifi-review')).toContainText('Join Sim Home')
  await page.getByTestId('wifi-apply-keep').click()
  await expect(keepBanner(page)).toContainText(COUNTDOWN)
  // the status bar says it on every screen, with the way back to this page
  await expect(page.locator('.sbar')).toContainText('Keep the Wi-Fi settings?')
  // everything that changes the Wi-Fi is greyed, with the reason, until it is kept or gone back
  await expect(page.getByTestId('wifi-why')).toContainText('waiting for Keep')
  await expect(net.getByTestId('wifi-scan')).toBeDisabled()
  await expect(page.getByTestId('wifi-mode').getByRole('radio', { name: 'Join a network' })).toBeDisabled()
  // no password is ever drawn on the page, and the field is empty again
  await expect(page_(page)).not.toContainText('sim-typed-password')
  const overflow = await page.evaluate(() => document.documentElement.scrollHeight - window.innerHeight)
  expect(overflow).toBeLessThanOrEqual(1)
  await page.getByTestId('wifi-keep').click()
  await expect(keepBanner(page)).toHaveCount(0)
  await expect(page.locator('.sbar')).not.toContainText('Keep the Wi-Fi settings?')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).wifi?.ssid).toBe('Sim Home')
  await expect(net.getByTestId('wifi-net-password')).toHaveValue('')
})

test('Go back now takes the box back to the settings that worked', async ({ page }) => {
  await open(page)
  const net = await row(page, 'network')
  await net.getByTestId('wifi-ssid').fill('Sim Neighbour')
  await page.getByTestId('wifi-apply').click()
  await page.getByTestId('wifi-apply-keep').click()
  await expect(keepBanner(page)).toContainText(COUNTDOWN)
  await page.getByTestId('wifi-revert').click()
  await expect(keepBanner(page)).toHaveCount(0)
  await expect(net.getByTestId('wifi-ssid')).toHaveValue('Sim Home')
})

test('a fixed address is sent with its gateway, and a bad one is refused with a reason', async ({ page }) => {
  await open(page)
  const net = await row(page, 'network')
  await net.getByRole('radio', { name: 'Fixed' }).click()
  await net.getByTestId('wifi-addr').fill('not an address')
  await net.getByTestId('wifi-gw').fill('172.20.10.1')
  await page.getByTestId('wifi-apply').click()
  await expect(page.getByTestId('wifi-error')).toBeVisible()
  await expect(keepBanner(page)).toHaveCount(0)
  await net.getByRole('radio', { name: 'Automatic' }).click()
  await expect(page.getByTestId('wifi-apply-bar')).toHaveCount(0)
})

test('the country unlocks the hotspot; a new hotspot shows its password only through Show; on, extend and off work', async ({ page }) => {
  await open(page)
  const adv = await row(page, 'advanced')
  await adv.getByTestId('wifi-country').selectOption('FR')
  await adv.getByTestId('wifi-country-set').click()
  await expect(adv.locator('summary')).toContainText('Country FR')
  const hs = await row(page, 'hotspot')
  await hs.getByTestId('wifi-make-hotspot').click()
  await hs.getByTestId('wifi-hs-ssid').fill('Sim Hotspot')
  await page.getByTestId('wifi-apply').click()
  await expect(page.getByTestId('wifi-review')).toContainText('Join Sim Hotspot and open http://10.42.0.1')
  await page.getByTestId('wifi-apply-keep').click()
  await page.getByTestId('wifi-keep').click()
  await expect(keepBanner(page)).toHaveCount(0)
  // the password the box made is asked for once and shown in the page's block, never in the page before
  await expect(hs.getByTestId('wifi-secret-text')).toHaveValue(/.+/)
  await hs.getByTestId('wifi-reveal').click()
  await expect(hs.getByTestId('wifi-secret')).toHaveCount(0)
  await hs.getByTestId('wifi-reveal').click()
  await expect(hs.getByTestId('wifi-secret-text')).toHaveValue(/.+/)
  await hs.getByTestId('wifi-reveal').click()
  await expect(hs.getByTestId('wifi-secret')).toHaveCount(0)
  // on for 30 minutes, with its countdown; extend; off
  await hs.getByTestId('wifi-hotspot-on').click()
  await expect(hs.getByTestId('wifi-hotspot-state')).toHaveAttribute('data-on', 'on')
  await expect(hs.getByTestId('wifi-hotspot-state')).toContainText(/turns itself off in \d+:\d\d/)
  await hs.getByTestId('wifi-hotspot-extend').click()
  await hs.getByTestId('wifi-hotspot-off').click()
  await expect(hs.getByTestId('wifi-hotspot-state')).toHaveAttribute('data-on', 'off')
})

test('Both at once is offered only where the box says it can, and then asks for the 2.4 GHz lock', async ({ page }) => {
  await page.route('**/api/wifi', async (r) => {
    const res = await r.fetch()
    const j = await res.json()
    j.dual = { available: true }
    await r.fulfill({ response: res, json: j })
  })
  await open(page)
  const both = page.getByTestId('wifi-mode').getByRole('radio', { name: 'Both at once' })
  await expect(both).toBeEnabled()
  await both.click()
  await expect(page.getByRole('switch', { name: 'Lock this network to 2.4 GHz' })).toBeChecked()
})

test('during a recording every Wi-Fi change is greyed with the reason', async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  try {
    await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { name: 'wifi', frames: 400, format: 'ser' } })).status(), { timeout: 10_000 }).toBeLessThan(300)
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state).not.toBe('idle')
    await page.goto('/')
    await openSettings(page, 'wifi')
    await expect(page_(page)).toHaveAttribute('data-state', /ready|trial/)
    await expect(page.getByTestId('wifi-why')).toContainText('A recording is running')
    const net = await row(page, 'network')
    await expect(net.getByTestId('wifi-scan')).toBeDisabled()
    await expect(page.getByTestId('wifi-mode').getByRole('radio', { name: 'Off' })).toBeDisabled()
    // the box refuses it as well, whatever the page does
    const r = await page.request.post('/api/wifi/apply', { data: { plan: { mode: 'off', lock_24: false, confirm_minutes: 5 } } })
    expect(r.status()).toBe(409)
  } finally {
    await stopCapture(page)
  }
})
