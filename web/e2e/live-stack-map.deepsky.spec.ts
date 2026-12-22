import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { overflowing } from './overflow'
import { makeObject } from './plan-target'
import { showPanel } from './panel-menu'

// *Live stack...* on the map's object card and what follows (EAA): it names the stack after the object for what the mount points at NOW and never
// moves the mount; the Live view says the target and the frame length; the stack starts again by itself when the mount ends up elsewhere.
// Runs on the deep-sky server (no sky pack: the object is the person's own, and the card's answers are the page's own stub).
const NOW = Math.floor(Date.now() / 1000)
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const card = (page: Page) => page.getByTestId('sky-card').first()

/** An object of the person's own `offsetDeg` of declination away from where the mount points, and the card routes that answer for it. */
async function objectAt(page: Page, name: string, offsetDeg: number) {
  await expect.poll(async () => (await status(page)).mount?.pointing?.age_s ?? 999, { timeout: 30_000 }).toBeLessThan(60)
  const p = (await status(page)).mount.pointing
  const id = await makeObject(page, name, p.ra_hours * 15, p.dec_deg + offsetDeg)
  const o = { id, name, names: [name], kind: 'galaxy', group: 'user', source: 'user', epoch: 'j2000', ra_hours: p.ra_hours, dec_deg: p.dec_deg + offsetDeg, mag: 9, size_arcmin: [10, 5], constellation: 'Andromeda', match: 'name', copies_catalogue: false }
  await page.route(/\/api\/sky\/objects(\?|\/)/, (r) => new URL(r.request().url()).pathname === '/api/sky/objects' ? json(r, 200, { objects: [o] }) : json(r, 200, { object: o, visibility: vis }))
  return o
}

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.post('/api/camera/close')
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_osc' } })
  await expect.poll(async () => (await status(page)).camera?.width ?? 0, { timeout: 30_000 }).toBeGreaterThan(0)
  await page.request.put('/api/profile', { data: { id: 'other' } })
  await page.request.put('/api/camera/control', { data: { id: 'sim_scene', value: 4 } })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.post('/api/live-stack/stop')
  await page.request.post('/api/mount/stop')
  await page.request.put('/api/debug/sim-polar', { data: { alt_error_arcmin: 0, az_error_arcmin: 0, enabled: false } })
  await stopCapture(page)
  await page.request.put('/api/camera/control', { data: { id: 'sim_scene', value: 0 } })
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } })
  await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

/** The map's panel: on a phone it is under More. Picks the object from the search so that its card is open. */
async function pick(page: Page, info: { project: { name: string } }) {
  await page.goto('/#/plan')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  if (info.project.name.includes('phone')) {
    await page.getByTestId('ds-nav-more').click()
    await page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' }).first().click()
  }
  await page.getByTestId('ds-search-input').fill('field')
  await page.getByTestId('ds-search-result').click()
  await expect(card(page)).toBeVisible()
}

for (const [label, w, h] of [['desktop', 1280, 800], ['iPad', 1024, 768]] as const) test(`Live stack... on the card starts the stack named after the object, moves nothing, and the Live view says so; a move of the mount starts the stack again (${label})`, async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads only')
  test.setTimeout(180_000)
  await page.setViewportSize({ width: w, height: h })
  const o = await objectAt(page, 'Test Field', 0)
  const sent: string[] = []
  page.on('request', (r) => { if (r.method() !== 'GET' && /\/api\/(mount|sky\/goto|night|tracking|guiding)\b/.test(r.url())) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
  await pick(page, info)
  const button = card(page).getByTestId('ds-ls-map-button')
  await expect(button).toBeEnabled()
  await button.click()
  await expect(card(page).getByTestId('ds-ls-map-ask')).toContainText('does not move the mount')
  await card(page).getByTestId('ds-ls-map-length').selectOption('2')
  await card(page).getByTestId('ds-ls-map-start').click()
  await expect(card(page).getByTestId('ds-ls-map-ack')).toContainText('Test Field')
  expect(sent).toEqual([])
  const s = (await status(page)).live_stack
  expect(s.target).toBe(o.name)
  expect(s.target_id).toBe(o.id)
  // the Live view: the stack with the target and the frame length as chips
  await card(page).getByTestId('ds-ls-map-open').click()
  await expect(page.getByTestId('ds-stack-picture')).toBeVisible({ timeout: 60_000 })
  await showPanel(page, 'live_stack', 'run_state') // the Live stack card is not in the default Monitor column (K3); the menu brings it
  const chips = page.getByTestId('ds-stack-chips')
  await expect(chips.locator('[data-chip=target]')).toHaveText('Test Field')
  await expect(chips.locator('[data-chip=frame]')).toContainText('2 s')
  await expect(page.locator('[data-panel="ds.live_stack"]').getByTestId('ds-ls-target')).toHaveText('Test Field')
  // the mount is moved by the pad (a Go to is refused while frames are taken): the stack starts again by itself, the name goes, the old stack is kept
  await page.request.put('/api/debug/sim-polar', { data: { alt_error_arcmin: 0, az_error_arcmin: 0 } }) // the simulated mount then follows the pad in real time
  await page.request.post('/api/mount/slew', { data: { axis: 'primary', speed: 100 } })
  await page.waitForTimeout(1500)
  await page.request.post('/api/mount/slew', { data: { axis: 'primary', speed: 0 } })
  await expect.poll(async () => (await status(page)).live_stack.restarts, { timeout: 90_000 }).toBeGreaterThanOrEqual(1)
  const r = (await status(page)).live_stack
  expect(r.target).toBeNull()
  expect(r.restarted.reason).toBe('moved')
  expect(r.restarted.target).toBe('Test Field')
  expect(r.restarted.snapshot).toMatch(/^stacks\/.*\.png$/)
  await expect(page.locator('[data-panel="ds.live_stack"]').getByTestId('ds-ls-restarted')).toContainText('started again')
  await expect(page.locator('[data-panel="ds.live_stack"]').getByTestId('ds-ls-target')).toHaveText('Not named')
  await expect(page.getByTestId('ds-stack-chips').locator('[data-chip=restarted]')).toBeVisible({ timeout: 60_000 })
  await expect(page.getByTestId('ds-stack-chips').locator('[data-chip=target]')).toHaveCount(0)
  expect((await overflowing(page)).filter((x) => !x.clippedBy)).toEqual([])
})

test('Live stack... is greyed with its reason when the mount points elsewhere, and the server refuses a name it cannot stand behind', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads only')
  const o = await objectAt(page, 'Far Field', 20)
  await pick(page, info)
  await expect(card(page).getByTestId('ds-ls-map-button')).toBeDisabled()
  await expect(card(page).getByTestId('ds-ls-map-why')).toContainText('Use Go to first')
  const r = await page.request.post('/api/live-stack/start', { data: { exposure_s: 2, target_id: o.id } })
  expect(r.status()).toBe(400)
  expect((await r.json()).error).toContain('degrees away')
  expect((await status(page)).live_stack?.state ?? 'idle').not.toBe('running')
})

test('a phone sees the button greyed: it reads, it does not start', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await objectAt(page, 'Phone Field', 0)
  await pick(page, info)
  await expect(card(page).getByTestId('ds-ls-map-button')).toBeDisabled()
  await expect(card(page).getByTestId('ds-ls-map-why')).toContainText('phone')
})
