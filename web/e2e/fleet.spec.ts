import { expect, Page, request, test } from '@playwright/test'
import { overflowing } from './overflow'

// The fleet (ADR 0093): two servers, both started with SKYCTL_FLEET=1. The page is served by box A (no password); box B has a password and is
// added with its 6-digit code. Only two fresh servers can run this: B keeps its password.
const port = Number(process.env.E2E_PORT ?? '18101')
const A = `http://127.0.0.1:${port + 8}`
const B = `http://127.0.0.1:${port + 9}`
const PW = 'correct horse battery'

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
  await expect(sheet.getByRole('radio', { name: 'Watch only' })).toBeDisabled()
  const code = (await (await owner.post('/api/auth/pairing', { data: { label: 'all scopes' } })).json()).code as string
  await sheet.getByLabel('Code').fill(code)
  await sheet.getByRole('button', { name: 'Pair' }).click()
  await expect(sheet.getByText('dome-nuc is added.')).toBeVisible()
  await sheet.getByRole('button', { name: 'Close' }).click()

  await expect(page.getByTestId('fleet-card')).toHaveCount(2)
  const card = page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })
  await expect(card).toContainText('Idle')
  await expect(card.getByRole('img', { name: /Last picture/ })).toHaveAttribute('src', /^blob:/)
  await expect(card.getByRole('link', { name: /Open/ })).toHaveAttribute('href', `${B}/#/monitor`)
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

  // revoked on box B: said on the card, and nothing else happens
  const tokens = (await (await owner.get('/api/auth/tokens')).json()) as { id: string }[]
  for (const tk of tokens) await owner.delete(`/api/auth/tokens/${tk.id}`)
  await page.reload()
  await expect(page.getByTestId('fleet-card').filter({ hasText: 'dome-nuc' })).toContainText(/no longer accepts the key|does not answer/)

  // everything sent to B was a read or the pairing
  expect(toB.filter((r) => !/^(GET \/(api\/hello|api\/glance|snapshot\.jpg)|POST \/api\/auth\/pair$|DELETE \/api\/fleet\/key$)/.test(r))).toEqual([])
  await owner.dispose()
})

test('a phone has a Scopes tab, by need', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, locale: 'en-US' })
  const page = await context.newPage()
  await page.goto(A)
  await page.getByTestId('ds-nav-scopes').click()
  await expect(page.getByTestId('fleet-card')).toHaveCount(1)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await context.close()
})
