import { expect, test, Page } from '@playwright/test'
import { asLinuxBox, openSettings } from './reset'
import { overflowing } from './overflow'

/**
 * Settings > Secure address (ADR 0085, slice H5). The routes are answered in the browser by a small stand-in (each page has its own): no relay, no certificate
 * authority and no real name is ever touched, and the check "can this device reach the address" asks a made-up name that the stand-in answers too.
 * What this cannot show: a real certificate in a real browser, and an iPhone (see the pull request).
 */
interface Fake {
  enabled: boolean; production: boolean; state: string; name: string | null; port: number | null; expires: string | null; renew: number | null
  last_error: { key: string; text: string } | null; retry_at?: string | null; puts: Array<Record<string, unknown>>; forgets: number; issues: number; reachable: boolean; hellos: number
}
const NAME = 'k7m2q9x4.skyctl.link'
const PORT = 8443

async function fakeApi(page: Page, over: Partial<Fake> = {}, withPolicy = true): Promise<Fake> {
  const f: Fake = { enabled: false, production: false, state: 'off', name: null, port: null, expires: null, renew: null, last_error: null, puts: [], forgets: 0, issues: 0, reachable: true, hellos: 0, ...over }
  const view = () => ({ available: true, enabled: f.enabled, production: f.production, state: f.state, name: f.name, names: f.name ? [f.name, `*.${f.name}`] : [], expires: f.expires, renew_before_days: f.renew, https: { listening: f.port != null, port: f.port }, last_error: f.last_error, retry_at: f.retry_at ?? null, relay: 'https://relay.skyctl.link' })
  const status = () => (f.enabled || f.name ? { enabled: f.enabled, state: f.state, name: f.name, expires: f.expires, production: f.production, last_error: f.last_error, https_port: f.port } : null)
  await page.route('**/api/secure-address', async (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: view() })
    const b = r.request().postDataJSON() as Record<string, unknown>
    f.puts.push(b)
    if (typeof b.enabled === 'boolean') {
      f.enabled = b.enabled
      if (b.enabled && !f.name) { f.state = 'issued'; f.name = NAME; f.port = PORT; f.expires = '2027-03-20T10:00:00Z'; f.renew = 30 }
      if (!b.enabled) f.state = 'off'
    }
    if (typeof b.production === 'boolean') f.production = b.production
    return r.fulfill({ json: view() })
  })
  await page.route('**/api/secure-address/forget', (r) => { f.forgets++; Object.assign(f, { enabled: false, state: 'off', name: null, port: null, expires: null, renew: null }); return r.fulfill({ json: { ...view(), relay_told: true } }) })
  await page.route('**/api/secure-address/issue', (r) => { f.issues++; f.state = 'ordering'; return r.fulfill({ status: 202, json: view() }) })
  await page.route(`https://${NAME}:${PORT}/api/hello`, (r) => { f.hellos++; return f.reachable ? r.fulfill({ json: { box_id: 'x', name: 'box' }, headers: { 'access-control-allow-origin': '*' } }) : r.abort('failed') })
  // the real server names no address (its feature is off), so its policy rightly refuses the fetch; the stand-in makes the page's policy the one a box with this name sends
  if (withPolicy) await page.route((u) => u.pathname === '/', async (r) => {
    if (r.request().resourceType() !== 'document') return r.fallback()
    const res = await r.fetch()
    const csp = (res.headers()['content-security-policy'] ?? '').replace("connect-src 'self'", `connect-src 'self' https://${NAME}:${PORT}`)
    return r.fulfill({ response: res, headers: { ...res.headers(), 'content-security-policy': csp } })
  })
  // the status carries the line for the list (and the iPhone offer): the page's own socket is the server's, so a stand-in cannot add to it; the test reads the page instead
  void status
  return f
}

// the page of this section is the Linux box's: a Mac or Windows server would show its "not available" note instead (the stand-in below is the Linux server)
test.beforeEach(async ({ page }) => { await asLinuxBox(page) })

const open = async (page: Page) => {
  await page.goto('/')
  await openSettings(page, 'secure-address')
  await expect(page.getByTestId('secure-page')).toHaveAttribute('data-state', /off|issued|error|ordering|rate_limited/)
}

test('off: what it is for, the long explanation behind More, no certificate talk of staging', async ({ page }) => {
  await fakeApi(page)
  await open(page)
  const pg = page.getByTestId('secure-page')
  await expect(pg).toContainText('Safari on an iPhone or iPad runs this page about 20 times slower')
  await expect(page.getByTestId('secure-on')).toBeEnabled()
  await expect(page.getByTestId('secure-address')).toHaveCount(0)
  await page.getByTestId('secure-more').click()
  const why = page.getByTestId('secure-why')
  await expect(why).toContainText('skyctl.link')
  await expect(why).toContainText('private key is made on the computer and never leaves it')
  await expect(why).toContainText('Let')
  await expect(why).toContainText('public DNS')
  await page.getByRole('button', { name: 'Close', exact: true }).last().click()
  await expect(page.getByTestId('secure-why')).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('Turn on asks for the production certificate, shows the address as text and a QR code, and the device can reach it', async ({ page }) => {
  const f = await fakeApi(page)
  await open(page)
  await page.getByTestId('secure-on').click()
  await expect(page.getByTestId('secure-page')).toHaveAttribute('data-state', 'issued')
  expect(f.puts[0]).toEqual({ enabled: true, production: true })
  const address = `https://${NAME}:${PORT}`
  await expect(page.getByRole('textbox', { name: 'Secure address' })).toHaveValue(address)
  // a night theme keeps the bright square behind a button
  if (await page.getByTestId('secure-show-qr').count()) await page.getByTestId('secure-show-qr').click()
  await expect(page.getByTestId('secure-qr')).toBeVisible()
  await expect(page.getByTestId('secure-open')).toHaveAttribute('href', address)
  await expect(page.getByTestId('secure-reach')).toHaveAttribute('data-reach', 'ok')
  await expect(page.getByTestId('secure-renewal')).toContainText('valid until March 20, 2027')
  expect(f.hellos).toBeGreaterThan(0)
  // no key or token anywhere on the page
  await expect(page.getByTestId('secure-page')).not.toContainText(/token|private key:/i)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('a fresh box shows staging unticked, and ticking it before Turn on gets a staging certificate, not a production one', async ({ page }) => {
  const f = await fakeApi(page)
  await open(page)
  await page.getByTestId('secure-page').getByText('Advanced', { exact: true }).click()
  // the server's default is staging, but Turn on asks for production: the box shows what Turn on will do
  await expect(page.getByTestId('secure-staging')).not.toBeChecked()
  await page.getByTestId('secure-staging').click()
  await expect(page.getByTestId('secure-staging')).toBeChecked()
  expect(f.puts).toEqual([])
  await page.getByTestId('secure-on').click()
  await expect(page.getByTestId('secure-page')).toHaveAttribute('data-state', 'issued')
  expect(f.puts[0]).toEqual({ enabled: true, production: false })
  await expect(page.getByTestId('secure-staging-note')).toBeVisible()
  await expect(page.getByTestId('secure-staging')).toBeChecked()
})

test('an address that this device cannot reach says what to do and can be checked again', async ({ page }) => {
  const f = await fakeApi(page, { enabled: true, production: true, state: 'issued', name: NAME, port: PORT, expires: '2027-03-20T10:00:00Z', renew: 30, reachable: false })
  await open(page)
  await expect(page.getByTestId('secure-reach')).toHaveAttribute('data-reach', 'no')
  await expect(page.getByTestId('secure-reach')).toContainText('rebinding')
  f.reachable = true
  await page.getByTestId('secure-recheck').click()
  await expect(page.getByTestId('secure-reach')).toHaveAttribute('data-reach', 'ok')
})

test('an error shows its message and Try again now; staging sits under Advanced with the warning', async ({ page }) => {
  const f = await fakeApi(page, { enabled: true, production: false, state: 'error', name: NAME, last_error: { key: 'error.secure_address.relay_unreachable', text: 'the Secure address service cannot be reached' } })
  await open(page)
  await expect(page.getByTestId('secure-last-error')).toHaveAttribute('data-key', 'error.secure_address.relay_unreachable')
  await expect(page.getByTestId('secure-last-error')).not.toBeEmpty()
  await expect(page.getByTestId('secure-staging-note')).toContainText('Browsers do not trust them')
  await page.getByTestId('secure-issue').click()
  expect(f.issues).toBe(1)
  // the staging switch is behind the Advanced fold, with its warning
  await expect(page.getByTestId('secure-staging')).toBeHidden()
  await page.getByTestId('secure-page').getByText('Advanced', { exact: true }).click()
  await expect(page.getByTestId('secure-staging')).toBeChecked()
  await expect(page.getByTestId('secure-page')).toContainText('Browsers do not trust test certificates')
  await page.getByTestId('secure-staging').click()
  await expect.poll(() => f.puts.at(-1)).toEqual({ production: true })
})

test('Forget asks first, then removes the address', async ({ page }) => {
  const f = await fakeApi(page, { enabled: true, production: true, state: 'issued', name: NAME, port: PORT, expires: '2027-03-20T10:00:00Z', renew: 30 })
  await open(page)
  await page.getByTestId('secure-forget').click()
  await expect(page.getByTestId('secure-forget-ask')).toContainText('DNS records')
  await page.getByRole('button', { name: 'Cancel' }).click()
  expect(f.forgets).toBe(0)
  await page.getByTestId('secure-forget').click()
  await page.getByTestId('secure-forget-yes').click()
  await expect.poll(() => f.forgets).toBe(1)
  await expect(page.getByTestId('secure-page')).toHaveAttribute('data-state', 'off')
  await expect(page.getByTestId('secure-address')).toHaveCount(0)
})

test.describe('when the weekly certificate limit is reached', () => {
  const limited = { enabled: true, production: true, state: 'rate_limited', name: NAME, last_error: { key: 'error.secure_address.acme_rate_limited', text: 'the certificate authority says too many certificates were asked for; the box tries again later' } }
  test('a plain message with the time and the choices, and Try again now is greyed with its reason until then', async ({ page }) => {
    const f = await fakeApi(page, { ...limited, retry_at: new Date(Date.now() + 3 * 86_400_000).toISOString() })
    await open(page)
    await expect(page.getByTestId('secure-page')).toHaveAttribute('data-state', 'rate_limited')
    const box = page.getByTestId('secure-rate-limited')
    await expect(box).toContainText('Your address will be set up automatically when the limit resets (about')
    await expect(box).toContainText('keep using the computer at its normal address')
    await expect(box).toContainText('Tailscale secure link')
    await expect(box).toContainText('computer or an Android device')
    await expect(page.getByTestId('secure-state-text')).toHaveText('Our certificate limit for this week has been reached.')
    await expect(page.getByTestId('secure-last-error')).toHaveCount(0)
    await expect(page.getByTestId('secure-issue')).toBeDisabled()
    await expect(page.getByTestId('secure-try-wait')).toContainText('The limit has not reset yet')
    expect(f.issues).toBe(0)
  })
  test('once the time has passed the button works', async ({ page }) => {
    const f = await fakeApi(page, { ...limited, retry_at: new Date(Date.now() - 60_000).toISOString() })
    await open(page)
    await expect(page.getByTestId('secure-issue')).toBeEnabled()
    await page.getByTestId('secure-issue').click()
    await expect.poll(() => f.issues).toBe(1)
  })
  test.describe('on an iPhone', () => {
    test.use({ userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1' })
    test('another browser is not offered: the choices are waiting, Tailscale or another device', async ({ page }) => {
      await fakeApi(page, { ...limited, retry_at: new Date(Date.now() + 86_400_000).toISOString() }, false)
      await open(page)
      const dev = page.getByTestId('secure-rate-limited-device')
      await expect(dev).toContainText('every browser uses Safari')
      await expect(dev).toContainText('open the computer from another device')
      await expect(page.getByTestId('secure-rate-limited')).not.toContainText(/Chrome/i)
    })
  })
})

test('the gear never gets a dot for the Secure address', async ({ page }) => {
  await fakeApi(page, { enabled: true, production: false, state: 'error', name: NAME })
  await page.goto('/')
  await expect(page.getByTestId('settings-gear')).toBeVisible()
  await expect(page.getByTestId('settings-gear').locator('.dot, [data-dot]')).toHaveCount(0)
})

test.describe('on an iPhone', () => {
  test.use({ userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1' })
  test('the status bar offers the secure address, and its button opens the section', async ({ page }) => {
    await fakeApi(page, {}, false)
    await page.goto('/')
    const bar = page.locator('.sbar-btn')
    await expect(bar).toBeVisible()
    await bar.click()
    await expect(page.getByText('Safari runs this page about 20 times slower over plain http').first()).toBeVisible()
  })
})
