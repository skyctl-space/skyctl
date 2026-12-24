import { expect, Page, request, test } from '@playwright/test'
import { overflowing } from './overflow'

// The fleet (ADR 0093): two servers, both started with SKYCTL_FLEET=1. The page is served by box A (no password); box B has a password and is
// added with its 6-digit code. Only two fresh servers can run this: B keeps its password.
const port = Number(process.env.E2E_PORT ?? '18101')
const A = `http://127.0.0.1:${port + 8}`
const B = `http://127.0.0.1:${port + 9}`
const PW = 'correct horse battery'
const shot = async (page: Page, name: string) => { if (process.env.SKYCTL_SHOTS) { await page.setViewportSize({ width: 1180, height: 820 }); await page.screenshot({ path: `${process.env.SKYCTL_SHOTS}/${name}.png` }) } }

test.describe.configure({ mode: 'serial' })

/** Box B's owner: signs in (or sets the first password) and returns a call that makes a pairing code. */
async function ownerOfB() {
  const api = await request.newContext({ baseURL: B, extraHTTPHeaders: { origin: B } })
  const first = await api.put('/api/auth/password', { data: { new: PW } })
  if (!first.ok()) expect((await api.post('/api/auth/login', { data: { password: PW } })).ok()).toBeTruthy()
  return api
}

test.beforeAll(async () => {
  for (const base of [A, B]) {
    const api = await request.newContext({ baseURL: base, extraHTTPHeaders: { origin: base } })
    expect((await api.post('/api/debug/sim-box-setup', { data: { step: 'done', mode: 'deepsky' } })).ok()).toBeTruthy()
    await api.put('/api/box', { data: { name: base === A ? 'garden-pi' : 'dome-nuc' } })
    await api.dispose()
  }
})

/** Every request the page sends to box B, to show that nothing there is moved. */
function watchB(page: Page): string[] {
  const seen: string[] = []
  page.on('request', (r) => { if (r.url().startsWith(B) && r.method() !== 'OPTIONS') seen.push(`${r.method()} ${new URL(r.url()).pathname}${new URL(r.url()).search}`) })
  return seen
}

test('a second box is added with its code, watched, and a revoked key is said', async ({ page }) => {
  const violations: string[] = []
  page.on('console', (m) => { if (/Content Security Policy/i.test(m.text())) violations.push(m.text()) })
  const toB = watchB(page)
  const owner = await ownerOfB()
  // box B has a camera, so that its picture is fetched with the key
  expect((await owner.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })).ok()).toBeTruthy()

  await page.goto(`${A}/#fleet`)
  await expect(page.getByTestId('fleet-card')).toHaveCount(1)
  await page.getByTestId('fleet-add-open').click()
  const sheet = page.getByTestId('fleet-add')
  await sheet.getByLabel('Address').fill(B.replace('http://', ''))
  await sheet.getByRole('button', { name: 'Next' }).click()
  // the page reloads so that its policy names the box, and the sheet comes back at the code
  await expect(sheet.getByText('dome-nuc at')).toBeVisible()
  await expect(sheet.getByTestId('fleet-access')).toContainText('chosen on that box')
  const code = (await (await owner.post('/api/auth/pairing', { data: { label: 'all scopes' } })).json()).code as string
  await sheet.getByLabel('Code').fill(code)
  await sheet.getByRole('button', { name: 'Pair' }).click()
  await expect(sheet.getByText('dome-nuc is added.')).toBeVisible()
  await sheet.getByRole('button', { name: 'Close' }).click()

  await expect(page.getByTestId('fleet-card')).toHaveCount(2)
  const card = page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })
  await expect(card).toContainText('Idle')
  await expect(card.getByRole('img', { name: /Last picture/ })).toHaveAttribute('src', /^blob:/)
  await expect(card.getByRole('link', { name: /Open/ })).toHaveAttribute('href', `${B}/#/monitor&home=${encodeURIComponent(A)}`)
  // no control of the mount on a card
  await expect(page.getByTestId('fleet-screen').getByRole('button', { name: /Park|Pause|Stop|Abort/ })).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])

  // the switcher in the rig name
  await page.getByTestId('fleet-switcher').click()
  await expect(page.getByRole('link', { name: /dome-nuc/ }).first()).toBeVisible()
  await page.keyboard.press('Escape')

  // the key is kept in the page and never in an address
  const key = await page.evaluate(() => (JSON.parse(localStorage.getItem('skyctl.fleet')!) as { token: string }[])[0].token)
  expect(toB.join('\n')).not.toContain(key)
  expect(violations).toEqual([])

  // the key only watches: with it in hand, nothing moves on box B and its status is not read
  const direct = await request.newContext({ baseURL: B, extraHTTPHeaders: { authorization: `Bearer ${key}` } })
  expect((await direct.post('/api/mount/park', { data: {} })).status()).toBe(403)
  expect((await direct.get('/api/status')).status()).toBe(403)
  await direct.dispose()

  // the home box remembers the box, never its key: another browser shows it and only asks to pair
  const list = await (await page.request.get(`${A}/api/fleet/peers`)).text()
  expect(list).toContain('dome-nuc')
  expect(list).not.toContain(key)
  const other = await page.context().browser()!.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' })
  const second = await other.newPage()
  await second.goto(`${A}/#fleet`)
  await expect(second.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toContainText('Not paired')
  await second.getByRole('button', { name: 'Pair this browser' }).click()
  await expect(second.getByTestId('fleet-add').getByText('dome-nuc at')).toBeVisible()
  await other.close()

  // box B's own page has the way back
  const away = await page.context().newPage()
  expect((await away.request.post(`${B}/api/auth/login`, { headers: { origin: B }, data: { password: PW } })).ok()).toBeTruthy()
  await away.goto(`${B}/#/monitor&home=${encodeURIComponent(A)}`)
  await expect(away.getByTestId('fleet-home')).toHaveAttribute('href', `${A}/#fleet`)
  await away.close()

  // revoked on box B: said on the card, and nothing else happens
  const tokens = (await (await owner.get('/api/auth/tokens')).json()) as { id: string }[]
  for (const tk of tokens) await owner.delete(`/api/auth/tokens/${tk.id}`)
  await page.reload()
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toContainText('The key for this box has ended')

  // everything sent to B was a read or the pairing
  expect(toB.filter((r) => !/^(GET \/(api\/hello|api\/glance|snapshot\.jpg)|POST \/api\/auth\/pair$|DELETE \/api\/fleet\/key$)/.test(r))).toEqual([])
  await owner.dispose()
})

test('a phone has a Scopes tab, by need', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, locale: 'en-US' })
  const page = await context.newPage()
  await page.goto(A)
  await page.getByTestId('ds-nav-scopes').click()
  // the box added in the test above is on the home box's list: a browser with no key sees it and is offered to pair
  await expect(page.getByTestId('fleet-card')).toHaveCount(2)
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toContainText('Not paired')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await context.close()
})

test('the second box offers to join the other box’s hotspot, through the ordinary change with Keep', async ({ page }) => {
  await page.route('**/api/wifi/scan', (r) => r.fulfill({ json: { networks: [{ ssid: 'SkyCtl-garden-pi', signal: 80, security: 'WPA2', channel: 6, freq: '2437' }, { ssid: 'Home', signal: 70, security: 'WPA2', channel: 1, freq: '2412' }] } }))
  await page.goto(`${A}/#settings/wifi`)
  await page.getByTestId('wifi-join-box-start').click()
  const networks = page.getByTestId('wifi-networks')
  await expect(networks.getByRole('button')).toHaveCount(1)
  await networks.getByRole('button', { name: /SkyCtl-garden-pi/ }).click()
  await expect(page.getByTestId('wifi-ssid')).toHaveValue('SkyCtl-garden-pi')
  await expect(page.getByTestId('wifi-join-box-after')).toContainText('press Keep')
  await page.getByTestId('wifi-net-password').fill('made up password')
  await page.getByTestId('wifi-apply').click()
  await expect(page.getByTestId('wifi-review')).toContainText('SkyCtl-garden-pi')
})

// Manage (ADR 0093, mockups 11 to 14): box B's admin ticks "watch and run its nights", and box A's page plans and runs B's night.
test('with Manage, the other box’s night is run from this page, and nothing else of it', async ({ page }) => {
  // two boxes, two pages, a pairing, every screen and a night
  test.setTimeout(120_000)
  const owner = await ownerOfB()
  expect((await owner.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })).ok()).toBeTruthy()
  // a night to run on B: a made-up site where it is the middle of the night now (the test runs at any hour), the simulator mount and one object
  // of B's own, near the pole, with frames long enough that the run is still going when it is looked at
  const utcHours = (Date.now() / 3_600_000) % 24
  const longitude = ((((-utcHours * 15 + 180) % 360) + 360) % 360) - 180
  expect((await owner.put('/api/site', { data: { latitude: 45, longitude } })).ok()).toBeTruthy()
  expect((await owner.post('/api/mount/connect', { data: { driver: 'simulator' } })).ok()).toBeTruthy()
  const rev = (await (await owner.get('/api/sky/user-objects')).json()).rev
  const made = await owner.post('/api/sky/user-objects', { data: { name: 'Test Field', ra_deg: 40, dec_deg: 80, epoch: 'j2000', kind: 'galaxy' }, headers: { 'If-Match': `"${rev}"` } })
  const object = (await made.json()).object.id as string
  const plan = await owner.post('/api/plans', { data: { name: 'Dome night', form: { targets: [{ object: { id: object }, blocks: [{ enabled: true, filter: null, exposure_s: 1, count: 600, gain: null }] }] } } })
  expect(plan.status()).toBe(201)
  await owner.put('/api/plans/active', { data: { id: (await plan.json()).id } })

  // on B: the code says what the other page may do
  const onB = await page.context().newPage()
  expect((await onB.request.post(`${B}/api/auth/login`, { headers: { origin: B }, data: { password: PW } })).ok()).toBeTruthy()
  await onB.goto(`${B}/#settings/security/add-device`)
  await onB.getByTestId('pair-for-manage').check()
  await expect(onB.getByTestId('pair-digits')).toBeVisible()
  await shot(onB, 'manage-pairing')
  const code = (await onB.getByTestId('pair-digits').innerText()).replace(/\D/g, '')

  await page.goto(`${A}/#fleet`)
  await page.getByTestId('fleet-add-open').click()
  const sheet = page.getByTestId('fleet-add')
  await sheet.getByLabel('Address').fill(B.replace('http://', ''))
  await sheet.getByRole('button', { name: 'Next' }).click()
  await sheet.getByLabel('Code').fill(code)
  await sheet.getByRole('button', { name: 'Pair' }).click()
  await expect(sheet.getByText('run its nights')).toBeVisible()
  await sheet.getByRole('button', { name: 'Close' }).click()
  await onB.close()

  const violations: string[] = []
  page.on('console', (m) => { if (/Content Security Policy/i.test(m.text())) violations.push(m.text()) })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  const toB = watchB(page)
  const card = page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })
  await card.getByTestId('fleet-manage').click()
  await expect(page.getByTestId('fleet-managed')).toContainText('dome-nuc')
  await expect(page.getByTestId('scope-pane')).toHaveCount(1)
  await expect(page.getByTestId('scope-pane').getByRole('img', { name: /Last picture/ })).toBeVisible({ timeout: 20_000 })

  // every planning screen is B's, and Equipment and Logs are greyed with where they are
  for (const [nav, name] of [['plan', 'targets'], ['sequence', 'night'], ['frame', 'frame'], ['review', 'review'], ['monitor', 'monitor']]) {
    await page.getByTestId(`ds-nav-${nav}`).click()
    await expect(page.getByTestId('deepsky')).toBeVisible()
    await page.waitForTimeout(1200)
    // nothing on these screens moves by hand or shows this box's own camera under the other box's name
    await expect(page.locator('[data-panel="ds.mount"], [data-panel="ds.live_view"], [data-panel="ds.last_solve"]')).toHaveCount(0)
    await shot(page, `manage-${name}`)
    expect(errors, name).toEqual([])
  }
  await expect(page.getByTestId('ds-nav-equipment')).toContainText('on dome-nuc')
  await page.getByTestId('ds-nav-equipment').click()
  await expect(page.getByTestId('own-page').getByRole('link', { name: 'Open dome-nuc' })).toHaveAttribute('href', `${B}/#/equipment&home=${encodeURIComponent(A)}`)
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('own-page')).toBeVisible()

  // the night is started from here: it says whose it is, asks, and B shows where it came from
  await page.getByTestId('ds-nav-sequence').click()
  await expect(page.getByTestId('plan-start')).toHaveText('Start dome-nuc\u2019s night'.replace('\u2019', "'"))
  await page.getByTestId('plan-start').click()
  await expect(page.getByTestId('plan-start-box-named')).toContainText('dome-nuc')
  await shot(page, 'manage-start-ask')
  await page.getByTestId('plan-start-yes').click()
  await expect.poll(async () => (await (await owner.get('/api/status')).json()).remote_run?.origin).toBe(A)
  const onDome = await page.context().newPage()
  expect((await onDome.request.post(`${B}/api/auth/login`, { headers: { origin: B }, data: { password: PW } })).ok()).toBeTruthy()
  await onDome.goto(`${B}/#/sequence`)
  await expect(onDome.getByTestId('runbar-remote')).toContainText(A.replace('http://', ''))
  await shot(onDome, 'manage-started-on-b')
  await onDome.close()
  await page.getByTestId('ds-nav-monitor').click()
  await expect(page.getByTestId('scope-pane')).toContainText('Test Field', { timeout: 15_000 })
  await expect(page.getByTestId('scope-pane').getByRole('button', { name: 'Skip' })).toBeVisible()
  await shot(page, 'manage-running')

  // Stop motion names nothing to confirm, and goes to B
  await page.getByTestId('ds-nav-monitor').click()
  const stopped = page.waitForResponse((r) => r.url() === `${B}/api/mount/stop` && r.request().method() === 'POST')
  await page.getByTestId('scope-pane').getByRole('button', { name: 'Stop motion on' }).click()
  await stopped

  // side by side: each pane's button acts on its own box, also from the managed page
  await page.getByTestId('fleet-side').click()
  await expect(page.getByTestId('scope-pane')).toHaveCount(2)
  await shot(page, 'manage-side-by-side')
  const home = page.waitForResponse((r) => r.url() === `${A}/api/mount/stop`)
  await page.getByTestId('scope-pane').filter({ hasText: 'This box' }).getByRole('button', { name: 'Stop motion on' }).click()
  await home
  expect(errors).toEqual([])
  expect(violations).toEqual([])

  // nothing this page sent B is outside what Manage reaches, and no move by hand
  const allowed = /^(GET \/(api\/(hello|glance|plans|sky|run|ws)|snapshot\.jpg)|POST \/api\/(auth\/(pair|ws-ticket)|plans|run|mount\/stop)|(PUT|DELETE) \/api\/plans)/
  expect(toB.filter((r) => !allowed.test(r))).toEqual([])

  // the key, in hand: it moves nothing by hand and reads nothing private
  const key = await page.evaluate(() => (JSON.parse(localStorage.getItem('skyctl.fleet')!) as { token: string; rights: string }[]).find((p) => p.rights === 'manage')!.token)
  const direct = await request.newContext({ baseURL: B, extraHTTPHeaders: { authorization: `Bearer ${key}` } })
  for (const path of ['/api/mount/park', '/api/mount/goto', '/api/mount/slew', '/api/focuser/move', '/api/auth/pairing']) expect((await direct.post(path, { data: {} })).status(), path).toBe(403)
  for (const path of ['/api/status', '/api/events', '/api/files', '/api/security']) expect((await direct.get(path)).status(), path).toBe(403)
  // revoked on B: the page is shut out at once
  for (const tk of (await (await owner.get('/api/auth/tokens')).json()) as { id: string }[]) await owner.delete(`/api/auth/tokens/${tk.id}`)
  expect((await direct.get('/api/plans')).status()).toBe(401)
  await direct.dispose()
  await owner.dispose()
})
