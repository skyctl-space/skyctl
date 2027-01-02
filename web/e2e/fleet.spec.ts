import { expect, Page, request, test } from '@playwright/test'
import { overflowing } from './overflow'
import { skipOnDesktopApp } from './reset'

// The fleet (ADR 0093): three servers, started with no flag (the fleet is always there, Beta; the third is only watched, in the last test). The page is served by box A (no password); box B has a password and is
// added with its 6-digit code. Only two fresh servers can run this: B keeps its password.
const port = Number(process.env.E2E_PORT ?? '18101')
const A = `http://127.0.0.1:${port + 8}`
const B = `http://127.0.0.1:${port + 9}`
const C = `http://127.0.0.1:${port + 10}`
const PW = 'correct horse battery'
const shot = async (page: Page, name: string) => { if (process.env.SKYCTL_SHOTS) { await page.setViewportSize({ width: 1180, height: 820 }); await page.screenshot({ path: `${process.env.SKYCTL_SHOTS}/${name}.png` }) } }

const wideShot = async (page: Page, name: string) => { if (process.env.SKYCTL_SHOTS) await page.screenshot({ path: `${process.env.SKYCTL_SHOTS}/${name}.png` }) }

test.describe.configure({ mode: 'serial' })

/** Box B's owner: signs in (or sets the first password) and returns a call that makes a pairing code. */
async function ownerOfB(base = B) {
  const api = await request.newContext({ baseURL: base, extraHTTPHeaders: { origin: base } })
  const first = await api.put('/api/auth/password', { data: { new: PW } })
  if (!first.ok()) expect((await api.post('/api/auth/login', { data: { password: PW } })).ok()).toBeTruthy()
  return api
}

test.beforeAll(async () => {
  for (const base of [A, B, C]) {
    const api = await request.newContext({ baseURL: base, extraHTTPHeaders: { origin: base } })
    expect((await api.post('/api/debug/sim-box-setup', { data: { step: 'done', mode: 'deepsky' } })).ok()).toBeTruthy()
    await api.put('/api/box', { data: { name: base === A ? 'garden-pi' : base === B ? 'dome-nuc' : 'attic-pi' } })
    if (base === A) {
      // a run that is tried again (a failed test in a serial group runs the group from its start) must not find the peers the first run left
      const peers = ((await (await api.get('/api/fleet/peers')).json()) as { peers: { origin: string }[] }).peers
      for (const peer of peers) await api.delete('/api/fleet/peers', { data: { origin: peer.origin } })
    }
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
  await expect(sheet.getByTestId('fleet-access')).toContainText('chosen on that computer')
  const code = (await (await owner.post('/api/auth/pairing', { data: { label: 'all scopes' } })).json()).code as string
  await sheet.getByLabel('Code').fill(code)
  await sheet.getByRole('button', { name: 'Pair' }).click()
  await expect(sheet.getByText('dome-nuc is added.')).toBeVisible()
  await sheet.getByRole('button', { name: 'Close' }).click()

  await expect(page.getByTestId('fleet-card')).toHaveCount(2)
  const card = page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })
  await expect(card).toContainText('Idle')
  await expect(card.getByRole('img', { name: /Last picture/ })).toHaveAttribute('src', /^blob:/)
  // the round trip of the last glance, and how it was reached
  await expect(card.getByTestId('fleet-link')).toHaveText(/^LAN \d+ ms$/)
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
  // the computer proved it holds the key (a challenge answered by an HMAC) before the key was first sent to it, and the proof carries no key
  expect(toB.some((r) => /^GET \/api\/fleet\/proof\?kid=[0-9a-f]{16}&n=[0-9a-f]{32}$/.test(r))).toBeTruthy()
  expect(toB.findIndex((r) => r.startsWith('GET /api/fleet/proof'))).toBeLessThan(toB.findIndex((r) => r === 'GET /api/glance'))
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
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toContainText('The key for this computer has ended')

  // everything sent to B was a read or the pairing
  expect(toB.filter((r) => !/^(GET \/(api\/hello|api\/glance|api\/fleet\/proof|snapshot\.jpg)|POST \/api\/auth\/pair$|DELETE \/api\/fleet\/key$)/.test(r))).toEqual([])
  await owner.dispose()
})

// Before the page sends a key, the computer proves it holds it (issue 1365, ADR 0093 addendum of 2026-12-31).
test.describe('the proof before a key is sent', () => {
  // a computer that was paired by a page of this browser: the key is made up here, so that the computer's answer is the test's
  const pretend = async (page: Page, answer: (url: URL) => { status: number; body: unknown }) => {
    const sent: string[] = []
    page.on('request', (r) => { if (r.url().startsWith(C) && r.headers()['authorization']) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
    await page.route(`${C}/**`, (route) => {
      const url = new URL(route.request().url())
      if (url.pathname === '/api/hello') return void route.fulfill({ json: { box_id: 'pinned-box', name: 'pinned-pi', version: '1.0.0', auth: 'password', fleet: true }, headers: { 'access-control-allow-origin': '*' } })
      if (url.pathname === '/api/fleet/proof') {
        const a = answer(url)
        return void route.fulfill({ status: a.status, json: a.body, headers: { 'access-control-allow-origin': '*' } })
      }
      return void route.abort()
    })
    await page.request.post(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: C, box_id: 'pinned-box', name: 'pinned-pi', scope_id: '' } })
    const peer = { box_id: 'pinned-box', name: 'pinned-pi', origin: C, token: 'sk_t_not-the-real-key', rights: 'watch', scope_id: '' }
    await page.addInitScript(([origin, p]) => { if (location.origin === origin) localStorage.setItem('skyctl.fleet', JSON.stringify([p])) }, [A, peer] as const)
    await page.goto(`${A}/#fleet`)
    return { card: page.locator('[data-testid="fleet-card"][data-box="pinned-box"]'), sent }
  }
  test.afterEach(async ({ page }) => { await page.request.delete(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: C } }).catch(() => undefined) })

  test('a computer that claims the id but cannot answer the challenge is sent nothing', async ({ page }) => {
    const asked: string[] = []
    const { card, sent } = await pretend(page, (url) => { asked.push(url.search); return { status: 200, body: { proof: '0'.repeat(64) } } })
    await expect(card).toContainText('Another computer answers at this address. Nothing was sent to it.', { timeout: 15_000 })
    expect(asked.length).toBeGreaterThan(0)
    expect(sent).toEqual([])
  })

  test('a computer from before the proof is said to be older, and is sent nothing', async ({ page }) => {
    const { card, sent } = await pretend(page, () => ({ status: 404, body: { error: 'not found' } }))
    await expect(card).toContainText('Older version', { timeout: 15_000 })
    expect(sent).toEqual([])
  })

  test('a computer that does not hold the key any more is the key that has ended', async ({ page }) => {
    const { card, sent } = await pretend(page, () => ({ status: 404, body: { error: 'x', key: 'error.fleet.no_proof' } }))
    await expect(card).toContainText('The key for this computer has ended', { timeout: 15_000 })
    expect(sent).toEqual([])
  })
})

// The same computer at another address has no keys of this browser: it says where the scopes are (issue 1364).
test('a page at another address of the home computer says where the scopes are, with a link', async ({ page }) => {
  const other = `http://localhost:${port + 8}`
  await page.goto(`${other}/#fleet`)
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'garden-pi' })).toBeVisible()
  const note = page.getByTestId('fleet-elsewhere')
  await expect(note).toContainText(`Your scopes are at 127.0.0.1:${port + 8}`)
  await expect(page.getByTestId('fleet-elsewhere-link')).toHaveAttribute('href', `${A}/#fleet`)
  // no card asks this page to pair what the other address has
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Pair this browser' })).toHaveCount(0)
  // and the page at the address that holds the keys says nothing of it
  await page.goto(`${A}/#fleet`)
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toBeVisible()
  await expect(page.getByTestId('fleet-elsewhere')).toHaveCount(0)
})

/** A key for box B made for this page (box A's), as this browser would hold it. */
async function peerOfB(page: Page) {
  const owner = await ownerOfB()
  const code = (await (await owner.post('/api/auth/pairing', { data: { label: 'all scopes' } })).json()).code as string
  const hello = await (await page.request.get(`${B}/api/hello`)).json()
  const paired = await page.request.post(`${B}/api/auth/pair`, { headers: { origin: A }, data: { code, label: 'All scopes: garden-pi', token: true } })
  expect(paired.ok()).toBeTruthy()
  const token = (await paired.json()).token as string
  await page.request.post(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: B, box_id: hello.box_id, name: 'dome-nuc', scope_id: hello.scope.id } })
  await owner.dispose()
  return { box_id: hello.box_id as string, name: 'dome-nuc', origin: B, token, rights: 'watch', scope_id: hello.scope.id as string }
}

// A computer's glance, as the page sees it, changed by the test (the computer itself is real): what it is for, parked, an alert with its time.
async function glanceOf(page: Page, change: (g: Record<string, unknown>) => void) {
  await page.route(`${B}/api/glance`, async (route) => {
    const r = await route.fetch()
    const g = (await r.json()) as Record<string, unknown>
    change(g)
    await route.fulfill({ response: r, json: g })
  })
}

test.describe('a computer with no night is one line, and a card says when and how far', () => {
  test('a solar computer is one line under Other scopes, with Open', async ({ page }) => {
    await glanceOf(page, (g) => { g.mode = 'solar' })
    await page.addInitScript(([origin, p]) => { if (location.origin === origin) localStorage.setItem('skyctl.fleet', JSON.stringify([p])) }, [A, await peerOfB(page)] as const)
    await page.goto(`${A}/#fleet`)
    const line = page.getByTestId('fleet-line').filter({ hasText: 'dome-nuc' })
    await expect(line).toContainText('Solar')
    await expect(page.getByTestId('fleet-others')).toContainText('Other scopes')
    await expect(line.getByRole('link', { name: /Open/ })).toHaveAttribute('href', `${B}/#/monitor&home=${encodeURIComponent(A)}`)
    await expect(page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toHaveCount(0)
  })

  test('a parked mount is a line too, and an alert has its time and a way to the journal', async ({ page }) => {
    const at = Math.floor(Date.now() / 1000) - 600
    await glanceOf(page, (g) => { g.parked = true; g.alerts = [{ level: 'warning', text: 'Guiding lost: no guide star', key: null, params: null, at_unix: at }] })
    await page.addInitScript(([origin, p]) => { if (location.origin === origin) localStorage.setItem('skyctl.fleet', JSON.stringify([p])) }, [A, await peerOfB(page)] as const)
    await page.goto(`${A}/#fleet`)
    await expect(page.getByTestId('fleet-line').filter({ hasText: 'dome-nuc' })).toContainText('Parked')
    // an alert makes it a card again, which says when it was raised and links to that computer's journal
    await glanceOf(page, (g) => { g.state = 'need'; g.alerts = [{ level: 'error', text: 'Guiding lost: no guide star', key: null, params: null, at_unix: at }] })
    await page.reload()
    const card = page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })
    const alert = card.getByTestId('fleet-alerts-card').locator('li').first()
    await expect(alert).toContainText('Guiding lost: no guide star')
    await expect(alert.locator('time')).toHaveAttribute('datetime', new Date(at * 1000).toISOString())
    await expect(alert.getByTestId('fleet-journal')).toHaveAttribute('href', `${B}/#/logs&home=${encodeURIComponent(A)}`)
  })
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

// Adding a scope reloads the page once: on a phone it came back at Glance, without the sheet.
test('on a phone the sheet of Add a scope is still there after the reload', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, locale: 'en-US' })
  const page = await context.newPage()
  await page.goto(A)
  await page.getByTestId('ds-nav-scopes').click()
  await page.getByTestId('fleet-add-open').click()
  const sheet = page.getByTestId('fleet-add')
  await sheet.getByLabel('Address').fill(B.replace('http://', ''))
  await sheet.getByRole('button', { name: 'Next' }).click()
  await expect(sheet.getByText('dome-nuc at')).toBeVisible()
  await expect(page.getByTestId('ds-nav-scopes')).toHaveAttribute('aria-current', 'page')
  await sheet.getByRole('button', { name: 'Cancel' }).click()
  // another tab leaves the address of the scopes too, and a reload stays away from them
  await page.getByTestId('ds-nav-live').click()
  await expect(page).not.toHaveURL(/#fleet/)
  await page.reload()
  await expect(page.getByTestId('phone-glance')).toBeVisible()
  // All scopes in the switcher leads to the tab
  await page.getByTestId('fleet-switcher').click()
  await page.getByRole('button', { name: /All scopes/ }).click()
  await expect(page.getByTestId('fleet-screen')).toBeVisible()
  await context.close()
})

// The owner's decision of 2026-12-31: no flag, and the word Beta wherever the fleet is offered.
test('the fleet is labelled Beta where it is offered', async ({ page, browser }) => {
  await page.goto(`${A}/#fleet`)
  // the switcher (the name of the screen and the sheet), the Add a scope button and its sheet
  await expect(page.getByTestId('fleet-switcher').getByTestId('beta-badge')).toHaveText('Beta')
  await expect(page.getByTestId('fleet-add-open').getByTestId('beta-badge')).toBeVisible()
  await page.getByTestId('fleet-switcher').click()
  await expect(page.locator('.fleet-switch .tb-sheet').getByTestId('beta-badge')).toHaveCount(2)
  // each scope's small rig drawing is in its row, and Add a scope is at the foot (mockup 04)
  await expect(page.locator('.fleet-switch .tb-sheet a').first().getByRole('img', { name: /Drawing of/ })).toBeVisible()
  await page.getByTestId('fleet-switch-add').click()
  await expect(page.getByTestId('fleet-add')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('fleet-add')).toHaveCount(0)
  await page.getByTestId('fleet-add-open').click()
  await expect(page.getByTestId('fleet-add').getByTestId('beta-badge')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('fleet-add')).toHaveCount(0)
  await expect(page.getByTestId('beta-badge').first()).toHaveAttribute('title', /works on the simulators/i)
  // Settings: the hotspot of another computer
  await page.goto(`${A}/#settings/wifi`)
  await expect(page.getByTestId('wifi-join-box').getByTestId('beta-badge')).toBeVisible()
  // the phone's Scopes tab
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, locale: 'en-US' })
  const phone = await context.newPage()
  await phone.goto(A)
  await expect(phone.getByTestId('ds-nav-scopes').getByTestId('beta-badge')).toBeVisible()  // box A has another computer added by now
  expect((await overflowing(phone)).filter((o) => !o.clippedBy)).toEqual([])
  await context.close()
})

// A box with no other computer added looks as it always did (owner's decision of 2026-12-31): no switcher, no Scopes tab. The way in is Settings, Box.
test('a box with no other computer shows no fleet in its screens, and Settings, Box is the way in', async ({ page, browser }) => {
  await page.goto(`${C}/#/monitor`)
  await expect(page.getByTestId('rig')).toBeVisible()
  await expect(page.getByTestId('fleet-switcher')).toHaveCount(0)
  await expect(page.getByTestId('beta-badge')).toHaveCount(1) // only the Deep sky screen's own, in the top bar: no fleet label
  await expect(page.getByTestId('rig').getByTestId('beta-badge')).toHaveCount(0)
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, locale: 'en-US' })
  const phone = await context.newPage()
  await phone.goto(C)
  await expect(phone.getByTestId('ds-nav-live')).toBeVisible()
  await expect(phone.getByTestId('ds-nav-scopes')).toHaveCount(0)
  await context.close()
  await page.goto(`${C}/#settings/box`)
  await expect(page.getByTestId('box-add-scope')).toBeVisible()
  await expect(page.getByTestId('box-page').getByRole('heading', { name: /Several telescopes/ }).getByTestId('beta-badge')).toBeVisible()
  await page.getByTestId('box-add-scope').click()
  await expect(page.getByTestId('fleet-screen')).toBeVisible()
  await expect(page.getByTestId('fleet-switcher')).toBeVisible()
})

test('the second box offers to join the other box’s hotspot, through the ordinary change with Keep', async ({ page }) => {
  await skipOnDesktopApp(page, 'Joining a Wi-Fi network')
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
  // a horizon on B only: this page draws it for B, and never learns where B is (issue 1354)
  expect((await owner.put('/api/horizon', { data: { points: [{ az_deg: 0, alt_deg: 12 }, { az_deg: 180, alt_deg: 25, name: 'roof' }] } })).ok()).toBeTruthy()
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
    // Targets of another computer say whose they are and whose site ranks them (issue 1350)
    if (name === 'targets') {
      await expect(page.getByText(/Tonight.*· for dome-nuc/).first()).toBeVisible()
      await expect(page.getByTestId('targets-key')).toContainText('behind your horizon', { timeout: 20_000 })
      await expect(page.getByTestId('targets-key')).toContainText('roof')
      await expect(page.getByTestId('targets-ranked-from')).toHaveText('ranked from dome-nuc\u2019s site and field'.replace('\u2019', "'"))
    }
    await shot(page, `manage-${name}`)
    expect(errors, name).toEqual([])
  }

  // the other computer's alerts are in the status bar, named, with the tone they have on its own page (issue 1353)
  await expect(page.getByTestId('fleet-served')).toContainText('working on dome-nuc')
  await page.route(`${B}/api/glance`, async (route) => {
    const r = await route.fetch()
    const g = (await r.json()) as { alerts: unknown[] }
    await route.fulfill({ response: r, json: { ...g, alerts: [{ level: 'warning', text: 'Drive 92 % full', key: null, params: null }, { level: 'error', text: 'The cooler is not reaching its target', key: null, params: null }] } })
  })
  const bar = page.getByTestId('fleet-statusbar')
  await expect(bar.getByTestId('fleet-alert-on')).toHaveText('on dome-nuc: The cooler is not reaching its target', { timeout: 20_000 })
  await expect(bar).toHaveAttribute('data-tone', 'bad')
  await expect(bar.getByTestId('fleet-alert-more')).toHaveText('and 1 more')
  await shot(page, 'manage-statusbar-alert')
  await page.unroute(`${B}/api/glance`)
  await expect(page.getByTestId('fleet-served')).toBeVisible({ timeout: 20_000 })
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
  await expect.poll(async () => (await (await owner.get('/api/status')).json()).remote_run?.origin, { timeout: 20_000 }).toBe(A)
  const onDome = await page.context().newPage()
  expect((await onDome.request.post(`${B}/api/auth/login`, { headers: { origin: B }, data: { password: PW } })).ok()).toBeTruthy()
  await onDome.goto(`${B}/#/sequence`)
  await expect(onDome.getByTestId('runbar-remote')).toContainText(A.replace('http://', ''))
  await shot(onDome, 'manage-started-on-b')
  await onDome.close()
  await page.getByTestId('ds-nav-monitor').click()
  await expect(page.getByTestId('scope-pane')).toContainText('Test Field', { timeout: 15_000 })
  await expect(page.getByTestId('scope-pane').getByRole('button', { name: 'Skip' })).toBeVisible()
  // More holds End the night and Abort beside Pause, Skip and Stop motion; each asks, naming the computer (issue 1352)
  const pane = page.getByTestId('scope-pane')
  await pane.getByTestId('scope-more').click()
  await expect(pane.getByTestId('scope-menu').getByRole('menuitem')).toHaveText(['End the night', 'Abort'])
  await shot(page, 'manage-more')
  await pane.getByTestId('scope-abort').click()
  await expect(pane.getByRole('alertdialog')).toContainText('Abort on dome-nuc?')
  await pane.getByRole('button', { name: 'Cancel' }).click()
  await pane.getByTestId('scope-more').click()
  await pane.getByTestId('scope-end').click()
  await expect(pane.getByRole('alertdialog')).toContainText('End the night on dome-nuc?')
  await pane.getByRole('button', { name: 'Cancel' }).click()
  await expect(pane.getByRole('button', { name: 'Skip' })).toBeVisible()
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
  await page.getByTestId('scope-pane').filter({ hasText: 'This computer' }).getByRole('button', { name: 'Stop motion on' }).click()
  await home
  expect(errors).toEqual([])
  expect(violations).toEqual([])

  // nothing this page sent B is outside what Manage reaches, and no move by hand
  const allowed = /^(GET \/(api\/(hello|glance|fleet\/proof|plans|sky|run|ws|horizon)|snapshot\.jpg)|POST \/api\/(auth\/(pair|ws-ticket)|plans|run|mount\/stop)|(PUT|DELETE) \/api\/plans)/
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

// Every scope's night together (mockups 12 to 14): this box, one with Manage and one that is only watched.
test('both nights on one axis, side by side, every scope under Monitor, and a target added to the other night', async ({ page }) => {
  test.setTimeout(120_000)
  const home = await request.newContext({ baseURL: A, extraHTTPHeaders: { origin: A } })
  const dome = await ownerOfB()
  const attic = await ownerOfB(C)
  // a made-up site where it is the middle of the night now, a night of one object near the pole on each box that is planned
  const utcHours = (Date.now() / 3_600_000) % 24
  const longitude = ((((-utcHours * 15 + 180) % 360) + 360) % 360) - 180
  await dome.post('/api/run/active/end', { data: { confirm: true } })
  // the two computers are 45 degrees of longitude apart (three hours): each night is counted over its own dark hours
  const apart = ((longitude + 45 + 180) % 360) - 180
  let gardenId = ''
  for (const [api, name, ra] of [[home, 'Garden field', 40], [dome, 'Dome field', 70]] as const) {
    expect((await api.put('/api/site', { data: { latitude: 45, longitude: api === dome ? apart : longitude } })).ok()).toBeTruthy()
    const rev = (await (await api.get('/api/sky/user-objects')).json()).rev
    const made = await api.post('/api/sky/user-objects', { data: { name, ra_deg: ra, dec_deg: 80, epoch: 'j2000', kind: 'galaxy' }, headers: { 'If-Match': `"${rev}"` } })
    const object = (await made.json()).object.id as string
    if (name === 'Garden field') gardenId = object
    const plan = await api.post('/api/plans', { data: { name: `${name} plan`, form: { targets: [{ object: { id: object }, blocks: name === 'Dome field' ? [{ enabled: true, filter: 'L', exposure_s: 60, count: 20, gain: null }, { enabled: true, filter: 'R', exposure_s: 60, count: 10, gain: null }] : [{ enabled: true, filter: null, exposure_s: 60, count: 30, gain: null }] }] } } })
    expect(plan.status()).toBe(201)
    expect((await api.put('/api/plans/active', { data: { id: (await plan.json()).id } })).ok()).toBeTruthy()
  }
  const domeTargets = async () => {
    const id = (await (await dome.get('/api/plans')).json()).active as string
    return ((await (await dome.get(`/api/plans/${id}`)).json()).form.targets as { object: { id: string } }[]).map((t) => t.object.id)
  }

  // this box's candidates are answered by the test (no sky pack here); the other box gets a target of its own in the candidate's place, so that
  // the request with the key, its revision and the plan it writes are all real
  const nebula = { id: 'dso:TEST1', name: 'Test Nebula', names: ['Test Nebula'], kind: 'nebula', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 4, dec_deg: 75, mag: 4, size_arcmin: [85, 60], pa_deg: 35, constellation: 'Cep', match: 'designation', copies_catalogue: false }
  const now = Math.floor(Date.now() / 1000)
  const visibility = { site: { lat_deg: 45, lon_deg: longitude }, t: now, limit_deg: 30, curve: Array.from({ length: 33 }, (_, i) => [now - 8 * 3600 + i * 1800, 55]), dark_windows: [{ start: now - 3600, end: now + 4 * 3600 }], now: { alt_deg: 55, az_deg: 20, above_limit: true }, state: 'crosses', rise: null, transit: now, set: null, transit_alt_deg: 55, sun: { alt_deg: -30, separation_deg: 100 }, moon: { separation_deg: 95 } }
  const own = { id: gardenId, name: 'Garden field', names: ['Garden field'], kind: 'galaxy', group: 'user', source: 'user', epoch: 'j2000', ra_hours: 40 / 15, dec_deg: 80, mag: null, size_arcmin: null, pa_deg: null, constellation: 'Cep', match: 'designation', copies_catalogue: false }
  await page.route(`${A}/api/sky/tonight**`, (r) => r.fulfill({ json: { site: { lat_deg: 45, lon_deg: longitude }, objects: [{ id: nebula.id, name: nebula.name, kind: nebula.kind, mag: 4, best_time: now, max_alt_deg: 55, hours_above: 8, meets: true, moon_separation_deg: 95, warning: null }, { id: own.id, name: own.name, kind: own.kind, mag: null, best_time: now, max_alt_deg: 55, hours_above: 8, meets: true, moon_separation_deg: 95, warning: null }] } }))
  await page.route(`${A}/api/sky/objects/**`, (r) => r.fulfill({ json: { object: decodeURIComponent(r.request().url()).endsWith(gardenId) ? own : nebula, visibility } }))
  const revB = (await (await dome.get('/api/sky/user-objects')).json()).rev
  const standIn = (await (await dome.post('/api/sky/user-objects', { data: { name: 'Stand-in', ra_deg: 60, dec_deg: 75, epoch: 'j2000', kind: 'galaxy' }, headers: { 'If-Match': `"${revB}"` } })).json()).object.id as string
  const asked: string[] = []
  await page.route(`${B}/api/plans/*/targets`, (r) => {
    const body = r.request().postDataJSON() as { object_id: string }
    // only the candidate is put in the stand-in's place; an object of your own goes as it is
    if (body.object_id !== nebula.id) return r.continue()
    asked.push(body.object_id)
    return r.continue({ postData: JSON.stringify({ ...body, object_id: standIn }) })
  })

  const violations: string[] = []
  page.on('console', (m) => { if (/Content Security Policy/i.test(m.text())) violations.push(m.text()) })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  const toB = watchB(page)
  const toC: string[] = []
  page.on('request', (r) => { if (r.url().startsWith(C) && r.method() !== 'OPTIONS') toC.push(`${r.method()} ${new URL(r.url()).pathname}`) })

  // one box: nothing of this is drawn
  await page.goto(`${A}/#/monitor`)
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect(page.getByTestId('fleet-side')).toHaveCount(0)

  for (const [base, api, manage] of [[B, dome, true], [C, attic, false]] as const) {
    const code = (await (await api.post('/api/auth/pairing', { data: { label: 'all scopes', page_rights: manage ? 'manage' : 'watch' } })).json()).code as string
    await page.goto(`${A}/#fleet`)
    await page.getByTestId('fleet-add-open').click()
    const sheet = page.getByTestId('fleet-add')
    await sheet.getByLabel('Address').fill(base.replace('http://', ''))
    await sheet.getByRole('button', { name: 'Next' }).click()
    await sheet.getByLabel('Code').fill(code)
    await sheet.getByRole('button', { name: 'Pair' }).click()
    await expect(sheet.getByText('is added.')).toBeVisible()
    await sheet.getByRole('button', { name: 'Close' }).click()
  }

  // Monitor side by side: a pane for each scope this page can run, a lane for every scope
  await page.goto(`${A}/#/monitor`)
  await page.getByTestId('fleet-side').click()
  await expect(page.getByTestId('scope-pane')).toHaveCount(2)
  const lanes = page.getByTestId('every-scope-lane')
  await expect(lanes).toHaveCount(3)
  await expect(page.getByTestId('every-scope')).toContainText('Garden field', { timeout: 20_000 })
  await expect(page.getByTestId('every-scope')).toContainText('Dome field', { timeout: 20_000 })
  await expect(lanes.filter({ hasText: 'attic-pi' })).toContainText('nothing tonight')
  // the bars carry marks (a change of filter inside Dome field's target) and a key says what they are (issue 1352)
  await expect(lanes.filter({ hasText: 'dome-nuc' }).getByTestId('every-scope-filt').first()).toBeAttached({ timeout: 20_000 })
  await expect(page.getByTestId('every-scope-key')).toContainText('change of filter')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shot(page, 'views-monitor')

  // Targets: both nights on one axis (the watched scope has no night here)
  await page.getByTestId('ds-nav-plan').click()
  const other = page.getByTestId('targets-other-night')
  await expect(other).toHaveCount(1)
  await expect(other).toContainText('dome-nuc')
  await expect(other).toContainText('Dome field', { timeout: 20_000 })
  await expect(page.getByTestId('targets-your-night')).toContainText('garden-pi')
  // the other lane's night is drawn and counted over ITS dark hours: three hours of longitude away, so its dark does not start where this one's does
  const darkLeft = (row: ReturnType<Page['getByTestId']>) => row.locator('.tl-dark').first().evaluate((el) => (el as HTMLElement).style.left)
  expect(await darkLeft(other)).not.toBe(await darkLeft(page.getByTestId('targets-your-night')))

  // a candidate goes to the other scope's night, and comes off again
  const row = page.getByTestId('targets-row').first()
  await row.click()
  await expect(page.getByTestId('plan-add-to-plan')).toContainText('garden-pi')
  // Add, Frame it and the menu are one row, also in an iPad's column (issue 1350)
  const tops = await Promise.all(['plan-add-to-plan', 'ds-to-frame', 'fleet-add-to'].map(async (id) => Math.round((await page.getByTestId(id).boundingBox())!.y)))
  expect(Math.max(...tops) - Math.min(...tops)).toBeLessThanOrEqual(2)
  await page.getByTestId('fleet-add-to').click()
  await expect(page.getByTestId('fleet-add-to-scope')).toHaveCount(1)
  await shot(page, 'views-add-menu')
  await page.getByTestId('fleet-add-to-scope').click()
  await expect(page.getByTestId('fleet-add-ack')).toContainText('dome-nuc')
  await expect.poll(domeTargets).toContain(standIn)
  expect(asked).toEqual([nebula.id])
  await shot(page, 'views-targets')
  await page.getByTestId('fleet-add-undo').click()
  await expect.poll(domeTargets).not.toContain(standIn)

  // an object of your own is copied along (issue 1368): made on the other computer, cleaned there, once however often it is added
  await page.getByTestId('targets-row').filter({ hasText: 'Garden field' }).click()
  const copies = async () => ((await (await dome.get('/api/sky/user-objects')).json()).objects as { id: string; name: string; origin: string }[]).filter((o) => o.id === gardenId)
  for (let round = 0; round < 2; round++) {
    await page.getByTestId('fleet-add-to').click()
    await expect(page.getByTestId('fleet-add-to-scope')).toBeEnabled()
    await page.getByTestId('fleet-add-to-scope').click()
    await expect(page.getByTestId('fleet-add-ack')).toContainText('Garden field')
    await expect.poll(domeTargets).toContain(gardenId)
    expect(await copies()).toEqual([expect.objectContaining({ name: 'Garden field', origin: 'import' })])
    // a Manage key writes in a burst of ten and then one a second: the page's Undo says so and is pressed again
    await expect(async () => {
      await page.getByTestId('fleet-add-undo').click()
      await expect.poll(domeTargets, { timeout: 2500 }).not.toContain(gardenId)
    }).toPass({ timeout: 30_000 })
  }
  await page.getByTestId('targets-row').first().click()

  // Night side by side: this scope's Night is edited, the other one is read and opened
  // a laptop's width (the pictures above are an iPad's)
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.getByTestId('ds-nav-sequence').click()
  await page.getByTestId('fleet-side-nights').click()
  await expect(page.getByTestId('scope-night-here')).toContainText('Garden field')
  await expect(page.getByTestId('scope-night')).toContainText('Dome field', { timeout: 20_000 })
  // the other pane has hour labels, a progress bar for each target and the saved revision, as this one's pane has (issue 1351)
  const theirs = page.getByTestId('scope-night')
  await expect(theirs.getByTestId('scope-ticks').locator('i').first()).toBeVisible()
  await expect(theirs.getByTestId('scope-progress').first()).toContainText('kept of 30 min')
  await expect(theirs).toContainText('Saved on the computer, revision')
  await expect(page.getByTestId('scope-night-here')).toContainText('Saved on the computer, revision')
  await expect(page.getByTestId('scope-night-change')).toHaveAttribute('href', /\?scope=.+#\/sequence$/)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await wideShot(page, 'views-nights')
  await page.getByTestId('scope-night-here').getByTestId('night-target-pick').click()
  await expect(page.getByTestId('night-sheet')).toBeVisible()
  await wideShot(page, 'views-nights-inspector')

  expect(errors).toEqual([])
  expect(violations).toEqual([])
  // All scopes draws tonight on a time axis for a computer this page runs (mockups 02 and 03): the dark hours, its targets and now
  await page.goto(`${A}/#fleet`)
  const night = page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' }).getByTestId('fleet-night')
  await expect(night).toBeVisible({ timeout: 30_000 })
  await expect(night.locator('.scope-bar')).toContainText('Dome field')
  await expect(night.getByTestId('fleet-night-now')).toBeVisible()
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'garden-pi' }).getByTestId('fleet-night')).toBeVisible()
  await shot(page, 'all-scopes-nights')
  // the watched box was only watched; the managed one was asked for nothing outside Manage
  expect(toC.filter((r) => !/^(GET \/(api\/(hello|glance|fleet\/proof)|snapshot\.jpg)|POST \/api\/auth\/pair)$/.test(r))).toEqual([])
  expect(toB.filter((r) => !/^(GET \/(api\/(hello|glance|fleet\/proof|plans)|snapshot\.jpg)|POST \/api\/(auth\/pair|plans|sky\/user-objects\/copy)|PUT \/api\/plans)/.test(r))).toEqual([])
  for (const api of [dome, attic]) for (const tk of (await (await api.get('/api/auth/tokens')).json()) as { id: string }[]) await api.delete(`/api/auth/tokens/${tk.id}`)
  await home.dispose(); await dome.dispose(); await attic.dispose()
})

// The page never changes boxes by itself, and never looks as if a button reached a box that refuses its key (review of 2026-12-24, M1, M2, M5).
test('a narrow window keeps the managed box and asks, a plan that switches off says it stays on, and an ended key is said', async ({ page }) => {
  test.setTimeout(120_000)
  const dome = await ownerOfB()
  await dome.post('/api/run/active/end', { data: { confirm: true } })
  await expect.poll(async () => (await (await dome.get('/api/status')).json()).filter_plan?.phase ?? 'none', { timeout: 30_000 }).not.toBe('running')
  expect((await dome.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })).ok()).toBeTruthy()
  const utcHours = (Date.now() / 3_600_000) % 24
  expect((await dome.put('/api/site', { data: { latitude: 45, longitude: ((((-utcHours * 15 + 180) % 360) + 360) % 360) - 180 } })).ok()).toBeTruthy()
  const rev = (await (await dome.get('/api/sky/user-objects')).json()).rev
  const object = (await (await dome.post('/api/sky/user-objects', { data: { name: 'Off field', ra_deg: 50, dec_deg: 80, epoch: 'j2000', kind: 'galaxy' }, headers: { 'If-Match': `"${rev}"` } })).json()).object.id as string
  const plan = await dome.post('/api/plans', { data: { name: 'Off night', form: { targets: [{ object: { id: object }, blocks: [{ enabled: true, filter: null, exposure_s: 1, count: 5, gain: null }] }], end: { then: 'park', power_off: true } } } })
  expect(plan.status()).toBe(201)
  expect((await dome.put('/api/plans/active', { data: { id: (await plan.json()).id } })).ok()).toBeTruthy()

  const hello = (await (await dome.get('/api/hello')).json()) as { box_id: string; scope: { id: string } }
  const code = (await (await dome.post('/api/auth/pairing', { data: { label: 'home', page_rights: 'manage' } })).json()).code as string
  const stranger = await request.newContext({ baseURL: B, extraHTTPHeaders: { origin: A } })
  const paired = await (await stranger.post('/api/auth/pair', { data: { code, label: 'home', token: true } })).json()
  expect(paired.rights).toBe('manage')
  await stranger.dispose()
  const peer = { box_id: hello.box_id, name: 'dome-nuc', origin: B, token: paired.token as string, rights: 'manage', scope_id: hello.scope.id }
  await page.goto(`${A}/#fleet`)
  await page.evaluate((p) => localStorage.setItem('skyctl.fleet', JSON.stringify([p])), peer)
  await page.request.post(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: B, box_id: hello.box_id, name: 'dome-nuc', scope_id: hello.scope.id } })
  await page.goto(`${A}/?scope=${encodeURIComponent(hello.box_id)}#/sequence`)

  // the plan switches B off at its end, and the sheet says that a start from here does not
  await page.getByTestId('plan-start').click()
  await expect(page.getByTestId('plan-start-ask-list')).toContainText('stays on at the end')
  await page.getByTestId('plan-start-cancel').click()

  // narrow: nothing changes by itself
  const toHome: string[] = []
  page.on('request', (r) => { if (r.url().startsWith(A) && r.method() === 'POST' && /\/api\/(mount|capture|run|night)\b/.test(r.url())) toHome.push(r.url()) })
  await page.setViewportSize({ width: 390, height: 844 })
  const ask = page.getByTestId('fleet-narrow')
  await expect(ask).toContainText('dome-nuc')
  await expect(ask.getByTestId('fleet-narrow-home')).toContainText('garden-pi')
  expect(page.url()).toContain('scope=')
  await wideShot(page, 'manage-narrow-ask')
  await ask.getByTestId('fleet-narrow-stay').click()
  await expect(page.getByTestId('fleet-managed')).toContainText('dome-nuc')
  await expect(page.locator('[data-panel="ds.live_view"]')).toHaveCount(0)
  const stopped = page.waitForResponse((r) => r.url() === `${B}/api/mount/stop` && r.request().method() === 'POST')
  await page.getByTestId('ds-stop-motion').click()
  await stopped
  await wideShot(page, 'manage-narrow-stay')
  // Abort of the night reaches B too
  const aborted = page.waitForResponse((r) => r.url() === `${B}/api/night/plan/stop` && r.request().method() === 'POST')
  await page.evaluate(() => fetch('/api/night/plan/stop', { method: 'POST' }))
  await aborted
  expect(toHome).toEqual([])

  // revoked on B: said, and nothing is offered as if it would go
  await page.setViewportSize({ width: 1180, height: 820 })
  await expect(page.getByTestId('plan-start')).toBeVisible()
  for (const tk of (await (await dome.get('/api/auth/tokens')).json()) as { id: string }[]) await dome.delete(`/api/auth/tokens/${tk.id}`)
  await expect(page.getByTestId('runbar-key-why')).toContainText('no longer accepts', { timeout: 30_000 })
  await expect(page.getByTestId('ds-stop-motion')).toBeDisabled()
  await expect(page.getByTestId('plan-start')).toBeDisabled()
  await wideShot(page, 'manage-key-ended')

  // the person goes home by choice; an address that names a box this browser has no key for says where it landed
  await page.setViewportSize({ width: 390, height: 844 })
  await page.getByTestId('fleet-narrow-stay').click()
  await expect(page.getByTestId('run-key-why')).toContainText('no longer accepts')
  await expect(page.getByTestId('ds-stop-motion')).toBeDisabled()
  await page.getByTestId('fleet-managed').click()
  await page.getByTestId('fleet-narrow-home').click()
  await expect.poll(() => page.url()).not.toContain('scope=')
  await page.evaluate(() => localStorage.removeItem('skyctl.fleet'))
  await page.goto(`${A}/?scope=${encodeURIComponent(hello.box_id)}#/monitor`)
  await expect(page.getByTestId('fleet-dropped')).toContainText('garden-pi')
  await dome.dispose()
})

// A box that does not answer is tried after 1, 2, 5, 15, 30 and 60 s (issue 480). The clock is the page's own, moved by the test, so nothing waits for real time.
// It is PAUSED from the first moment: a clock that also runs on its own could pass a gap before the page had scheduled it (the failure is handled a moment after the request is aborted), and
// the test then saw a retry that came late. Each step waits for the card to say "Trying again in <gap> s" (the page has scheduled it, to the second) before the clock is moved.
async function silentBox(page: Page, keep: boolean) {
  let hellos = 0
  await page.route(`${C}/**`, (route) => { if (new URL(route.request().url()).pathname === '/api/hello') hellos += 1; void route.abort() })
  // the page's policy names only the boxes this computer remembers
  await page.request.post(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: C, box_id: 'ghost-box', name: 'ghost', scope_id: '' } })
  const peer = { box_id: 'ghost-box', name: 'ghost', origin: C, token: 'not-a-key', rights: 'watch', scope_id: '', keep }
  await page.addInitScript(([origin, p]) => { if (location.origin === origin) localStorage.setItem('skyctl.fleet', JSON.stringify([p])) }, [A, peer] as const)
  const t0 = Date.now()
  await page.clock.install({ time: t0 })
  await page.clock.pauseAt(t0 + 1000)
  await page.goto(`${A}/#fleet`)
  const card = page.locator('[data-testid="fleet-card"][data-box="ghost-box"]')
  const run = (s: number) => page.clock.runFor(s * 1000)
  const scheduled = (gap: number) => expect(card.getByTestId('fleet-retry')).toHaveText(`Trying again in ${gap} s.`)
  return { card, hellos: () => hellos, run, scheduled }
}

// A computer whose `hello` has no `fleet` is an older SkyCtl: the card says to update it, not to switch something on (issue 1345).
test('a computer that answers hello without the fleet is said to run an older SkyCtl', async ({ page }) => {
  await page.route(`${C}/**`, (route) => {
    const path = new URL(route.request().url()).pathname
    if (path === '/api/hello') void route.fulfill({ json: { box_id: 'old-box', name: 'old-pi', version: '0.30.0', auth: 'password' }, headers: { 'access-control-allow-origin': '*' } })
    else void route.abort()
  })
  await page.request.post(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: C, box_id: 'old-box', name: 'old-pi', scope_id: '' } })
  const peer = { box_id: 'old-box', name: 'old-pi', origin: C, token: 'not-a-key', rights: 'watch', scope_id: '' }
  await page.addInitScript(([origin, p]) => { if (location.origin === origin) localStorage.setItem('skyctl.fleet', JSON.stringify([p])) }, [A, peer] as const)
  try {
    await page.goto(`${A}/#fleet`)
    const card = page.locator('[data-testid="fleet-card"][data-box="old-box"]')
    await expect(card).toContainText('Older version')
    await expect(card).toContainText('old-pi runs an older SkyCtl: update it.')
    await expect(card).not.toContainText('Switched off')
  } finally {
    await page.request.delete(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: C } }).catch(() => undefined)
  }
})

test.describe('a silent box', () => {
  test.afterEach(async ({ page }) => { await page.request.delete(`${A}/api/fleet/peers`, { headers: { origin: A }, data: { origin: C } }).catch(() => undefined) })

  test('a silent box is tried after 1, 2, 5, 15, 30 s, then left alone with a way back', async ({ page }) => {
    const { card, hellos, run, scheduled } = await silentBox(page, false)
    await expect.poll(hellos).toBe(1)
    let n = 1
    for (const gap of [1, 2, 5, 15, 30]) {
      await scheduled(gap)
      await run(gap - 1)
      expect(hellos()).toBe(n)
      await run(1)
      n += 1
      await expect.poll(hellos).toBe(n)
    }
    // the sixth failure ends the tries: it says so, and Reconnect asks again
    await expect(card.getByTestId('fleet-retry')).toHaveText('Stopped trying. Press Reconnect to try again.')
    await expect(card.getByTestId('fleet-stop-retry')).toHaveCount(0)
    await run(200)
    expect(hellos()).toBe(n)
    await card.getByRole('button', { name: 'Reconnect' }).click()
    await expect.poll(hellos).toBe(n + 1)
    await expect(card.getByTestId('fleet-retry')).toContainText('Trying again in')
  })

  test('with Keep trying the 60 s step repeats until Stop retrying', async ({ page }) => {
    const { card, hellos, run, scheduled } = await silentBox(page, true)
    await expect.poll(hellos).toBe(1)
    let n = 1
    for (const gap of [1, 2, 5, 15, 30, 60, 60]) {
      await scheduled(gap)
      await run(gap - 1)
      expect(hellos()).toBe(n)
      await run(1)
      n += 1
      await expect.poll(hellos).toBe(n)
    }
    await expect(card.getByLabel('Keep trying')).toBeChecked()
    await card.getByTestId('fleet-stop-retry').click()
    await expect(card.getByTestId('fleet-retry')).toHaveText('Stopped trying. Press Reconnect to try again.')
    await run(300)
    expect(hellos()).toBe(n)
    // switching Keep trying off and on again asks at once
    await card.getByLabel('Keep trying').uncheck()
    await card.getByLabel('Keep trying').check()
    await expect.poll(hellos).toBe(n + 1)
  })
})
