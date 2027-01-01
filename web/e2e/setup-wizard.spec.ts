import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { glovesFor } from './gloves'

// The first-run wizard (ADR 0060 to 0063): a Modal that opens on a box whose setup is not done, resumes from the step kept on the box, can be skipped
// everywhere, and never shows on a box that is done. The state of the box is put back with the test route (the real route never moves backward).
// The location hop's routes (`/api/site/handshake*`) are not in this server yet: the nonce check is answered by the test.
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
/** The password and phone steps after the place: skip the password (and say yes to the cost), then finish. */
async function throughSecurity(page: Page) {
  await expect(page.getByTestId('setup-password')).toBeVisible()
  await page.getByRole('button', { name: 'Skip for now' }).click()
  await page.getByTestId('skip-anyway').click()
  await expect(page.getByTestId('setup-phone')).toBeVisible()
  await page.getByRole('button', { name: 'Finish', exact: true }).click()
}
const setStep = (page: Page, step: string) => post(page, '/debug/sim-box-setup', { step })
const wizard = (page: Page) => page.getByRole('dialog', { name: 'Set up SkyCtl', exact: true })
const boxState = async (page: Page) => (await (await page.request.get('/api/box')).json()) as { name: string; setup: { step: string } }

// (on a Mac or Windows developer machine the server offers the colour sky picture's step: these walks are the Linux box's)
test.beforeEach(async ({ page }) => { await resetSimulators(page); await page.route('**/api/sky/colour', (r) => r.fulfill({ json: { available: false } })); await put(page, '/ui', { key: 'ui.tour_seen', value: true }); await setStep(page, 'name') })
// every other test file runs on a box that is done
test.afterEach(async ({ page }) => { await setStep(page, 'done'); await put(page, '/site', { latitude: 40, longitude: -105 }) })

test('a new box opens the wizard at the welcome screen and walks name, mode and place to the end', async ({ page }) => {
  await page.goto('/')
  // the suite is Gloves (e2e/gloves.ts); a new device has no size stored: Automatic
  await page.evaluate(() => localStorage.removeItem('rf-ui-size'))
  await page.reload()
  await expect(wizard(page)).toBeVisible()
  await expect(page.getByTestId('setup-welcome')).toContainText('Welcome to SkyCtl')
  await expect(page.getByTestId('setup-welcome')).toContainText('This computer is new')
  await page.getByRole('button', { name: 'Start setup' }).click()
  // the size of the controls, for this device: Automatic is preselected, a choice changes the whole sheet at once and is kept on this device only
  await expect(page.getByTestId('setup-size')).toBeVisible()
  await expect(page.getByRole('radio', { name: 'Automatic' })).toBeChecked()
  await expect(page.getByTestId('size-preview')).toBeVisible()
  await page.getByRole('radio', { name: 'Compact' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-size', 'compact')
  expect(await page.evaluate(() => localStorage.getItem('rf-ui-size'))).toBe('compact')
  await page.getByRole('radio', { name: 'Gloves' }).click() // the rest of the suite is Gloves
  await expect(page.locator('html')).toHaveAttribute('data-size', 'gloves')
  await page.getByRole('button', { name: 'Next', exact: true }).click()

  // the name: empty greys Next with its reason
  const name = page.getByLabel('Name', { exact: true })
  await expect(name).toBeVisible()
  await name.fill('')
  const next = page.getByRole('button', { name: 'Next', exact: true })
  await expect(next).toBeDisabled()
  await expect(page.locator(`[id="${await next.getAttribute('aria-describedby')}"]`)).toContainText('Give it a name.')
  await name.fill('Garden scope')
  await expect(page.getByText('12 of 40')).toBeVisible()
  // nothing sticks out sideways, even at 320 px
  await page.setViewportSize({ width: 320, height: 640 })
  expect(await page.getByTestId('setup-name').evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0)
  await next.click()

  // the mode: Deep sky is offered, labelled Beta, and solar is the default
  await expect(page.getByTestId('setup-mode')).toBeVisible()
  const deep = page.getByRole('radio', { name: 'Deep sky' })
  await expect(deep).toBeEnabled()
  await expect(deep.getByTestId('beta-badge')).toBeVisible()
  await expect(page.getByRole('radio', { name: 'Solar and planetary' })).toBeChecked()
  expect((await boxState(page)).name).toBe('Garden scope')
  expect((await boxState(page)).setup.step).toBe('mode')
  await page.getByRole('button', { name: 'Next', exact: true }).click()

  // the place: typed numbers are checked, then used
  await expect(page.getByTestId('setup-place')).toBeVisible()
  await page.getByTestId('setup-type-it').click()
  await page.getByLabel('Latitude (N)').fill('95')
  await page.getByLabel('Longitude (E)').fill('abc')
  await page.getByRole('button', { name: 'Use these numbers' }).click()
  await expect(page.getByText('Latitude is between -90 and 90.')).toBeVisible()
  await expect(page.getByText('I could not read that.')).toBeVisible()
  await page.getByLabel('Latitude (N)').fill('40 N')
  await page.getByLabel('Longitude (E)').fill('105 W')
  await page.getByRole('button', { name: 'Use these numbers' }).click()
  await expect(page.getByTestId('setup-site')).toContainText('40.0000, -105.0000')
  expect((await boxState(page)).setup.step).toBe('location')
  await page.getByRole('button', { name: 'Next', exact: true }).click()
  await throughSecurity(page)

  // done: what was set, one next step
  await expect(page.getByTestId('setup-done')).toContainText('Garden scope is ready')
  await expect.poll(async () => (await boxState(page)).setup.step).toBe('done')
  await page.getByRole('button', { name: 'Open the Camera tab' }).click()
  await expect(wizard(page)).toHaveCount(0)
  await expect(page.getByRole('tab', { name: /^Camera/ })).toHaveAttribute('aria-selected', 'true')
  // and it does not come back
  await page.reload()
  await expect(page.getByRole('button', { name: 'Settings', exact: true })).toBeVisible()
  await expect(wizard(page)).toHaveCount(0)
})

test('it resumes at the step kept on the box, after a reload and on another device', async ({ page, browser }) => {
  await setStep(page, 'mode')
  await page.goto('/')
  await expect(page.getByTestId('setup-mode')).toBeVisible()
  await page.reload()
  await expect(page.getByTestId('setup-mode')).toBeVisible()
  const other = await browser.newContext({ baseURL: new URL(page.url()).origin, locale: 'en-US', storageState: glovesFor(page.url()) })
  const p2 = await other.newPage()
  await p2.goto('/')
  await expect(p2.getByTestId('setup-mode')).toBeVisible()
  await other.close()
  await setStep(page, 'location')
  await page.reload()
  await expect(page.getByTestId('setup-place')).toBeVisible()
})

test('Skip on the place step finishes without a site; Not now closes the wizard on this phone and Settings > Box finishes it', async ({ page }) => {
  await setStep(page, 'location')
  await page.goto('/')
  await expect(page.getByTestId('setup-place')).toBeVisible()
  await page.getByRole('button', { name: 'Skip', exact: true }).click()
  await throughSecurity(page)
  await expect(page.getByTestId('setup-done')).toBeVisible()
  await expect.poll(async () => (await boxState(page)).setup.step).toBe('done')
  await page.getByRole('button', { name: 'Open the Camera tab' }).click()
  await expect(wizard(page)).toHaveCount(0)

  // a second box state: Not now, then a reload does not ask again; Finish setup opens it at the step
  await setStep(page, 'mode')
  await page.reload()
  await expect(page.getByTestId('setup-mode')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(wizard(page)).toHaveCount(0)
  await page.reload()
  await expect(page.getByRole('button', { name: 'Settings', exact: true })).toBeVisible()
  await expect(wizard(page)).toHaveCount(0)
  await page.goto('/#settings/box')
  await page.getByTestId('box-setup').click()
  await expect(page.getByTestId('setup-mode')).toBeVisible()
  await expect(page.getByTestId('setup-wizard')).not.toHaveAttribute('data-rerun', 'true')
})

test('the welcome screen says Not now and leaves the box untouched', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByTestId('setup-welcome')).toBeVisible()
  await page.getByRole('button', { name: 'Not now' }).click()
  await expect(wizard(page)).toHaveCount(0)
  expect((await boxState(page)).setup.step).toBe('name')
})

test('a box that is done never shows the wizard', async ({ page }) => {
  await setStep(page, 'done')
  await page.goto('/')
  await expect(page.getByRole('button', { name: 'Settings', exact: true })).toBeVisible()
  await expect(wizard(page)).toHaveCount(0)
})

test('the phone comes back from the location page: a number the box did not issue sets nothing; a confirmed one sets the site only on Use', async ({ page }) => {
  await setStep(page, 'location')
  await put(page, '/site', { latitude: 40, longitude: -105 })
  // a forged nonce: the box says no
  await page.route('**/api/site/handshake/check', (r) => r.fulfill({ json: { ok: false } }))
  await page.goto('/?hop=1#site=12.5,-45.25,30&n=forged')
  await expect(page.getByTestId('setup-place')).toBeVisible()
  await expect(page.getByRole('alert')).toContainText('not issued by this computer')
  await expect(page.getByTestId('setup-confirm')).toHaveCount(0)
  expect(new URL(page.url()).hash).toBe('') // the numbers are out of the address bar
  expect((await (await page.request.get('/api/status')).json()).site).toMatchObject({ latitude: 40, longitude: -105 })
  // a nonce the box issued: the numbers are shown, and nothing changes until Use
  await page.unroute('**/api/site/handshake/check')
  await page.route('**/api/site/handshake/check', (r) => r.fulfill({ json: { ok: true } }))
  await page.goto('/?hop=2#site=12.5,-45.25,30&n=good')
  await expect(page.getByTestId('setup-confirm')).toBeVisible()
  await expect(page.getByTestId('cand-lat')).toContainText('12.5000')
  await expect(page.getByTestId('cand-lon')).toContainText('-45.2500')
  expect((await (await page.request.get('/api/status')).json()).site).toMatchObject({ latitude: 40, longitude: -105 })
  await page.getByRole('button', { name: 'Use this site' }).click()
  await expect(page.getByTestId('setup-site')).toContainText('12.5000, -45.2500')
  expect((await (await page.request.get('/api/status')).json()).site).toMatchObject({ latitude: 12.5, longitude: -45.25 })
})

// The phone comes back to a box whose setup is DONE (Settings > Box > Run setup again, then the hop): nothing but the returned numbers asks for the wizard,
// and it used to be dropped the moment the box had checked the nonce, before the confirmation was drawn. The nonce here is a real one (the box checks it once).
const issueNonce = async (page: Page) => ((await (await post(page, '/site/handshake')).json()) as { nonce: string }).nonce

test('a box that is done: coming back from the location page shows the place step with the numbers to confirm, and Use sets the site', async ({ page }) => {
  await setStep(page, 'done')
  await put(page, '/site', { latitude: 40, longitude: -105 })
  await page.goto(`/#site=12.5,-45.25,30&n=${await issueNonce(page)}`)
  await expect(page.getByTestId('setup-confirm')).toBeVisible()
  await expect(page.getByTestId('cand-lat')).toContainText('12.5000')
  await expect(page.getByTestId('cand-lon')).toContainText('-45.2500')
  expect(new URL(page.url()).hash).toBe('') // the numbers are out of the address bar
  expect((await (await page.request.get('/api/status')).json()).site).toMatchObject({ latitude: 40, longitude: -105 })
  await page.getByRole('button', { name: 'Use this site' }).click()
  await expect(page.getByTestId('setup-site')).toContainText('12.5000, -45.2500')
  expect((await (await page.request.get('/api/status')).json()).site).toMatchObject({ latitude: 12.5, longitude: -45.25 })
})

test('a box that is done, a slow status and a phone that said Not now once: the numbers are kept and still shown', async ({ page }) => {
  await setStep(page, 'done')
  const id = (await (await page.request.get('/api/status')).json()).box?.id as string
  await page.addInitScript((b) => localStorage.setItem('sk-setup-dismissed', b), id)
  await page.route('**/api/status', async (r) => { await new Promise((f) => setTimeout(f, 1500)); await r.continue() })
  await page.goto(`/#site=12.5,-45.25,30&n=${await issueNonce(page)}`)
  await expect(page.getByTestId('setup-confirm')).toBeVisible({ timeout: 15_000 })
  await expect(page.getByTestId('cand-lat')).toContainText('12.5000')
})

// S3.5: on a secure address (the box's https://<box>.<tailnet>.ts.net served by `tailscale serve`; here localhost, which the browser also counts as
// secure) the phone's location is asked in place: no detour to the project's location page, no nonce asked of the box, the numbers still wait for Use.
test('on a secure address the wizard asks for the location in place, with no detour', async ({ page, context }) => {
  await context.grantPermissions(['geolocation'])
  await context.setGeolocation({ latitude: 12.5, longitude: -45.25, accuracy: 30 })
  await setStep(page, 'location')
  const asked: string[] = []
  page.on('request', (r) => { if (/handshake|location\/ping\.txt/.test(r.url())) asked.push(r.url()) })
  await page.goto('/')
  await expect(page.getByTestId('setup-place')).toContainText('so there is no detour')
  await page.getByTestId('setup-use-phone').click()
  await expect(page.getByTestId('setup-confirm')).toBeVisible()
  await expect(page.getByTestId('cand-lat')).toContainText('12.5000')
  await expect(page.getByTestId('cand-lon')).toContainText('-45.2500')
  expect(asked).toEqual([])
  // nothing is applied until Use
  expect((await (await page.request.get('/api/status')).json()).site).toMatchObject({ latitude: 40, longitude: -105 })
  await page.getByRole('button', { name: 'Use this site' }).click()
  await expect(page.getByTestId('setup-site')).toContainText('12.5000, -45.2500')
})

test('on a plain http address the wizard keeps the detour, and says so', async ({ page }) => {
  await page.addInitScript(() => { Object.defineProperty(window, 'isSecureContext', { value: false, configurable: true }) })
  await setStep(page, 'location')
  await page.goto('/')
  await expect(page.getByTestId('setup-place')).toContainText('A phone only shares its location with a secure page')
  await expect(page.getByTestId('setup-use-phone')).toBeVisible()
})
