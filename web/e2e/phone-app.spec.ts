import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The page inside the SkyCtl app for iPhone, iPad and Android (`SkyCtlApp/<version>` in the browser's name). The iPhone app shows a plain http box through
// the phone itself, so its page is on 127.0.0.1, as the test server's is.
const IPHONE = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)'
const setStep = (page: import('@playwright/test').Page, step: string) => page.request.post('/api/debug/sim-box-setup', { data: { step } })

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await page.route('**/api/sky/colour', (r) => r.fulfill({ json: { available: false } }))
  await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
})
test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }); await setStep(page, 'done') })

async function toPhoneStep(page: import('@playwright/test').Page) {
  await setStep(page, 'location')
  await page.goto('/')
  await page.getByRole('button', { name: 'Skip', exact: true }).click()
  await page.getByRole('button', { name: 'Skip for now' }).click()
  await page.getByTestId('skip-anyway').click()
  await expect(page.getByTestId('setup-phone')).toBeVisible()
}

for (const [where, userAgent, steps] of [['in the app', `${IPHONE} SkyCtlApp/0.1.0`, 0], ['in Safari', `${IPHONE} Version/18.0 Mobile/15E148 Safari/604.1`, 1]] as const) {
  test.describe(where, () => {
    test.use({ userAgent })
    test(`the setup ${steps ? 'shows' : 'leaves out'} the Home Screen steps`, async ({ page }) => {
      await toPhoneStep(page)
      await expect(page.getByTestId('home-steps')).toHaveCount(steps)
      await expect(page.getByText('Add it to your Home Screen')).toHaveCount(steps)
      await expect(page.getByTestId('setup-phone')).not.toContainText('127.0.0.1')
    })
    test(`the status bar ${steps ? 'offers' : 'does not offer'} the Secure address for speed`, async ({ page }) => {
      await page.goto('/')
      await expect(page.locator('.sbar-btn')).toBeVisible()
      await expect(page.getByText('Safari is slow on this plain http page')).toHaveCount(steps)
    })
  })
}

test('the setup shows the name another device can open, not this device\'s own address', async ({ page }) => {
  await setStep(page, 'name')
  await page.goto('/')
  // its name on Linux, its number on the network on a Mac or Windows developer machine
  await expect(page.getByTestId('setup-host')).toHaveText(/^(skybox\.local|\d+\.\d+\.\d+\.\d+)(:\d+)?$/)
  await expect(page.getByTestId('setup-host')).not.toHaveText(/^127\./)
})

test.describe('connecting another phone from the iPhone app', () => {
  test.use({ userAgent: `${IPHONE} SkyCtlApp/0.1.0` })
  test('names the box\'s address, not 127.0.0.1', async ({ page }) => {
    // the app sends the box's own name as the Host, so that is what the box writes into the code (`access_tests.rs` pins that the code follows the Host)
    const json = (body: unknown) => ({ contentType: 'application/json', body: JSON.stringify(body) })
    await page.route('**/api/hello', (r) => r.fulfill(json({ box_id: 'b7k2x9', name: 'Garden scope', version: '0.0.0', api: 1, auth: 'password' })))
    await page.route('**/api/auth/me', (r) => r.fulfill(json({ role: 'admin', kind: 'session', label: 'iPhone' })))
    await page.route('**/api/auth/pairing', (r) => r.fulfill(json({ id: 'p1', code: '123456', qr_url: 'http://garden.local:8080/#pair=p1.secret', expires_at: Date.now() + 5 * 60_000 })))
    await page.route('**/api/auth/pairing/*', (r) => (r.request().method() === 'DELETE' ? r.fulfill({ status: 204 }) : r.fulfill(json({ state: 'waiting' }))))
    await setStep(page, 'location')
    await page.goto('/')
    await page.getByRole('button', { name: 'Skip', exact: true }).click()
    // this box has its password already
    await page.locator('[data-step="password"] [data-tour="setup-next"]').click()
    await expect(page.getByTestId('setup-phone')).toBeVisible()
    // a wide screen shows the panel at once, a phone after the button
    const another = page.getByTestId('connect-another')
    await expect(another.or(page.getByTestId('pair-panel'))).toBeVisible()
    if (await another.isVisible()) await another.click()
    await expect(page.getByTestId('pair-digits')).toHaveText('123 456')
    await expect(page.getByTestId('pair-panel')).toContainText('garden.local:8080')
    await expect(page.getByTestId('pair-panel')).not.toContainText('127.0.0.1')
  })
})
