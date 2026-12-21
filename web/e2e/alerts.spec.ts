import { expect, test, Page } from '@playwright/test'
import { openSettings } from './reset'
import { overflowing } from './overflow'

/**
 * Settings > Alerts (notifications.md): alerts to the phone through ntfy. The state-changing tests answer `/api/notify` in the browser with a small stand-in
 * (each page has its own, so the phone and the desktop run never meet); one test reads the real server, which runs with SKYCTL_NOTIFY_SIM=1 (nothing
 * leaves the machine) and only sends a test alert. No alert is ever sent to a real service and no real topic is used.
 */
interface Fake { enabled: boolean; server: string; topic: string; token: boolean; failTest: boolean; puts: unknown[] }

async function fakeApi(page: Page, over: Partial<Fake> = {}): Promise<Fake> {
  const f: Fake = { enabled: false, server: 'https://ntfy.sh', topic: 'skyctl-0123456789abcdef0123456789abcdef', token: false, failTest: false, puts: [], ...over }
  const view = () => ({
    enabled: f.enabled, server: f.server, default_server: 'https://ntfy.sh', topic: f.topic, subscribe_url: `${f.server}/${f.topic}`,
    app_url: f.server.startsWith('https://') ? `ntfy://${f.server.slice(8)}/${f.topic}` : null, token_set: f.token, repeat_after_minutes: 10, sim: false, active: 0, last: null,
  })
  await page.route('**/api/notify', async (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: view() })
    const b = r.request().postDataJSON() as Record<string, unknown>
    f.puts.push(b)
    if (typeof b.server === 'string' && !b.server.startsWith('https://')) return r.fulfill({ status: 400, json: { error: 'the alert setting server is not valid', key: 'error.notify.invalid', params: { field: 'server' } } })
    if (typeof b.enabled === 'boolean') f.enabled = b.enabled
    if (typeof b.server === 'string') f.server = b.server
    if ('token' in b) f.token = b.token != null
    if (b.new_topic) f.topic = 'skyctl-fedcba9876543210fedcba9876543210'
    return r.fulfill({ json: view() })
  })
  await page.route('**/api/notify/test', (r) => (f.failTest ? r.fulfill({ status: 502, json: { error: 'the alert could not be sent (curl_7)', key: 'error.notify.send_failed', params: { code: 'curl_7' } } }) : r.fulfill({ json: { ok: true } })))
  return f
}

const open = async (page: Page) => {
  await page.goto('/')
  await openSettings(page, 'alerts')
  await expect(page.getByTestId('alerts-page')).toHaveAttribute('data-state', /on|off/)
}

test('Alerts is a section of Settings and says the one-alert-and-one-repeat rule in words', async ({ page }) => {
  await fakeApi(page)
  await page.goto('/')
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-row-alerts')).toContainText('Alerts')
  await open(page)
  await expect(page.getByTestId('alerts-rule')).toContainText('one alert at once, and one more after 10 minutes')
  await expect(page.getByTestId('alerts-when')).toContainText('waiting for you to press Resume')
  await expect(page.getByTestId('alerts-topic')).toHaveValue('skyctl-0123456789abcdef0123456789abcdef')
  await expect(page.getByTestId('alerts-phone')).toContainText('ntfy app')
  await expect(page.getByTestId('alerts-privacy')).toContainText('no serial number')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('alerts are off until turned on, and the switch is kept by the box', async ({ page }) => {
  const f = await fakeApi(page)
  await open(page)
  await expect(page.getByRole('switch', { name: /Send alerts to my phone/ })).not.toBeChecked()
  await page.getByRole('switch', { name: /Send alerts to my phone/ }).click()
  await expect(page.getByTestId('alerts-page')).toHaveAttribute('data-state', 'on')
  expect(f.puts).toEqual([{ enabled: true }])
  await page.reload()
  await openSettings(page, 'alerts')
  await expect(page.getByRole('switch', { name: /Send alerts to my phone/ })).toBeChecked()
})

test('the topic is shown as text to copy and as a QR code, and a new one replaces it after asking', async ({ page }) => {
  const f = await fakeApi(page)
  await open(page)
  await expect(page.getByTestId('alerts-copy')).toBeVisible()
  // a night theme hides the bright code behind a button
  const show = page.getByTestId('alerts-show-qr')
  if (await show.count()) await show.click()
  await expect(page.getByTestId('alerts-qr')).toBeVisible()
  await page.getByTestId('alerts-new-topic').click()
  await expect(page.getByText('you must subscribe again')).toBeVisible()
  await page.getByTestId('alerts-new-topic-no').click()
  expect(f.puts).toEqual([])
  await page.getByTestId('alerts-new-topic').click()
  await page.getByTestId('alerts-new-topic-yes').click()
  await expect(page.getByTestId('alerts-topic')).toHaveValue('skyctl-fedcba9876543210fedcba9876543210')
  expect(f.puts).toEqual([{ new_topic: true }])
})

test('the server address is checked by the box, a token is write-only', async ({ page }) => {
  const f = await fakeApi(page)
  await open(page)
  await page.getByText('Server and access token').click()
  await page.getByTestId('alerts-server').fill('http://ntfy.example.org')
  await page.getByTestId('alerts-server-save').click()
  await expect(page.getByTestId('alerts-error')).toContainText('not valid')
  await page.getByTestId('alerts-server').fill('https://ntfy.example.org')
  await page.getByTestId('alerts-server-save').click()
  await expect(page.getByTestId('alerts-error')).toHaveCount(0)
  expect(f.server).toBe('https://ntfy.example.org')
  await expect(page.getByTestId('alerts-server-default')).toBeVisible()
  await page.getByTestId('alerts-token').fill('tk_stand_in')
  await page.getByTestId('alerts-token-save').click()
  await expect(page.getByTestId('alerts-token-clear')).toBeVisible()
  await expect(page.getByTestId('alerts-token')).toHaveValue('')
  await expect(page.locator('body')).not.toContainText('tk_stand_in')
  await page.getByTestId('alerts-token-clear').click()
  await expect(page.getByTestId('alerts-token-clear')).toHaveCount(0)
})

test('Send a test alert says it was sent, or that it could not be', async ({ page }) => {
  const f = await fakeApi(page)
  await open(page)
  await page.getByTestId('alerts-send-test').click()
  await expect(page.getByTestId('alerts-test-ok')).toContainText('Sent')
  f.failTest = true
  await page.getByTestId('alerts-send-test').click()
  await expect(page.getByTestId('alerts-test-failed')).toContainText('could not be sent')
  await expect(page.getByTestId('alerts-test-ok')).toHaveCount(0)
})

test('a device that is not an Admin is told so and the topic is never asked for in the page', async ({ page }) => {
  await page.route('**/api/notify', (r) => r.fulfill({ status: 403, json: { error: 'only an admin may do this', key: 'error.access.admin_only' } }))
  await page.goto('/')
  await openSettings(page, 'alerts')
  await expect(page.getByTestId('alerts-page')).toHaveAttribute('data-state', 'admin-only')
  await expect(page.getByTestId('alerts-admin-only')).toContainText('Admin')
})

test('the real box in test mode makes a topic, sends nothing anywhere and answers the test', async ({ page, request }) => {
  const r = await request.get('/api/notify')
  expect(r.ok()).toBeTruthy()
  const j = await r.json()
  expect(j.topic).toMatch(/^skyctl-[0-9a-f]{32}$/)
  expect(j.sim).toBe(true)
  expect(JSON.stringify(j)).not.toContain('token"')
  await page.goto('/')
  await openSettings(page, 'alerts')
  await expect(page.getByTestId('alerts-sim')).toBeVisible()
  await page.getByTestId('alerts-send-test').click()
  await expect(page.getByTestId('alerts-test-ok')).toBeVisible()
})
