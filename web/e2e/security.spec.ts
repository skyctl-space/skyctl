import { expect, test, Page } from '@playwright/test'
import { openSettings } from './reset'
import { glovesFor } from './gloves'

/**
 * The security story on a real server that starts with no password (setup track slice 2, ADRs 0064 to 0066): the open-box chip, setting a password,
 * signing out and in, a device pairing by the six digits, what a device may not do, a token, and last the lockout. The server is one of its own
 * (playwright.config.ts: `secured-phone` and `secured-desktop`, one each, because a password cannot be taken off again from here): the tests run in order
 * and each one starts from where the one before it ended. The lockout is last because it blocks this address for a while.
 */
// no retry: a retry would start again from the first test, on a server that already has a password
test.describe.configure({ mode: 'serial', retries: 0 })

const PASSWORD = 'correct horse battery'

const signInSheet = (page: Page) => page.getByRole('dialog', { name: /^Sign in to/ })
/** A fresh browser context has no session (each test has its own): open the page and sign in as the Admin, as a person does. */
async function adminPage(page: Page) {
  const me = page.waitForResponse((r) => r.url().endsWith('/api/auth/me'))
  await page.goto('/')
  if ((await (await me).status()) === 401) {
    // a page that started signed out loads again once the person is in (its saved settings could not be read): wait for that load
    const again = page.waitForEvent('load')
    await signIn(page)
    await again
  }
  await expect(signInSheet(page)).toHaveCount(0)
}
async function signIn(page: Page, password = PASSWORD) {
  const sheet = signInSheet(page)
  await expect(sheet).toBeVisible()
  await sheet.getByLabel('Password', { exact: true }).fill(password)
  await sheet.getByRole('button', { name: 'Sign in', exact: true }).click()
}

test('an open box says so with a chip that cannot be hidden, and the gear has its one dot', async ({ page }) => {
  await page.goto('/')
  const chip = page.getByRole('button', { name: 'No password · Set one' })
  await expect(chip).toBeVisible()
  // no cross beside it: it stays while the box has no password
  await expect(page.getByRole('button', { name: /hide the access chip/i })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Settings. Security needs attention.' })).toBeVisible()
  await chip.click()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'security')
  await expect(page.getByTestId('http-truth')).toContainText('Not encrypted (HTTP)')
})

test('a password is set from Security; the chip and the dot go, and nothing asks for it again', async ({ page }) => {
  await page.goto('/')
  const pg = await openSettings(page, 'security')
  const block = pg.getByTestId('password-block')
  await block.getByLabel('Password', { exact: true }).fill('short')
  await expect(block.getByRole('button', { name: 'Set password' })).toBeDisabled()
  await expect(block).toContainText('At least 8 characters.')
  await block.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await block.getByRole('button', { name: 'Set password' }).click()
  await expect(pg.getByTestId('password-done')).toContainText('Password set')
  await expect(signInSheet(page)).toHaveCount(0)
  await page.keyboard.press('Escape')
  await expect(page.getByRole('button', { name: 'No password · Set one' })).toHaveCount(0)
  await expect(page.getByTestId('settings-gear')).toBeVisible()
})

test('signing out opens the sign-in sheet and signing in closes it where the person was', async ({ page }) => {
  await adminPage(page)
  const pg = await openSettings(page, 'security')
  await pg.getByTestId('sign-out').click()
  await expect(signInSheet(page)).toBeVisible()
  await signIn(page)
  await expect(signInSheet(page)).toHaveCount(0)
  // the page is where it was: Settings is still on Security
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'security')
})

test('a second browser pairs with the six digits and is a device that cannot change security', async ({ page, browser }) => {
  await adminPage(page)
  const pg = await openSettings(page, 'security')
  await pg.getByTestId('add-device-open').click()
  await expect(page.getByTestId('add-device-page')).toBeVisible()
  const digits = (await page.getByTestId('pair-digits').innerText()).replace(/\D/g, '')
  expect(digits).toMatch(/^\d{6}$/)
  // at night the QR code waits behind a button; the six digits are first
  await expect(page.getByTestId('qr-code')).toHaveCount(0)
  await page.getByTestId('pair-show-qr').click()
  await expect(page.getByTestId('qr-code')).toBeVisible()

  const other = await browser.newContext({ baseURL: test.info().project.use.baseURL, viewport: page.viewportSize() ?? undefined, storageState: glovesFor(test.info().project.use.baseURL) })
  const second = await other.newPage()
  await second.goto('/')
  await expect(signInSheet(second)).toBeVisible()
  await signInSheet(second).getByRole('button', { name: 'I have a 6-digit code' }).click()
  await second.getByLabel('6-digit code').fill(digits)
  await second.getByLabel('Name this device').fill('Second browser')
  const reloaded = second.waitForEvent('load') // the page started signed out: it loads again, in the same place, once it is connected
  await second.getByRole('button', { name: 'Connect', exact: true }).click()
  await reloaded
  await expect(second.getByRole('dialog', { name: 'Connect with a code' })).toHaveCount(0)

  // the first page learns it without a reload
  await expect(page.getByTestId('pair-used')).toContainText('Second browser')

  // the device may move the mount and record, but not change security
  await openSettings(second, 'security')
  await expect(second.getByTestId('settings-page')).toContainText('Only the person who knows the password can change this.')
  await expect(second.getByTestId('add-device-open')).toBeDisabled()
  await expect(second.getByTestId('password-block').getByRole('button', { name: 'Set password' })).toHaveCount(0)
  expect((await second.request.get('/api/auth/sessions')).status()).toBe(403)
  expect((await second.request.get('/api/status')).status()).toBe(200)
  await other.close()
})

test('a token is shown once, works as a device and stops working when it is revoked', async ({ page, playwright }) => {
  await adminPage(page)
  const pg = await openSettings(page, 'security')
  const tokens = pg.getByTestId('tokens')
  await tokens.getByTestId('token-new').click()
  await tokens.getByLabel('Name', { exact: true }).fill('Home automation')
  await tokens.getByTestId('token-create').click()
  const value = await tokens.getByTestId('token-value').inputValue()
  expect(value).toMatch(/^sk_d_/)
  const base = test.info().project.use.baseURL!
  const bare = await playwright.request.newContext({ baseURL: base, extraHTTPHeaders: { Authorization: `Bearer ${value}` } })
  expect((await bare.get('/api/auth/me')).status()).toBe(200)
  expect((await bare.get('/api/auth/sessions')).status()).toBe(403) // a token is a device, never an Admin
  await tokens.getByRole('button', { name: 'I have copied it' }).click()
  await expect(tokens.getByTestId('token-value')).toHaveCount(0)
  // the token is listed with the devices that have access
  const row = pg.getByTestId('devices').getByTestId('token-row').filter({ hasText: 'Home automation' })
  await row.getByRole('button', { name: 'Revoke' }).click()
  await row.getByRole('button', { name: 'Revoke', exact: true }).last().click()
  await expect(pg.getByTestId('token-row').filter({ hasText: 'Home automation' })).toHaveCount(0)
  expect((await bare.get('/api/auth/me')).status()).toBe(401)
  await bare.dispose()
})

test('wrong passwords end in a lockout that says how long, and the field waits', async ({ page }) => {
  test.setTimeout(90_000) // five free tries, then the box's own wait: a slow runner needs more than the default 30 s; the test never waits the lockout out
  await page.goto('/')
  const sheet = signInSheet(page)
  await expect(sheet).toBeVisible()
  const locked = sheet.getByTestId('signin-locked')
  const signIn = sheet.getByRole('button', { name: 'Sign in', exact: true })
  const field = sheet.getByLabel('Password', { exact: true })
  // The 'not right' alert of the PREVIOUS try stays on screen until the next one is answered, so it proves nothing about this try. The sheet clears the field
  // when a wrong password is answered, and the box's lock can arrive between a fill and its click (then the button is disabled for good): after each fill
  // wait for the button to be usable or the banner, click only in the first case, then wait for the answer to THIS try (the field empty again, or the banner).
  for (let i = 0; i < 15 && !(await locked.isVisible()); i++) {
    await field.fill(`wrong password ${i}`)
    await expect.poll(async () => (await signIn.isEnabled()) || (await locked.isVisible())).toBe(true)
    if (await locked.isVisible()) break
    await signIn.click()
    await expect.poll(async () => (await locked.isVisible()) || (await field.inputValue()) === '').toBe(true)
  }
  await expect(locked).toBeVisible({ timeout: 15_000 })
  await expect(locked).toContainText(/Too many tries from this phone\. Try again in \d+:\d\d\./)
  await expect(sheet.getByLabel('Password', { exact: true })).toBeDisabled()
  await expect(sheet.getByRole('button', { name: 'Sign in', exact: true })).toBeDisabled()
})
