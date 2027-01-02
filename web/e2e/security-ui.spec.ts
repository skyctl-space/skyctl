import { expect, test, Page, Route } from '@playwright/test'
import { openSettings } from './reset'

/**
 * The screens of the security pages that need a state the shared test server never has (a box with a password, a 429, a device, a code that
 * runs out), played against answers made in the browser: `page.route` answers the auth routes, the page's own, and nothing is kept on the server, so
 * nothing is left behind for the next test. The real server's side is `security.spec.ts`.
 */
const json = (route: Route, body: unknown, status = 200, headers: Record<string, string> = {}) =>
  route.fulfill({ status, headers: { 'content-type': 'application/json', ...headers }, body: JSON.stringify(body) })

// the theme is kept on the box, which the specs before this one share: these tests expect the night theme a new box has
test.beforeEach(async ({ page }) => { expect((await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })).ok()).toBe(true) })

interface Box { auth: 'open' | 'password'; me: null | { role: 'admin' | 'device'; kind: string; label: string }; sessions?: Record<string, unknown>[] }
async function fakeBox(page: Page, box: Box) {
  await page.route('**/api/hello', (r) => json(r, { box_id: 'b7k2x9', name: 'Garden scope', version: '0.0.0', api: 1, auth: box.auth }))
  await page.route('**/api/auth/me', (r) => (box.me ? json(r, box.me) : json(r, { error: 'sign in' }, 401)))
  await page.route('**/api/auth/sessions', (r) => json(r, box.sessions ?? []))
}
const NOW = Math.floor(Date.now() / 1000)
/** An Admin's laptop, two phones added with a code, and a token: the list the page shows with a password set. */
const SESSIONS = [
  { id: 's_other1', kind: 'pair', label: 'iPhone', role: 'device', created: NOW - 86400, last_seen: NOW - 3600, last_address: '127.0.0.1', current: false },
  { id: 's_me', kind: 'login', label: 'Laptop', role: 'admin', created: NOW - 7200, last_seen: NOW, last_address: '127.0.0.1', current: true },
  { id: 's_other2', kind: 'pair', label: 'iPad', role: 'device', created: NOW - 86400, last_seen: NOW - 600, last_address: '127.0.0.1', current: false },
  { id: 't_script', kind: 'token', label: 'Home automation', role: 'device', created: NOW - 86400, last_seen: null, last_address: '', current: false, expires: NOW + 90 * 86400 },
]
const sheet = (page: Page) => page.getByRole('dialog', { name: /^Sign in to/ })

test('a 401 opens the sign-in sheet; a wrong password says how many tries are left; a 429 says how long and greys the field', async ({ page }) => {
  const box: Box = { auth: 'password', me: null }
  await fakeBox(page, box)
  let n = 0
  await page.route('**/api/auth/login', (r) => (++n === 1 ? json(r, { error: 'wrong', tries_left: 3 }, 401) : json(r, { error: 'slow down', retry_after_s: 90 }, 429, { 'retry-after': '90' })))
  await page.goto('/')
  await expect(sheet(page)).toContainText(/not encrypted/)
  await sheet(page).getByLabel('Password', { exact: true }).fill('nope nope nope')
  await sheet(page).getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(sheet(page)).toContainText('You have 3 tries left')
  await sheet(page).getByLabel('Password', { exact: true }).fill('nope nope again')
  await sheet(page).getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(sheet(page).getByTestId('signin-locked')).toContainText(/Too many tries from this phone\. Try again in 1:(2\d|30)\./)
  await expect(sheet(page).getByLabel('Password', { exact: true })).toBeDisabled()
  await expect(sheet(page)).toContainText('The computer itself is fine.')
})

test('Forgot the password? says plainly what to do at the box', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: null })
  await page.goto('/')
  await sheet(page).getByRole('button', { name: 'Forgot the password?' }).click()
  const dlg = page.getByRole('dialog', { name: 'Forgot the password' })
  await expect(dlg).toContainText('sudo skyctl-server --reset-password')
  await expect(dlg).toContainText('skyctl-reset')
  await expect(dlg).toContainText('There is no email reset.')
})

test('the reset page needs the code and a long enough password, then signs in', async ({ page }) => {
  const box: Box = { auth: 'password', me: null }
  await fakeBox(page, box)
  let body: Record<string, string> = {}
  await page.route('**/api/auth/password', (r) => { body = r.request().postDataJSON(); return r.fulfill({ status: 204 }) })
  await page.route('**/api/auth/login', (r) => { box.me = { role: 'admin', kind: 'session', label: '' }; return json(r, { role: 'admin' }) })
  await page.goto('/#reset')
  const dlg = page.getByRole('dialog', { name: 'Reset the password' })
  await expect(dlg).toBeVisible()
  await expect(dlg.getByRole('button', { name: 'Reset the password', exact: true })).toBeDisabled()
  await dlg.getByLabel('Reset code').fill('ABCD-1234')
  await dlg.getByLabel('New password').fill('a long new password')
  await dlg.getByRole('button', { name: 'Reset the password', exact: true }).click()
  await expect(dlg).toHaveCount(0)
  expect(body).toEqual({ new: 'a long new password', reset_code: 'ABCD-1234' })
})

test('a code typed on the sign-in sheet connects this browser as a device', async ({ page }) => {
  const box: Box = { auth: 'password', me: null }
  await fakeBox(page, box)
  let sent: Record<string, string> = {}
  await page.route('**/api/auth/pair', (r) => { sent = r.request().postDataJSON(); box.me = { role: 'device', kind: 'session', label: 'Phone' }; return json(r, { role: 'device', box_id: 'b7k2x9' }) })
  await page.goto('/')
  await sheet(page).getByRole('button', { name: 'I have a 6-digit code' }).click()
  await page.getByLabel('6-digit code').fill('123456')
  await page.getByRole('button', { name: 'Connect', exact: true }).click()
  await expect(page.getByTestId('signin-sheet')).toHaveCount(0)
  expect(sent.code).toBe('123456')
})

test('a scanned QR code opens the pairing page, takes the secret out of the address and sends it only on Connect', async ({ page }) => {
  const box: Box = { auth: 'password', me: null }
  await fakeBox(page, box)
  let sent: Record<string, string> = {}
  await page.route('**/api/auth/pair', (r) => { sent = r.request().postDataJSON(); box.me = { role: 'device', kind: 'session', label: 'Pixel' }; return json(r, { role: 'device', box_id: 'b7k2x9' }) })
  await page.goto('/#pair=abc123.0123456789abcdef')
  const dlg = page.getByRole('dialog', { name: 'Connect to Garden scope?' })
  await expect(dlg).toBeVisible()
  expect(page.url()).not.toContain('pair=')
  // the sign-in sheet waits behind it
  await expect(sheet(page)).toHaveCount(0)
  await dlg.getByLabel('Name this device').fill('Pixel')
  await dlg.getByRole('button', { name: 'Connect', exact: true }).click()
  await expect(dlg).toHaveCount(0)
  expect(sent).toEqual({ secret: 'abc123.0123456789abcdef', label: 'Pixel' })
})

test('a device sees the admin controls greyed with the reason said once, never hidden; its own row and Sign out stay', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: { role: 'device', kind: 'session', label: 'Phone' } })
  await page.goto('/')
  const pg = await openSettings(page, 'security')
  await expect(pg.getByTestId('sec-why')).toHaveText('Only the person who knows the password can change this.')
  await expect(pg.getByText('Only the person who knows the password can change this.')).toHaveCount(1)
  await expect(pg.getByTestId('add-device-open')).toBeDisabled()
  await expect(pg.getByTestId('password-change-open')).toBeDisabled()
  await expect(pg.getByTestId('password-change-open')).toHaveAttribute('aria-describedby', 'sec-why')
  // New token says its own reason, not "give it a name"
  await expect(pg.getByTestId('token-new')).toBeDisabled()
  await expect(pg.getByTestId('token-off-why')).toHaveText('Only an Admin can make tokens.')
  // "Devices with access" is never a heading with nothing under it
  const devices = pg.getByTestId('devices')
  await expect(devices.getByTestId('device-row')).toHaveCount(1)
  await expect(devices.getByTestId('device-row')).toContainText('Phone')
  await expect(devices.getByTestId('device-row')).toContainText('This device')
  await expect(devices.getByTestId('devices-admin-only')).toHaveText('Only an Admin can see the list.')
  // its own Sign out stays
  await expect(pg.getByTestId('sign-out')).toBeEnabled()
})

test('the page starts with where the computer stands: no password, with the form to set one as the action', async ({ page }) => {
  await fakeBox(page, { auth: 'open', me: null })
  await page.goto('/#settings/security')
  const status = page.getByTestId('sec-status')
  await expect(status).toHaveAttribute('data-state', 'open')
  await expect(status.locator('.badge')).toHaveText(/no password/i)
  await expect(status.getByTestId('password-block')).toBeVisible()
  // the greyed Set password says why from the start
  await expect(status.getByRole('button', { name: 'Set password' })).toBeDisabled()
  await expect(status).toContainText('At least 8 characters.')
  await expect(page.getByTestId('password-change-open')).toHaveCount(0)
  await expect(page.getByTestId('token-off-why')).toHaveText('Set a password first.')
})

test('with a password: Protected on top, this device first, the others, the token, then Add a device; Sign out every other device asks once', async ({ page }) => {
  const deleted: string[] = []
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Laptop' }, sessions: SESSIONS })
  await page.route('**/api/auth/sessions/*', (r) => { deleted.push(r.request().url().split('/').pop()!); return r.fulfill({ status: 204 }) })
  await page.goto('/#settings/security')
  const status = page.getByTestId('sec-status')
  await expect(status).toHaveAttribute('data-state', 'password')
  await expect(status.locator('.badge')).toHaveText(/protected/i)
  const devices = page.getByTestId('devices')
  const rows = devices.locator('li.acc-row')
  await expect(rows).toHaveCount(4)
  await expect(rows.nth(0)).toContainText('Laptop')
  await expect(rows.nth(0)).toContainText('This device')
  await expect(rows.nth(0).getByTestId('sign-out')).toBeVisible()
  await expect(rows.nth(1)).toContainText('iPhone')
  await expect(rows.nth(1)).toContainText('Added with a code')
  await expect(rows.nth(3)).toHaveAttribute('data-testid', 'token-row')
  await expect(rows.nth(3)).toContainText('never used')
  await expect(rows.nth(3)).toContainText('expires')
  // no separate "This device" section any more
  await expect(page.getByRole('heading', { name: 'This device', exact: true })).toHaveCount(0)
  // Add a device is the list's foot
  const addBox = await devices.getByTestId('add-device-open').boundingBox()
  const lastRow = await rows.nth(3).boundingBox()
  expect(addBox!.y).toBeGreaterThan(lastRow!.y)
  await devices.getByTestId('sign-out-others').click()
  await expect(devices.getByTestId('sign-out-others-confirm')).toContainText('Sign out the 2 other devices?')
  await devices.getByRole('button', { name: 'Sign them out' }).click()
  await expect.poll(() => [...deleted].sort().join(',')).toBe('s_other1,s_other2')
})

test('Change password… opens the form; Change password is greyed with its reason until both fields are filled, then says what happens before it asks', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Laptop' } })
  await page.goto('/')
  const pg = await openSettings(page, 'security')
  await expect(pg.getByTestId('password-block')).toHaveCount(0)
  await pg.getByTestId('password-change-open').click()
  const block = pg.getByTestId('password-block')
  const save = block.getByRole('button', { name: 'Change password' })
  await expect(save).toBeDisabled()
  await expect(block).toContainText('Type the current password, then a new one of at least 8 characters.')
  await block.getByLabel('Current password').fill('the old password')
  await block.getByLabel('New password').fill('the new password')
  await save.click()
  await expect(block.getByTestId('password-confirm')).toContainText('Other devices and every token are signed out')
  await block.getByRole('button', { name: 'Cancel' }).click()
  await block.getByRole('button', { name: 'Cancel' }).click()
  await expect(pg.getByTestId('password-block')).toHaveCount(0)
})

test('the security log says each record in words and hides the ordinary requests behind a switch', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Laptop' } })
  const events = [
    { seq: 1, t: '2027-01-02T09:00:00Z', event: 'security.login', actor: { label: 'Laptop', role: 'admin' }, address: '127.0.0.1' },
    { seq: 2, t: '2027-01-02T09:01:00Z', event: 'request', actor: { label: 'Laptop' }, address: '127.0.0.1', detail: { method: 'PUT', path: '/api/settings', status: 200 } },
    { seq: 3, t: '2027-01-02T09:02:00Z', event: 'security.login_failed', actor: null, address: '127.0.0.1' },
    { seq: 4, t: '2027-01-02T09:03:00Z', event: 'security.pair_used', actor: null, address: '127.0.0.1', detail: { label: 'iPhone' } },
  ]
  await page.route('**/api/audit*', (r) => json(r, { head: 4, events }))
  await page.goto('/#settings/security')
  await page.locator('summary').filter({ hasText: 'Security log' }).click()
  const list = page.getByTestId('audit-list')
  await expect(list.locator('li')).toHaveCount(3)
  await expect(list.locator('li').first()).toContainText('Device added: iPhone')
  await expect(list.locator('li[data-event="security.login_failed"]')).toContainText('Wrong password')
  await expect(list.locator('li[data-event="security.login"]')).toContainText('Signed in')
  await expect(list).not.toContainText('security.')
  await page.getByRole('switch', { name: 'Show every request' }).check()
  await expect(list.locator('li')).toHaveCount(4)
  await expect(list.locator('li[data-event="request"]')).toContainText('Request PUT /api/settings: 200')
})

test('the roles are plain paragraphs in a fold, and a fold keeps its chevron at the right edge when it opens', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Laptop' } })
  await page.goto('/#settings/security')
  const roles = page.getByTestId('sec-roles')
  await expect(roles).toBeHidden()
  const summary = page.locator('summary').filter({ hasText: 'Security log' })
  const chev = summary.locator('.chev')
  const before = await chev.boundingBox()
  await summary.click()
  await expect(page.getByTestId('audit-list')).toBeAttached()
  // the chevron turns over in .15 s and a turning box is wider for a moment: wait for it to settle, then compare
  await expect.poll(async () => Math.abs((await chev.boundingBox())!.x - before!.x)).toBeLessThan(2)
  await page.locator('summary').filter({ hasText: 'Who can do what' }).click()
  await expect(roles).toBeVisible()
  expect(await roles.locator('p').first().evaluate((el) => getComputedStyle(el).textAlign)).not.toBe('right')
})

test('Add a device shows the digits first, the QR code behind a button at night, a countdown, the live connection and a new code', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Laptop' } })
  let made = 0
  let state: Record<string, unknown> = { state: 'waiting' }
  await page.route('**/api/auth/pairing', (r) => { made++; return json(r, { id: `p${made}`, code: '123456', qr_url: `http://garden.local/#pair=p${made}.secret`, expires_at: Date.now() + 5 * 60_000 }) })
  await page.route('**/api/auth/pairing/*', (r) => (r.request().method() === 'DELETE' ? r.fulfill({ status: 204 }) : json(r, state)))
  await page.goto('/#settings/security/add-device')
  const panel = page.getByTestId('pair-panel')
  await expect(panel.getByTestId('pair-digits')).toHaveText('123 456')
  await expect(panel.getByTestId('qr-code')).toHaveCount(0)
  await expect(panel.getByTestId('pair-waiting')).toContainText(/Works for [45]:\d\d, then it expires\./)
  await panel.getByRole('button', { name: 'Show code (bright)' }).click()
  await expect(panel.getByTestId('qr-code')).toBeVisible()
  state = { state: 'used', device: { label: 'iPhone' } }
  await expect(panel.getByTestId('pair-used')).toContainText('iPhone is connected.', { timeout: 10_000 })
  await panel.getByRole('button', { name: 'New code for another device' }).click()
  await expect.poll(() => made).toBe(2)
})

test('a code that has run out says so and offers a new one', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Laptop' } })
  await page.route('**/api/auth/pairing', (r) => json(r, { id: 'p1', code: '654321', qr_url: 'http://garden.local/#pair=p1.secret', expires_at: Date.now() - 1000 }))
  await page.route('**/api/auth/pairing/*', (r) => (r.request().method() === 'DELETE' ? r.fulfill({ status: 204 }) : json(r, { state: 'expired' })))
  await page.goto('/#settings/security/add-device')
  await expect(page.getByTestId('pair-expired')).toHaveText('That code has expired. Make a new one.')
  await expect(page.getByRole('button', { name: 'New code', exact: true })).toBeVisible()
})

test('a new token is shown once, in a field whose text can be selected, and is gone after Done', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Laptop' } })
  await page.route('**/api/auth/tokens', (r) => json(r, { id: 't1', token: 'sk_d_exampleexampleexample', role: 'device' }))
  await page.goto('/#settings/security')
  const tokens = page.getByTestId('tokens')
  await tokens.getByTestId('token-new').click()
  // the expiry has a visible label, not one only a screen reader hears
  await expect(tokens.getByText('Expires after', { exact: true })).toBeVisible()
  await expect(tokens.getByTestId('token-create')).toBeDisabled()
  await expect(tokens).toContainText('Give the token a name first.')
  await tokens.getByLabel('Name', { exact: true }).fill('Script')
  await tokens.getByTestId('token-create').click()
  await expect(tokens.getByTestId('token-value')).toHaveValue('sk_d_exampleexampleexample')
  await expect(tokens).toContainText('You will not see this again.')
  await tokens.getByRole('button', { name: 'I have copied it' }).click()
  await expect(tokens.getByTestId('token-value')).toHaveCount(0)
})

test('a locked box says so in the sign-in sheet, with the reset instructions and no password field', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: null })
  await page.route('**/api/auth/me', (r) => json(r, { error: 'locked', key: 'error.access.locked' }, 401))
  await page.goto('/')
  await expect(page.getByTestId('box-locked')).toContainText('This computer is locked')
  await expect(page.getByTestId('box-locked')).toContainText('sudo skyctl-server --reset-password')
  await expect(page.getByLabel('Password', { exact: true })).toHaveCount(0)
})

test('a throttled box says the wait is its pace for everyone and where to go instead', async ({ page }) => {
  await fakeBox(page, { auth: 'password', me: null })
  await page.route('**/api/auth/login', (r) => json(r, { error: 'throttled', key: 'error.access.throttled', retry_after_s: 5 }, 429, { 'retry-after': '5' }))
  await page.goto('/')
  await sheet(page).getByLabel('Password', { exact: true }).fill('some password')
  await sheet(page).getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(sheet(page).getByTestId('signin-throttled')).toContainText('Sign-in is being slowed')
  await expect(sheet(page).getByTestId('signin-throttled')).toContainText('a device that is already signed in, or a reset code')
})

// Add a device asks "Who is this code for?" only once this box knows another box; with one box the code is for this computer.
async function addDevicePage(page: Page, peers: { origin: string; box_id: string; name: string; scope_id: string }[]) {
  await fakeBox(page, { auth: 'password', me: { role: 'admin', kind: 'session', label: 'Browser' } })
  await page.route('**/api/fleet/peers', (r) => json(r, { peers }))
  await page.route('**/api/auth/pairing', (r) => json(r, { id: 'p1', code: '482913', qr_url: 'http://127.0.0.1/#pair=482913', expires_at: Date.now() / 1000 + 290 }))
  await page.route('**/api/auth/pairing/*', (r) => json(r, { state: 'waiting' }))
  await page.goto('/#settings/security/add-device')
  await expect(page.getByTestId('pair-digits')).toBeVisible()
}

test('Add a device with one box has no choice of who the code is for', async ({ page }) => {
  await addDevicePage(page, [])
  await expect(page.getByTestId('pair-for')).toHaveCount(0)
})

test('Add a device with a second box known asks who the code is for, as separate label and hint', async ({ page }) => {
  await addDevicePage(page, [{ origin: 'http://second-box.local:8080', box_id: 'b_second', name: 'Second box', scope_id: '' }])
  const choice = page.getByTestId('pair-for')
  await expect(choice).toBeVisible()
  await expect(page.getByTestId('pair-for-manage')).toBeVisible()
  const disc = await page.getByTestId('pair-for-device').boundingBox()
  expect(disc!.width).toBeLessThan(30)
  const label = choice.locator('label').first()
  const [b, small] = await Promise.all([label.locator('b').boundingBox(), label.locator('small').boundingBox()])
  expect(small!.y).toBeGreaterThanOrEqual(b!.y + b!.height - 1)
})
