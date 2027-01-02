import { expect, Page, test } from '@playwright/test'
import { openSettings, resetSimulators, stopCapture } from './reset'

// Power and computer (issue #206): shown only where the machine has something to show, with a chip on the picture for a weak supply or a low battery.
// The readings are the simulator's hook (`/api/debug/sim-power`), so the tests do not depend on the machine they run on.
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const sim = (page: Page, body: Record<string, unknown>) => post(page, '/debug/sim-power', body)

/**
 * The power choices as a new box has them. The keep-awake choice goes alone and first: a Mac or Windows box refuses a request that switches a stop on (the
 * low-battery stop, `unsupported.rs`), and a refused request changes nothing, so the keep-awake choice sent together with it stayed on 'always' and every
 * later spec's screen showed the 'Kept awake' chip (it moved the picture under the region handles of region-ui).
 */
async function restorePower(page: Page) {
  await put(page, '/power', { keep_awake: 'recording' })
  await put(page, '/power', { low_battery_stop: true, low_battery_percent: 5, low_battery_poweroff: false, undervoltage_stop_s: 0 })
}

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim0' })
  await put(page, '/ui', { key: 'ui.tab', value: 'camera' })
  await restorePower(page)
})
test.afterEach(async ({ page }) => {
  // the settings first: with the hook cleared while 'always' is still chosen, the engine would try the machine's real logind (which a CI runner may not
  // have) and back off for 30 s, and the next test's simulated hold would wait for that
  await restorePower(page)
  await sim(page, { clear: true })
  await put(page, '/ui', { key: 'ui.tab', value: 'camera' })
  await stopCapture(page)
})

async function openPower(page: Page) {
  await page.goto('/')
  await openSettings(page, 'power')
}

test('a machine with no battery, no sleep and no Pi supply has no Power section', async ({ page }) => {
  await sim(page, { can_sleep: false, has_lid: false })
  await page.goto('/')
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-row-advanced')).toBeVisible()
  await expect(page.getByTestId('settings-row-power')).toHaveCount(0)
})

test('a laptop on its battery: the battery and the choices, a chip when it is low, and the stop level is a setting', async ({ page }) => {
  await sim(page, { battery_percent: 42, can_sleep: true, has_lid: true })
  await page.goto('/')
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-sum-power')).toContainText('battery 42%')
  await page.getByTestId('settings-row-power').click()
  const region = page.getByRole('group', { name: 'Battery' })
  await expect(region).toContainText('Battery 42%')
  await expect(region).toContainText('discharging')
  // the stop is on by default; choosing another level is saved
  await page.getByRole('radio', { name: '10%' }).click()
  await expect(page.getByRole('radio', { name: '10%' })).toBeChecked()
  await expect.poll(async () => ((await (await page.request.get('/api/status')).json()).power.settings.low_battery_percent)).toBe(10)
  // the keep-awake choice is there on a machine that can sleep, and says what it cannot do
  const awake = page.getByRole('group', { name: 'Keep the computer awake' })
  await expect(awake).toContainText('closing the lid')
  await awake.getByRole('radio', { name: 'Always while running' }).click()
  await expect(awake.getByRole('radio', { name: 'Always while running' })).toBeChecked()
  await expect.poll(async () => ((await (await page.request.get('/api/status')).json()).power.settings.keep_awake)).toBe('always')
  await expect(awake).toContainText('being kept awake now')
  // at 12 percent and falling the picture says so
  await page.keyboard.press('Escape')
  await sim(page, { battery_percent: 12, can_sleep: true, has_lid: true })
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(page.getByText('Battery 12%')).toBeVisible()
})

test('a mini PC with no lid does not mention one, and a Pi shows its supply and an under-voltage chip', async ({ page }) => {
  await sim(page, { can_sleep: true, has_lid: false })
  await openPower(page)
  await expect(page.getByRole('group', { name: 'Keep the computer awake' })).not.toContainText('closing the lid')
  await sim(page, { undervoltage: true, input_v: 4.5, can_sleep: false, has_lid: false })
  await page.goto('/')
  await expect(page.getByText('Under-voltage 4.50 V')).toBeVisible()
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-sum-power')).toContainText('under-voltage')
  await page.getByTestId('settings-row-power').click()
  const supply = page.getByRole('group', { name: 'Power supply' })
  await expect(supply).toContainText('Under-voltage right now')
  await expect(supply).toContainText('4.50 V')
  await expect(page.getByRole('group', { name: 'Keep the computer awake' })).toHaveCount(0)
})

test('a Pi 5 says whether the USB current limit is lifted, and warns that lifting it needs a verified 5 V / 5 A supply', async ({ page }) => {
  await sim(page, { input_v: 5.1, undervoltage: false })
  const usb = { value: false as boolean | null }
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); if (s.power?.pi) s.power.pi.usb_max_current = usb.value; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  await openPower(page)
  const line = page.getByTestId('usb-current')
  await expect(line).toContainText('USB current limit: default')
  await expect(line).toContainText('verified 5 V / 5 A supply')
  usb.value = true
  await expect(line).toContainText('lifted (usb_max_current_enable=1)', { timeout: 10_000 })
  await expect(line).toContainText('only safe on a supply that really delivers 5 V at 5 A')
  usb.value = null // a machine that does not say (not a Pi 5): no line at all
  await expect(line).toHaveCount(0, { timeout: 10_000 })
})
