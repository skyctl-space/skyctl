import { expect, Page, test } from '@playwright/test'
import { openSettings, skipOnDesktopApp } from './reset'

/**
 * Settings > Power and Settings > Computer (the box, its USB 3 and Wi-Fi state, the antenna, Restart and Shut down) against a server with a simulated ASIAIR or
 * Raspberry Pi (SKYCTL_COMPUTER_SIM, `/api/debug/sim-computer`), four simulated 12 V ports and the Wi-Fi simulator. A restart or a shut down is written down by
 * the simulator and never run: nothing here can power anything off.
 */
const sim = async (page: Page, body: Record<string, unknown> = {}) => (await (await page.request.post('/api/debug/sim-computer', { data: body })).json()) as { last_action: { action: string; ports_off_first?: boolean; choice?: string } | null; pending: boolean }
const ports = async (page: Page) => ((await (await page.request.get('/api/power/outputs')).json()).ports as { id: string; on: boolean }[])
/** The Wi-Fi page's Network row (a phone starts with its rows closed). */
async function networkRow(page: Page) {
  const box = page.getByTestId('wifi-network')
  const d = box.locator('details')
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
  return box
}
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })

test.beforeEach(async ({ page }) => {
  await skipOnDesktopApp(page, 'The simulated Raspberry Pi or ASIAIR with its 12 V ports')
  await sim(page, { kind: 'asiair' })
  for (const [id, name, role] of [['dc1', 'Mount', 'none'], ['dc2', '', 'none'], ['dc3', '', 'none'], ['dc4', '', 'none']]) {
    expect((await put(page, `/power/outputs/${id}/config`, { name, role, boot_on: false })).ok()).toBe(true)
    expect((await put(page, `/power/outputs/${id}`, { on: false })).ok()).toBe(true)
  }
})

test('on an ASIAIR the list has Power and Computer, and Computer says what the box is and that it was not checked on a real unit', async ({ page }) => {
  await page.goto('/#settings')
  const list = page.getByTestId('settings-list')
  await expect(list.getByTestId('settings-row-power')).toBeVisible()
  await expect(list.getByTestId('settings-row-computer')).toBeVisible()
  await expect(list.getByTestId('settings-row-power-outputs')).toHaveCount(0)
  // the row says a state, not a fixed list (UI review F21)
  await expect(list.getByTestId('settings-sum-computer')).toContainText(/ASIAIR Plus.* · \d+ °C$/)
  const pg = await openSettings(page, 'computer')
  // the SkyCtl version lives in Updates; Computer links to it (F20)
  await expect(pg.getByTestId('cmp-skyctl-updates')).toHaveText('SkyCtl: see Updates')
  await pg.getByTestId('cmp-skyctl-updates').click()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'updates')
  await page.goto('/#settings/computer')
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'computer')
  await expect(pg.getByTestId('cmp-id')).toContainText('ASIAIR Plus')
  await expect(pg.getByTestId('cmp-unverified')).toContainText('not been checked on a real unit')
  await expect(pg.getByTestId('cmp-usb3')).toContainText('Working')
  await expect(pg.getByTestId('cmp-temp')).toContainText('°C')
  await expect(pg.getByTestId('cmp-nightbase')).toBeVisible()
  // the line goes by itself when Nightbase says the box was checked
  await sim(page, { verified_on_hardware: true })
  await expect(pg.getByTestId('cmp-unverified')).toHaveCount(0, { timeout: 15_000 })
})

test('the USB 3 controller without its firmware says so and what to do', async ({ page }) => {
  await sim(page, { usb3: 'no_firmware' })
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  await expect(pg.getByTestId('cmp-usb3')).toContainText('Not working')
  await expect(pg.getByTestId('cmp-usb3')).toContainText('firmware file is missing')
})

test('Power holds the supply and the 12 V ports, and the old Power outputs link opens it', async ({ page }) => {
  await page.goto('/#settings/power-outputs')
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'power')
  await expect(page.getByTestId('port-row-dc1')).toBeVisible()
  await expect(page).toHaveURL(/#settings\/power$/)
  await page.goto('/#settings/power-and-computer')
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'power')
})

test('the antenna is External by default with the choice visible, a change waits for a restart, and a Raspberry Pi has it greyed with its reason', async ({ page }) => {
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  const ant = pg.getByTestId('cmp-antenna')
  await expect(ant.getByRole('radio', { name: 'External socket' })).toBeChecked()
  await expect(pg.getByTestId('cmp-antenna-pending')).toHaveCount(0)
  await ant.getByRole('radio', { name: 'Inside the case' }).click()
  await expect(ant.getByRole('radio', { name: 'Inside the case' })).toBeChecked()
  await expect(pg.getByTestId('cmp-antenna-pending')).toContainText('restarts')
  expect((await sim(page)).pending).toBe(true)
  await sim(page, { kind: 'pi' })
  await expect(ant.getByRole('radio', { name: 'Inside the case' })).toBeDisabled({ timeout: 15_000 })
  await expect(ant).toContainText('only its built-in antenna')
  await expect(pg.getByTestId('cmp-unverified')).toHaveCount(0)
})

test('when a scan finds nothing on a box with an antenna choice, Wi-Fi says to check the antenna', async ({ page }) => {
  await page.route('**/api/wifi/scan', (r) => r.fulfill({ json: { ok: true, networks: [] } }))
  await page.goto('/')
  await openSettings(page, 'wifi')
  const pg = await networkRow(page)
  await pg.getByTestId('wifi-scan').click()
  await expect(pg.getByTestId('wifi-antenna-hint')).toContainText('check the antenna, or choose Inside the case in Computer')
  await pg.getByTestId('wifi-antenna-hint').getByRole('button', { name: 'Open Computer' }).click()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'computer')
  // a Raspberry Pi has no such choice: only the plain line
  await sim(page, { kind: 'pi' })
  await page.goto('/')
  await openSettings(page, 'wifi')
  const wifi = await networkRow(page)
  await wifi.getByTestId('wifi-scan').click()
  await expect(wifi.getByTestId('wifi-networks')).toContainText('No network seen')
  await expect(wifi.getByTestId('wifi-antenna-hint')).toHaveCount(0)
})

test('Shut down shows the 12 V ports switch on by default and sends the choice; the ports go off first and nothing is powered off', async ({ page }) => {
  for (const id of ['dc1', 'dc2']) expect((await put(page, `/power/outputs/${id}`, { on: true })).ok()).toBe(true)
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  await pg.getByTestId('cmp-shutdown').click()
  const ask = pg.getByTestId('cmp-ask')
  const sw = ask.getByRole('switch', { name: 'Switch the 12 V ports off first' })
  await expect(sw).toBeChecked()
  await expect(ask).toContainText('2 12 V ports are on')
  await ask.getByTestId('cmp-confirm').click()
  await expect(pg.getByTestId('cmp-sent')).toContainText('Shutting down')
  await expect.poll(async () => (await sim(page)).last_action).toEqual({ action: 'poweroff', ports_off_first: true })
  expect((await ports(page)).filter((p) => p.on)).toEqual([])
})

// ADR 0099: Shut down with a cooler on warms the camera up first (simulated cooled camera, 1 degree a second; nothing is powered off)
const cool = async (page: Page) => {
  await page.request.post('/api/camera/close', { data: {} })
  expect((await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_cooled' } })).ok()).toBe(true)
  expect((await put(page, '/camera/cooler', { on: true, target_c: 12 })).ok()).toBe(true)
  await expect.poll(async () => { await put(page, '/camera/cooler', { on: true, target_c: 12 }); return ((await (await page.request.get('/api/status')).json()).camera?.temperature_c as number | undefined) ?? 99 }, { timeout: 30_000 }).toBeLessThan(13.5)
}

test('Shut down with the cooler on offers Warm up the camera first, on; the box shuts down after the ramp, with the cooler off and the ports off before the power @one-viewport', async ({ page }) => {
  expect((await put(page, '/power/outputs/dc1', { on: true })).ok()).toBe(true)
  await cool(page)
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  await pg.getByTestId('cmp-shutdown').click()
  const ask = pg.getByTestId('cmp-ask')
  await expect(ask.getByRole('switch', { name: 'Warm up the camera first' })).toBeChecked()
  await ask.getByTestId('cmp-confirm').click()
  await expect(pg.getByTestId('cmp-warming')).toBeVisible()
  expect((await sim(page)).last_action).toBeNull()
  await expect.poll(async () => (await sim(page)).last_action, { timeout: 60_000 }).toEqual({ action: 'poweroff', ports_off_first: true })
  const st = await (await page.request.get('/api/status')).json()
  expect(st.camera.cooler.on).toBe(false)
  expect((await ports(page)).filter((p) => p.on)).toEqual([])
})

test('Cancel the shut down cancels the warm-up and nothing is powered off @one-viewport', async ({ page }) => {
  await cool(page)
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  await pg.getByTestId('cmp-shutdown').click()
  await pg.getByTestId('cmp-confirm').click()
  await expect(pg.getByTestId('cmp-warming')).toBeVisible()
  await pg.getByTestId('cmp-cancel-shutdown').click()
  await expect(pg.getByTestId('cmp-warming')).toHaveCount(0)
  await expect(pg.getByTestId('cmp-shutdown')).toBeEnabled()
  await page.waitForTimeout(2500)
  expect((await sim(page)).last_action).toBeNull()
  const st = await (await page.request.get('/api/status')).json()
  expect(st.camera.cooler.on).toBe(true)
  expect(st.notices.some((n: { key?: string }) => n.key === 'notice.shutdown_warmup_cancelled')).toBe(true)
  await put(page, '/camera/cooler', { on: false })
  await page.request.post('/api/camera/close', { data: {} })
})

test('Shut down with the warm-up switch off powers off at once as before @one-viewport', async ({ page }) => {
  await cool(page)
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  await pg.getByTestId('cmp-shutdown').click()
  await pg.getByRole('switch', { name: 'Warm up the camera first' }).uncheck()
  await pg.getByTestId('cmp-confirm').click()
  await expect.poll(async () => (await sim(page)).last_action).toMatchObject({ action: 'poweroff' })
  await put(page, '/camera/cooler', { on: false })
  await page.request.post('/api/camera/close', { data: {} })
})

test('Shut down with the switch off leaves the ports; Restart has no such switch and asks first', async ({ page }) => {
  expect((await put(page, '/power/outputs/dc1', { on: true })).ok()).toBe(true)
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  await pg.getByTestId('cmp-shutdown').click()
  await pg.getByRole('switch', { name: 'Switch the 12 V ports off first' }).uncheck()
  await pg.getByTestId('cmp-confirm').click()
  await expect.poll(async () => (await sim(page)).last_action).toEqual({ action: 'poweroff', ports_off_first: false })
  expect((await ports(page)).filter((p) => p.on).map((p) => p.id)).toEqual(['dc1'])
  await sim(page, { kind: 'asiair' })
  await page.goto('/')
  const again = await openSettings(page, 'computer')
  await again.getByTestId('cmp-restart').click()
  await expect(again.getByTestId('cmp-ask')).toContainText('Restart the computer?')
  await expect(again.getByRole('switch')).toHaveCount(0)
  expect((await sim(page)).last_action).toBeNull()
  await again.getByTestId('cmp-confirm').click()
  await expect.poll(async () => (await sim(page)).last_action).toEqual({ action: 'reboot', ports_off_first: false })
})

test('Restart and Shut down are refused by the server and greyed with the reason while a recording runs', async ({ page }) => {
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
  await page.goto('/')
  const started = await page.request.post('/api/capture/sequence', { data: { frames: 3000 } })
  test.skip(!started.ok(), 'the simulated camera did not start a recording')
  try {
    const pg = await openSettings(page, 'computer')
    await expect(pg.getByTestId('cmp-restart')).toBeDisabled({ timeout: 15_000 })
    await expect(pg.getByTestId('cmp-why')).toContainText('Stop it first')
    expect((await page.request.post('/api/computer/restart')).status()).toBe(409)
    expect((await page.request.post('/api/computer/shutdown', { data: { ports_off_first: true } })).status()).toBe(409)
    expect((await sim(page)).last_action).toBeNull()
  } finally {
    await page.request.post('/api/capture/stop', { data: {} })
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 30_000 }).toBe('idle')
  }
})

test('without the permission the buttons are greyed with their reason', async ({ page }) => {
  await sim(page, { actions: false })
  await page.goto('/')
  const pg = await openSettings(page, 'computer')
  await expect(pg.getByTestId('cmp-shutdown')).toBeDisabled()
  await expect(pg.getByTestId('cmp-why')).toContainText('does not allow SkyCtl')
  await sim(page, { actions: true })
})
