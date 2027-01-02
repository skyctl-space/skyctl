import { expect, test, Locator, Page } from '@playwright/test'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { openSettings, skipOnDesktopApp } from './reset'
import { glovesFor } from './gloves'

/**
 * Settings > Remote access (ADR 0069, setup track slice 3, P6.S3.4) against the real server with a STAND-IN `tailscale`
 * (web/e2e/fixtures/fake-tailscale/, first on the server's PATH, see playwright.config.ts). The test switches what the fake says by writing files in the
 * folder `.e2e-remote-<phone|desktop>/ts` (status.json, serve.json, login.txt, install.hold, install.fail). Nothing here touches a network or a real Tailscale.
 *
 * The server is one of its own (a password cannot be taken off again), so the tests run in order, each from where the one before ended; no retry (a retry
 * would start again from the first test on a server that already has a password). REMOTE_SHOTS=<dir> saves a screenshot of each state.
 */
test.describe.configure({ mode: 'serial', retries: 0 })
// remote access (Tailscale) is the Linux box's: a Mac or Windows app refuses it, and the specs that follow a failure in a serial file never run
test.beforeEach(async ({ page }) => { await skipOnDesktopApp(page, 'Remote access') })

/** A name that is not this computer's own, so the page on it is a plain `http://` page like the box on a home network (127.0.0.1 counts as secure). */
const PLAIN_HOST = 'plain.skyctl.test'
test.use({ launchOptions: { args: [`--host-resolver-rules=MAP ${PLAIN_HOST} 127.0.0.1`] } })

const PASSWORD = 'correct horse battery'
const OWNER = 'owner@example.test'
const NAME = 'box.example.ts.net'
const LINK = 'https://login.example.test/a/0123456789ab'
const dir = (project: string) => path.resolve(`.e2e-${project}`, 'ts')
const fake = (project: string) => ({
  dir: dir(project),
  put: (file: string, text: string) => writeFileSync(path.join(dir(project), file), text),
  rm: (file: string) => rmSync(path.join(dir(project), file), { force: true }),
  has: (file: string) => existsSync(path.join(dir(project), file)),
  calls: () => (existsSync(path.join(dir(project), 'calls.log')) ? readFileSync(path.join(dir(project), 'calls.log'), 'utf8') : ''),
})

/** What `tailscale status --json` prints for a box in a state. */
const statusJson = (o: { state: string; https?: boolean; expiry?: string; named?: boolean }) => JSON.stringify({
  BackendState: o.state,
  AuthURL: '',
  TailscaleIPs: o.named === false ? [] : ['100.64.0.5', 'fd7a:115c:a1e0::5'],
  CertDomains: o.https ? [NAME] : [],
  Self: o.named === false ? {} : { DNSName: `${NAME}.`, UserID: 1, KeyExpiry: o.expiry ?? '0001-01-01T00:00:00Z' },
  User: { '1': { LoginName: OWNER } },
})
const serveJson = (funnel: boolean) => JSON.stringify({ Web: { [`${NAME}:443`]: { Handlers: { '/': { Proxy: 'http://127.0.0.1:8081' } } } }, ...(funnel ? { AllowFunnel: { [`${NAME}:443`]: true } } : {}) })

/** A fresh browser context has no session: sign in as the Admin the way the sign-in sheet does, then open the page. */
async function adminPage(page: Page) {
  const r = await page.request.post('/api/auth/login', { data: { password: PASSWORD, remember: true, label: 'e2e' } })
  expect(r.ok()).toBeTruthy()
  await page.goto('/')
  await expect(page.getByTestId('settings-gear')).toBeVisible()
}
const remotePage = (page: Page) => page.getByTestId('remote-page')
async function openRemote(page: Page, state: string) {
  await openSettings(page, 'remote')
  await expect(remotePage(page)).toHaveAttribute('data-state', state, { timeout: 15_000 })
  return remotePage(page)
}
/** A call of the page's own, from the browser (it carries the Origin header the box asks of a signed-in session). */
const call = (page: Page, method: string, url: string, body?: unknown) => page.evaluate(async ([m, u, b]) => {
  const r = await fetch(`/api${u as string}`, { method: m as string, headers: { 'content-type': 'application/json' }, body: b ? JSON.stringify(b) : undefined })
  return { status: r.status, text: await r.text() }
}, [method, url, body] as const)
async function shot(page: Page, name: string) {
  const out = process.env.REMOTE_SHOTS
  if (!out) return
  mkdirSync(out, { recursive: true })
  // REMOTE_TALL=<px>: a tall window, so the whole page is in the picture
  const size = page.viewportSize()
  if (process.env.REMOTE_TALL && size) await page.setViewportSize({ width: size.width, height: Number(process.env.REMOTE_TALL) })
  await page.screenshot({ path: path.join(out, `${test.info().project.name.replace('remote-', '')}-${name}.png`) })
  if (process.env.REMOTE_TALL && size) await page.setViewportSize(size)
}
/** The Details disclosure (the tailnet facts, Turn off, Sign out): opened, and the box inside it. */
async function openDetails(pg: Locator) {
  const d = pg.getByTestId('remote-details-section').locator('details')
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
  return pg.getByTestId('remote-details')
}
/** The QR code of a block: the night themes keep it behind a button. */
async function seeQr(page: Page, id: string) {
  const show = page.getByTestId(`${id}-show-qr`)
  if (await show.count()) await show.click()
  await expect(page.getByTestId(`${id}-qr`).getByTestId('qr-code')).toBeVisible()
}

test.beforeAll(() => {
  // the fake starts with no Tailscale on the box: no binary in ts/bin (the install puts it there), and a status for the day it is there
  const f = fake(test.info().project.name)
  f.put('calls.log', '')
  f.put('status.json', statusJson({ state: 'NeedsLogin', named: false }))
  f.put('login.txt', `\nTo authenticate, visit:\n\n\t${LINK}\n`)
})

test('a box with no password says so, and the button goes to Security', async ({ page }) => {
  await page.goto('/')
  const pg = await openRemote(page, 'needs-password')
  await expect(pg).toContainText('Set a password first.')
  await expect(pg.getByTestId('remote-install')).toHaveCount(0)
  await shot(page, '1-needs-password')
  await pg.getByTestId('remote-open-security').click()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'security')
  // the password is set here, for the rest of the tests (the one who sets it holds a session)
  const r = await page.request.put('/api/auth/password', { data: { new: PASSWORD } })
  expect(r.ok()).toBeTruthy()
})

test('not installed: what Install does and the commands it runs; greyed with its reason during a recording', async ({ page }) => {
  await adminPage(page)
  const pg = await openRemote(page, 'not-installed')
  await expect(pg.getByTestId('remote-install')).toContainText('adds Tailscale\'s own signed package source')
  await pg.getByText('The commands it runs').click()
  await expect(pg.getByText('curl -fsSL https://tailscale.com/install.sh | sh')).toBeVisible()
  await expect(pg.getByText('sudo tailscale up --operator=skyctl')).toBeVisible()
  await expect(pg.getByTestId('remote-install-button')).toBeEnabled()
  await shot(page, '2-not-installed')
  // a recording runs: the box refuses Install, the page greys it and says why
  expect((await call(page, 'POST', '/camera/open', { driver: 'simulator', id: 'sim0' })).status).toBe(200)
  try {
    await expect.poll(async () => (await call(page, 'POST', '/capture/sequence', { name: 'remote', frames: 400, format: 'ser' })).text, { timeout: 15_000 }).toContain('buffer_frames')
    const install = pg.getByTestId('remote-install-button')
    await expect(install).toBeDisabled()
    await expect(pg).toContainText('Off while a recording runs')
    await shot(page, '3-recording-greyed')
  } finally {
    await call(page, 'POST', '/capture/stop', {})
  }
  await expect.poll(async () => JSON.parse((await call(page, 'GET', '/status')).text).capture.state, { timeout: 30_000 }).toBe('idle')
  await expect(pg.getByTestId('remote-install-button')).toBeEnabled()
})

test('an install that fails shows the message and the commands to copy', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('install.fail', '')
  try {
    await adminPage(page)
    const pg = await openRemote(page, 'not-installed')
    await pg.getByTestId('remote-install-button').click()
    const failed = pg.getByTestId('remote-install-failed')
    await expect(failed).toContainText('no internet', { timeout: 20_000 })
    await expect(failed.getByLabel('Command 1')).toHaveValue('curl -fsSL https://tailscale.com/install.sh | sh')
    await expect(failed.getByLabel('Command 2')).toHaveValue('sudo tailscale up --operator=skyctl')
    await shot(page, '4-install-failed')
  } finally {
    f.rm('install.fail')
  }
})

test('an install shows its progress while it runs, and the page follows it to the sign-in step', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('install.hold', '')
  try {
    await adminPage(page)
    const pg = await openRemote(page, 'not-installed')
    await pg.getByTestId('remote-install-button').click()
    const progress = pg.getByTestId('remote-installing')
    await expect(progress).toBeVisible()
    await expect(progress).toContainText('up to 15 minutes')
    await expect(progress).toContainText(/Running for \d+:\d\d/)
    await expect(pg.getByTestId('remote-install-button')).toHaveCount(0)
    await shot(page, '5-installing')
  } finally {
    f.rm('install.hold')
  }
  await expect(remotePage(page)).toHaveAttribute('data-state', 'signed-out', { timeout: 30_000 })
  expect(f.calls()).toContain('systemctl start skyctl-remote@tailscale-install.service')
  expect(f.calls()).toContain('systemctl start skyctl-remote@tailscale-operator.service')
})

test('signed out: Sign in gives the link and a QR code, and the page notices when it is done', async ({ page }, info) => {
  const f = fake(info.project.name)
  await adminPage(page)
  const pg = await openRemote(page, 'signed-out')
  await shot(page, '6-signed-out')
  await pg.getByTestId('remote-login-button').click()
  await expect(pg.getByTestId('remote-login-url')).toHaveAttribute('href', LINK)
  await seeQr(page, 'remote-login')
  await shot(page, '7-sign-in-link')
  // the person approves the box in their Tailscale account: the box is on the tailnet, HTTPS certificates are still off
  f.put('status.json', statusJson({ state: 'Running', https: false }))
  await expect(remotePage(page)).toHaveAttribute('data-state', 'https-off', { timeout: 20_000 })
  await expect(pg.getByTestId('remote-login-link')).toHaveCount(0)
  // the first sign-in was the helper's (the operator permission is set in the same command), never a `tailscale login` run by the app
  expect(f.calls()).toContain('systemctl start --no-block skyctl-remote@tailscale-signin.service')
  expect(f.calls()).not.toContain('tailscale login')
  // a node that is not signed out is never signed in again (it would be signed out): refused, in plain words, and nothing was run
  const before = f.calls()
  f.put('status.json', statusJson({ state: 'Stopped', https: true }))
  const refused = await call(page, 'POST', '/remote/tailscale/login')
  expect(refused.status).toBe(409)
  expect(refused.text).toContain('signing in is only possible while this computer is signed out')
  expect(f.calls().slice(before.length)).not.toMatch(/systemctl start|tailscale (login|up)/)
  f.put('status.json', statusJson({ state: 'Running', https: false }))
})

test('connected, HTTPS off: the DNS page, the public name and a neutral name; the key expiry is said', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: false, expiry: '2027-06-30T12:00:00Z' }))
  await adminPage(page)
  const pg = await openRemote(page, 'https-off')
  const facts = await openDetails(pg)
  await expect(facts.getByTestId('remote-name')).toHaveText(NAME)
  await expect(facts.getByTestId('remote-ips')).toContainText('100.64.0.5')
  // months ahead: a calm note in Details with a link to the admin console, not a red warning
  await expect(facts.getByTestId('remote-key-expiry')).toContainText('disable key expiry for the computer in the Tailscale admin console')
  await expect(facts.getByTestId('remote-key-expiry')).not.toHaveClass(/field-err/)
  await expect(pg.getByTestId('remote-connected').getByTestId('remote-key-expiry')).toHaveCount(0)
  await expect(pg).not.toContainText('tailnet')
  const off = pg.getByTestId('remote-https-off')
  await expect(off).toContainText('Turn on HTTPS certificates on the DNS page of your Tailscale account')
  await expect(off).toContainText('public certificate logs')
  // the exact name that will be published, and that the Name field is only a label
  await expect(off.getByTestId('remote-https-published')).toContainText(NAME)
  await expect(off.getByTestId('remote-https-label')).toContainText('only a label')
  await expect(pg.getByTestId('remote-serve')).toHaveCount(0)
  await expect(off.getByTestId('remote-https-consent')).toHaveAttribute('href', /login\.tailscale\.com\/admin\/dns/)
  await shot(page, '8-https-off')
  // the same box with its HTTPS certificates on and a key that does not expire
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  await off.getByRole('button', { name: 'Check again' }).click()
  await expect(remotePage(page)).toHaveAttribute('data-state', 'connected', { timeout: 15_000 })
  await expect(pg.getByTestId('remote-key-expiry')).toHaveCount(0)
  await expect(pg).toContainText('The computer\'s key does not expire.')
  await shot(page, '9-connected')
})

test('connected, HTTPS off, the host name cannot be renamed here: the other ways are listed instead of the Settings button', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: false }))
  await adminPage(page)
  // the box says the rename is not offered (a chosen host name); the stand-in server's own answer is overridden
  await page.route('**/api/remote', async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    await route.fulfill({ response: r, json: { ...body, host_rename: false } })
  })
  const pg = await openRemote(page, 'https-off')
  const off = pg.getByTestId('remote-https-off')
  await expect(off.getByTestId('remote-https-cannot-rename')).toContainText('cannot rename this computer')
  await expect(off).toContainText('Edit machine name')
  await expect(off).toContainText('hostnamectl')
  await expect(off.getByTestId('remote-https-published')).toContainText(NAME)
  await expect(off.getByRole('button', { name: 'Change the network name' })).toHaveCount(0)
  await expect(off.getByTestId('remote-https-console')).toHaveAttribute('href', /login\.tailscale\.com\/admin\/machines/)
  // the box says it can rename: the old advice and its button
  await page.unroute('**/api/remote')
  await page.route('**/api/remote', async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    await route.fulfill({ response: r, json: { ...body, host_rename: true } })
  })
  await off.getByRole('button', { name: 'Check again' }).click()
  await expect(off.getByRole('button', { name: 'Change the network name' })).toBeVisible()
  await expect(off.getByTestId('remote-https-cannot-rename')).toHaveCount(0)
  await page.unroute('**/api/remote')
  f.put('status.json', statusJson({ state: 'Running', https: true }))
})

test('Turn on remote access serves the address with its QR code; Turn off undoes it; a funnel is a warning', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  f.rm('serve.json')
  await adminPage(page)
  const pg = await openRemote(page, 'connected')
  await pg.getByTestId('remote-serve').click()
  const on = pg.getByTestId('remote-serving')
  await expect(on).toBeVisible({ timeout: 15_000 })
  await expect(remotePage(page)).toHaveAttribute('data-state', 'serving')
  await expect(on.getByLabel('Remote address')).toHaveValue(`https://${NAME}`)
  await seeQr(page, 'remote-serving')
  // a page on plain http (127.0.0.1 here) is offered the secure address as a big link, and says why
  await expect(on.getByTestId('remote-open-secure')).toHaveAttribute('href', `https://${NAME}`)
  await expect(on.getByTestId('remote-secure-why')).toContainText('Safari is much faster on a secure address')
  await expect(on.getByTestId('remote-on-secure')).toHaveCount(0)
  expect(f.calls()).toContain('serve --bg --https=443 http://127.0.0.1:8081')
  await shot(page, '10-serving')
  // somebody turned a funnel on by hand: the page says the box is open to the whole internet
  f.put('serve.json', serveJson(true))
  await page.goto('/')
  const again = await openRemote(page, 'serving')
  await expect(again.getByTestId('remote-funnel')).toContainText('open to the whole internet')
  await shot(page, '11-funnel')
  f.put('serve.json', serveJson(false))
  await page.goto('/')
  const quiet = await openRemote(page, 'serving')
  await expect(quiet.getByTestId('remote-funnel')).toHaveCount(0)
  await (await openDetails(quiet)).getByTestId('remote-unserve').click()
  await expect(remotePage(page)).toHaveAttribute('data-state', 'connected', { timeout: 15_000 })
  expect(f.calls()).toContain('serve --https=443 off')
})

test('on a plain http page the link and an invitation are copied, and the page says that nothing is sent', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  const origin = new URL(info.project.use.baseURL!)
  origin.hostname = PLAIN_HOST
  await page.goto(origin.href)
  expect(await page.evaluate(() => [window.isSecureContext, !!navigator.clipboard, typeof navigator.share])).toEqual([false, false, 'undefined'])
  expect((await call(page, 'POST', '/auth/login', { password: PASSWORD, remember: true, label: 'plain' })).status).toBe(200)
  await page.goto(origin.href)
  const pg = await openRemote(page, 'connected')
  await pg.getByTestId('remote-serve').click()
  const on = pg.getByTestId('remote-serving')
  await expect(on).toBeVisible({ timeout: 15_000 })
  await expect(on.getByRole('button', { name: 'Share' })).toHaveCount(0)
  // the gentle hint: once per session, gone when dismissed
  const hint = pg.getByTestId('remote-secure-hint')
  await expect(hint.getByTestId('remote-hint-open')).toHaveAttribute('href', `https://${NAME}`)
  await hint.getByTestId('remote-hint-dismiss').click()
  await expect(hint).toHaveCount(0)
  await page.reload()
  await openRemote(page, 'serving')
  await expect(pg.getByTestId('remote-secure-hint')).toHaveCount(0)
  const invite = pg.getByTestId('remote-share')
  await expect(invite.getByTestId('remote-nothing-sent')).toContainText('SkyCtl sends no email or message')
  // what reached the clipboard is read back by pasting it
  const pasted = async () => {
    await page.evaluate(() => {
      const box = document.createElement('textarea')
      box.id = 'paste-here'
      document.querySelector('[data-testid="remote-page"]')!.appendChild(box)
    })
    const box = page.locator('#paste-here')
    await box.press('ControlOrMeta+v')
    const text = await box.inputValue()
    await box.evaluate((e) => e.remove())
    return text
  }
  await on.getByRole('button', { name: 'Copy link' }).click()
  await expect(on.getByRole('button', { name: 'Copied' })).toBeVisible()
  expect(await pasted()).toBe(`https://${NAME}`)
  await invite.getByRole('button', { name: 'Copy invitation' }).click()
  await expect(invite.getByRole('button', { name: 'Invitation copied' })).toBeVisible()
  const message = await pasted()
  expect(message).toContain(`Open https://${NAME}`)
  expect(message).not.toContain(PASSWORD)
  await shot(page, '10b-plain-http')
  // a browser that refuses: the text is selected and the page says so
  await page.evaluate(() => { document.execCommand = () => false })
  await on.getByRole('button', { name: 'Copied' }).click()
  await expect(on).toContainText('The text is selected: copy it by hand.')
  expect(await on.getByLabel('Remote address').evaluate((e: HTMLInputElement) => e.value.slice(e.selectionStart!, e.selectionEnd!))).toBe(`https://${NAME}`)
  await invite.getByRole('button', { name: 'Invitation copied' }).click()
  await expect(invite.getByLabel('Invitation message')).toHaveValue(message)
  await (await openDetails(pg)).getByTestId('remote-unserve').click()
  await expect(remotePage(page)).toHaveAttribute('data-state', 'connected', { timeout: 15_000 })
})

test('the logins: the one that signed the box in is offered as Admin; two roles; saved on the box; sharing with a friend is explained', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  await adminPage(page)
  const pg = await openRemote(page, 'connected')
  const logins = pg.getByTestId('remote-identities')
  await expect(logins.getByTestId('remote-logins-none')).toBeVisible()
  // nothing is staged, so there is no Save button: every change is written at once
  await expect(logins.getByTestId('remote-logins-save')).toHaveCount(0)
  await logins.getByTestId('remote-offer-owner').click()
  await expect(logins.getByTestId('remote-logins-saved')).toBeVisible()
  await expect(logins.getByTestId('remote-login-row')).toHaveCount(1)
  await expect(logins.getByLabel(`Role of ${OWNER}`)).toHaveValue('admin')
  await expect(logins.getByTestId('remote-offer-owner')).toHaveCount(0)
  // only the two roles that exist
  await expect(logins.getByLabel(`Role of ${OWNER}`).locator('option')).toHaveText(['Device', 'Admin'])
  // not a login: not added, and the reason is written
  await logins.getByLabel('Tailscale login').fill('not a login')
  await expect(logins.getByTestId('remote-login-add')).toBeDisabled()
  await expect(logins).toContainText('Write a login like name@example.com')
  await logins.getByLabel('Tailscale login').fill('friend@example.test')
  await logins.getByTestId('remote-login-add').click()
  await expect(logins.getByTestId('remote-login-row')).toHaveCount(2)
  await expect(logins.getByTestId('remote-logins-saved')).toBeVisible()
  const saved = JSON.parse((await call(page, 'GET', '/remote')).text) as { identities: Record<string, string> }
  expect(saved.identities).toEqual({ [OWNER]: 'admin', 'friend@example.test': 'device' })
  await shot(page, '12-logins')
  // sharing the machine with a friend, in plain words, with Tailscale's own documentation
  const share = pg.getByTestId('remote-share')
  await expect(share).toContainText('Invite a friend')
  await expect(share).toContainText('Share the machine')
  await expect(share).toContainText('Send your friend that link')
  await expect(share).toContainText('Settings, Security, Add a device')
  await expect(share).toContainText('SkyCtl sends no email or message')
  await expect(share.getByTestId('remote-share-link')).toHaveAttribute('href', 'https://login.tailscale.com/admin/machines')
  // not served yet: the invitation needs the address
  await expect(share).toContainText('Turn on remote access first')
  await expect(share.getByRole('button', { name: 'Copy invitation' })).toHaveCount(0)
  // the Admin role for somebody else is warned about; the list says nothing is sent
  await expect(logins).toContainText('SkyCtl sends no email or message')
  await logins.locator('#rem-role-in').selectOption('admin')
  await expect(logins).toContainText('Admin lets this person change the password')
  await logins.locator('#rem-role-in').selectOption('device')
  await share.scrollIntoViewIfNeeded()
  await shot(page, '13-sharing')
  // and removed again
  await logins.getByTestId('remote-login-row').filter({ hasText: 'friend@example.test' }).getByRole('button', { name: 'Remove' }).click()
  await expect.poll(async () => Object.keys((JSON.parse((await call(page, 'GET', '/remote')).text) as { identities: object }).identities)).toEqual([OWNER])
})

test('the one-click offer of the login that signed the box in is kept on the box: it is still listed after a reload', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  await adminPage(page)
  let pg = await openRemote(page, 'connected')
  // start from an empty table whatever an earlier test left
  expect((await call(page, 'PUT', '/remote/identities', { identities: {} })).status).toBe(200)
  await page.reload()
  pg = await openRemote(page, 'connected')
  await pg.getByTestId('remote-identities').getByTestId('remote-offer-owner').click()
  // the box holds it at once, without a second button
  await expect.poll(async () => (JSON.parse((await call(page, 'GET', '/remote')).text) as { identities: object }).identities).toEqual({ [OWNER]: 'admin' })
  await page.reload()
  pg = await openRemote(page, 'connected')
  const rows = pg.getByTestId('remote-identities').getByTestId('remote-login-row')
  await expect(rows).toHaveCount(1)
  await expect(rows.first()).toContainText(OWNER)
  await expect(pg.getByTestId('remote-identities').getByTestId('remote-logins-none')).toHaveCount(0)
})

test('a login added through the form, a role change and a removal are written at once; a refused write shows its error and keeps the row', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  await adminPage(page)
  await openRemote(page, 'connected')
  expect((await call(page, 'PUT', '/remote/identities', { identities: {} })).status).toBe(200)
  await page.reload()
  let pg = await openRemote(page, 'connected')
  const logins = pg.getByTestId('remote-identities')
  const held = async () => (JSON.parse((await call(page, 'GET', '/remote')).text) as { identities: Record<string, string> }).identities
  await logins.getByLabel('Tailscale login').fill('alice@example.test')
  await logins.getByTestId('remote-login-add').click()
  await expect(logins.getByTestId('remote-logins-saved')).toBeVisible()
  await expect.poll(held).toEqual({ 'alice@example.test': 'device' })
  await page.reload()
  pg = await openRemote(page, 'connected')
  const rows = pg.getByTestId('remote-identities').getByTestId('remote-login-row')
  await expect(rows).toHaveCount(1)
  await expect(rows.first()).toContainText('alice@example.test')
  // a role change is written at once
  await pg.getByLabel('Role of alice@example.test').selectOption('admin')
  await expect.poll(held).toEqual({ 'alice@example.test': 'admin' })
  // a refused write: the error is written under the section and the row stays on the page, with a way to try again
  await page.route('**/api/remote/identities', (route) => route.fulfill({ status: 403, contentType: 'application/json', body: JSON.stringify({ error: 'Only an Admin can change this.' }) }))
  await logins.getByLabel('Tailscale login').fill('bob@example.test')
  await logins.getByTestId('remote-login-add').click()
  await expect(pg.getByTestId('remote-identities')).toContainText('Only an Admin can change this.')
  await expect(rows).toHaveCount(2)
  await expect(pg.getByTestId('remote-logins-save')).toBeVisible()
  expect(await held()).toEqual({ 'alice@example.test': 'admin' })
  // the box takes it again: the retry writes it
  await page.unroute('**/api/remote/identities')
  await pg.getByTestId('remote-logins-save').click()
  await expect.poll(held).toEqual({ 'alice@example.test': 'admin', 'bob@example.test': 'device' })
  await expect(pg.getByTestId('remote-logins-save')).toHaveCount(0)
  // and a removal is written at once
  await rows.filter({ hasText: 'bob@example.test' }).getByRole('button', { name: 'Remove' }).click()
  await expect.poll(held).toEqual({ 'alice@example.test': 'admin' })
})

test('a key that ends within two weeks is a red warning on top of the page, with a link to the admin console', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true, expiry: new Date(Date.now() + 5 * 86_400_000).toISOString() }))
  await adminPage(page)
  const pg = await openRemote(page, 'connected')
  const warn = pg.getByTestId('remote-connected').getByTestId('remote-key-expiry')
  await expect(warn).toHaveClass(/field-err/)
  await expect(warn).toContainText('expires on')
  await expect(warn.getByRole('link', { name: 'Open the Tailscale admin console' })).toHaveAttribute('href', 'https://login.tailscale.com/admin/machines')
  await shot(page, '9b-key-soon')
  f.put('status.json', statusJson({ state: 'Running', https: true }))
})

test('Sign out of Tailscale asks first, and leaves the box signed out', async ({ page }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  await adminPage(page)
  const pg = await openRemote(page, 'connected')
  await (await openDetails(pg)).getByTestId('remote-logout').click()
  await expect(pg.getByTestId('remote-logout-confirm')).toContainText('The computer leaves your Tailscale network')
  await pg.getByTestId('remote-logout-confirm').getByRole('button', { name: 'Cancel' }).click()
  await expect(pg.getByTestId('remote-logout-confirm')).toHaveCount(0)
  await pg.getByTestId('remote-logout').click()
  await pg.getByTestId('remote-logout-confirm').getByRole('button', { name: 'Sign out of Tailscale' }).click()
  await expect(remotePage(page)).toHaveAttribute('data-state', 'signed-out', { timeout: 15_000 })
})

test('the list of settings says where remote access stands', async ({ page }) => {
  await adminPage(page)
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-row-remote')).toContainText('Remote access')
  await expect(page.getByTestId('settings-row-remote')).toContainText('Not signed in to Tailscale')
})

test('a paired device (not the Admin) sees why the page is closed to it, in plain words, and the box refuses its calls', async ({ page, browser }, info) => {
  const f = fake(info.project.name)
  f.put('status.json', statusJson({ state: 'Running', https: true }))
  await adminPage(page)
  const made = JSON.parse((await call(page, 'POST', '/auth/pairing', { label: 'Phone' })).text) as { code: string }
  const other = await browser.newContext({ baseURL: info.project.use.baseURL, viewport: page.viewportSize() ?? undefined, storageState: glovesFor(info.project.use.baseURL) })
  const second = await other.newPage()
  await second.goto('/')
  const paired = await call(second, 'POST', '/auth/pair', { code: made.code, label: 'Second phone' })
  expect(paired.status).toBe(200)
  await second.goto('/')
  await expect(second.getByTestId('settings-gear')).toBeVisible()
  // the page is listed (the route exists) and says who it is for
  await second.getByTestId('settings-gear').click()
  await expect(second.getByTestId('settings-row-remote')).toBeVisible({ timeout: 15_000 })
  await second.getByTestId('settings-row-remote').click()
  const pg = remotePage(second)
  await expect(pg).toHaveAttribute('data-state', 'admin-only')
  await expect(pg.getByTestId('remote-admin-only')).toContainText('This page is for the Admin')
  // nothing of the Admin's page is drawn, and nothing sticks out sideways
  await expect(second.getByTestId('remote-install-button')).toHaveCount(0)
  await expect(second.getByTestId('remote-serve')).toHaveCount(0)
  expect(await pg.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0)
  await shot(second, 'device-admin-only')
  // the box refuses what the page does not offer
  expect((await call(second, 'GET', '/remote')).status).toBe(403)
  expect((await call(second, 'POST', '/remote/tailscale/serve')).status).toBe(403)
  expect((await call(second, 'PUT', '/remote/identities', { identities: {} })).status).toBe(403)
  await other.close()
})
