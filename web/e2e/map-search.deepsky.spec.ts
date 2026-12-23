import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { activePlan, clearPlans, makeObject } from './plan-target'

// The sky search on the deep-sky map (Targets, Sky; the planning screens of 2026-12-23): the field, the chips, the floating results, a pick that only selects
// and the quick + with Undo. Runs on the deep-sky server. The map itself is not needed (the search draws without it).
const NOW = Math.floor(Date.now() / 1000)
const obj = (id: string, name: string, kind = 'galaxy') => ({ id, name, names: [name, `${name} alias`], kind, group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.7123, dec_deg: 41.27, mag: 3.4, size_arcmin: [190, 60], pa_deg: 35, constellation: 'Andromeda', match: 'designation', copies_catalogue: false })
const m31 = obj('dso:NGC 224', 'M 31')
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const box = async (l: ReturnType<Page['locator']>) => { const b = await l.boundingBox(); expect(b).not.toBeNull(); return b! }
const apart = (a: { x: number; y: number; width: number; height: number }, b: { x: number; y: number; width: number; height: number }) =>
  a.x + a.width <= b.x + 0.5 || b.x + b.width <= a.x + 0.5 || a.y + a.height <= b.y + 0.5 || b.y + b.height <= a.y + 0.5

let found: unknown[] = [m31]
test.beforeEach(async ({ page }) => {
  found = [m31]
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.route(/\/api\/sky\/objects(\?|\/)/, (r) => {
    const u = new URL(r.request().url())
    if (u.pathname === '/api/sky/objects') return json(r, 200, { objects: found })
    return json(r, 200, { object: m31, visibility: vis })
  })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

/** Targets, on the Sky view. */
async function open(page: Page, info: { project: { name: string } }) {
  test.skip(info.project.name.includes('phone'), 'no sky map on a phone')
  await page.goto('/#/plan')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('targets-view-sky').click()
  await expect(page.getByTestId('ds-map-search')).toBeVisible()
}

test('the search is a field on the map: typing lists results, a pick selects, Escape closes', async ({ page }, info) => {
  await open(page, info)
  const field = page.getByTestId('ds-search-input')
  await field.fill('m31')
  await expect(page.getByTestId('ds-search-result')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('ds-search-pop')).toHaveCount(0)
  await field.fill('m31')
  const sent: string[] = []
  page.on('request', (r) => { if (r.method() !== 'GET' && /\/api\/(mount|plans|night)/.test(r.url())) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
  await page.getByTestId('ds-search-result').click()
  await expect(page.getByTestId('ds-search-pop')).toHaveCount(0)
  await expect(field).toHaveValue('')
  await expect(page.getByTestId('object-name')).toContainText('M 31')
  expect(sent).toEqual([])
})

test('/ focuses the field when no text field has focus', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a keyboard shortcut')
  await open(page, info)
  await page.locator('body').click({ position: { x: 2, y: 2 } })
  await page.keyboard.press('/')
  await expect(page.getByTestId('ds-search-input')).toBeFocused()
  expect(await page.getByTestId('ds-search-input').inputValue()).toBe('')
})

test('the chips switch the lists under the field and Escape closes them', async ({ page }, info) => {
  await open(page, info)
  await page.getByTestId('ds-chip-solar').click()
  await expect(page.getByTestId('ds-search-pop').getByTestId('sky-solar')).toBeVisible()
  await page.getByTestId('ds-chip-lists').click()
  await expect(page.getByTestId('ds-search-pop').getByTestId('sky-lists')).toBeVisible()
  await expect(page.getByTestId('ds-chip-lists')).toHaveAttribute('aria-pressed', 'true')
  await page.getByTestId('ds-chip-recent').click()
  await expect(page.getByTestId('ds-search-pop')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('ds-search-pop')).toHaveCount(0)
  // the list floats over the map and keeps its own height: the map's box does not change
  const before = await box(page.getByTestId('ds-map-plan'))
  await page.getByTestId('ds-chip-solar').click()
  expect(await box(page.getByTestId('ds-map-plan'))).toEqual(before)
})

test.afterEach(async ({ page }) => { await page.evaluate(() => localStorage.clear()).catch(() => {}) })

test('the field, its chips and the Layers button do not overlap, and the page does not scroll', async ({ page }, info) => {
  await open(page, info)
  const sizes = [{ width: 1024, height: 768 }, { width: 1280, height: 800 }]
  for (const s of sizes) {
    await page.setViewportSize(s)
    await expect(page.getByTestId('ds-map-search')).toBeVisible()
    // both boxes are read in one poll: the map lays itself out again after a resize, so a box read first and a box read a moment later can be of two layouts
    const clear = (a: string, b: string) => expect.poll(async () => apart(await box(page.getByTestId(a)), await box(page.getByTestId(b))), { message: `${a} and ${b} at ${s.width}` }).toBe(true)
    await clear('ds-search-input', 'sky-layers-open')
    for (const c of ['solar', 'recent', 'lists']) await clear(`ds-chip-${c}`, 'sky-layers-open')
    await page.getByTestId('ds-chip-solar').click()
    await clear('ds-search-pop', 'sky-layers-open')
    const pop = await box(page.getByTestId('ds-search-pop'))
    const map = await box(page.getByTestId('ds-map-plan'))
    expect(pop.x).toBeGreaterThanOrEqual(map.x - 1)
    expect(pop.x + pop.width).toBeLessThanOrEqual(map.x + map.width + 1)
    expect(pop.y + pop.height).toBeLessThanOrEqual(map.y + map.height + 1)
    await page.getByTestId('ds-chip-solar').click()
    expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1)).toBe(true)
  }
})

test.describe('with the plan', () => {
  test.beforeEach(async ({ page }, info) => { test.skip(info.project.name.includes('phone'), 'a phone only looks'); await clearPlans(page) })

  test('the quick + adds the result to the plan with an Undo', async ({ page }, info) => {
    const id = await makeObject(page, 'Quick one')
    found = [obj(id, 'Quick one')]
    await open(page, info)
    await page.getByTestId('ds-search-input').fill('quick')
    await page.getByTestId('ds-search-add').click()
    await expect(page.getByTestId('ds-search-ack')).toContainText('Quick one')
    await expect.poll(async () => (await activePlan(page))?.form.targets.length).toBe(1)
    await page.getByTestId('ds-search-undo').click()
    await expect(page.getByTestId('ds-search-ack')).toHaveCount(0)
    await expect.poll(async () => (await activePlan(page))?.form.targets.length ?? 0).toBe(0)
  })
})

test("Tonight's best is a chip of the map's search, and a row of it selects the object", async ({ page }, info) => {
  await page.route('**/api/sky/tonight*', (r) => json(r, 200, { site: { lat_deg: 40, lon_deg: -105 }, objects: [{ id: m31.id, name: 'M 31', kind: 'galaxy', mag: 3.4, best_time: NOW + 7200, max_alt_deg: 71, hours_above: 7.5, meets: true, moon_separation_deg: 95, warning: null }] }))
  await open(page, info)
  await page.getByTestId('ds-chip-tonight').click()
  await expect(page.getByTestId('ds-chip-tonight')).toHaveText("Tonight's best")
  await expect(page.getByTestId('sky-tonight-row')).toHaveCount(1)
  await page.getByTestId('sky-tonight-row').click()
  await expect(page.getByTestId('ds-search-pop')).toHaveCount(0)
  await expect(page.getByTestId('object-name')).toContainText('M 31')
})

test('an old #sky/<id> link lands in Targets with the object selected, with no Sky sheet', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'no planning screens on a phone')
  await page.goto('/')
  await page.goto('/#sky/' + encodeURIComponent(m31.id))
  await expect(page).toHaveURL(/#\/plan$/)
  await expect(page.getByTestId('sky-sheet')).toHaveCount(0)
  await expect(page.getByTestId('object-name')).toContainText('M 31')
})

test('the field says new searches wait for a video recording, not for a long exposure', async ({ page }, info) => {
  const put = (path: string, data: unknown) => page.request.put(`/api${path}`, { data })
  const post = async (path: string, data?: unknown) => expect((await page.request.post(`/api${path}`, { data })).ok()).toBe(true)
  const capture = async () => (await (await page.request.get('/api/status')).json()).capture.state as string
  await open(page, info)
  await post('/camera/open', { driver: 'simulator', id: 'sim0' })
  for (const still of [false, true]) { // video first: a recording starts only with a picture there, and Still mode has none until Expose
    await put('/camera/manual-exposure', { enabled: still })
    await put('/camera/control', { id: 'exposure_us', value: still ? 2_000_000 : 5_000 })
    await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 400, format: 'ser' } })).text(), { timeout: 20_000 }).toContain('buffer_frames')
    await expect.poll(capture).toBe('sequence')
    await expect(page.getByTestId('ds-search-waits')).toHaveCount(still ? 0 : 1)
    await post('/capture/stop')
    await expect.poll(capture, { timeout: 30_000 }).toBe('idle')
  }
})
