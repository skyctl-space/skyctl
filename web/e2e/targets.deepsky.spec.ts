import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { activePlan, clearPlans, makeObject, planWithTargets } from './plan-target'
import { needArtifact, serveArtifact } from './skyview'

// Targets (the planning screens approved 2026-12-23, docs/project/deep-sky/planning/): the list on tonight's time axis (the default) or the sky, remembered
// per device, the object card beside it, Add to the night and Frame it. Runs on the deep-sky server against the simulators; the sky's read routes are
// answered by the test (the simulators have no sky pack).
const NOW = Math.floor(Date.now() / 1000)
const curve = Array.from({ length: 25 }, (_, i) => [NOW - 6 * 3600 + i * 1800, 55])
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, curve, dark_windows: [{ start: NOW - 3600, end: NOW + 4 * 3600 }], now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const at = (t: number) => ({ t, t_utc: '', t_local: '21:00' })
const lim = { state: 'crosses', dusk: at(NOW - 3600), dawn: at(NOW + 4 * 3600) }
const night = { date: '2026-12-23', window: { start: at(NOW - 5 * 3600), end: at(NOW + 6 * 3600) }, twilight: { sunset: lim, civil: lim, nautical: lim, astronomical: lim }, dark: [{ start: at(NOW - 3600), end: at(NOW + 4 * 3600) }], moon: { illuminated: 0.99, phase: 'full', waxing: false, up: [] } }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const obj = (id: string, name: string) => ({ id, name, names: [name, `${name} alias`], kind: 'nebula', group: 'dso', source: 'user', epoch: 'j2000', ra_hours: 5.588, dec_deg: -5.39, mag: 4, size_arcmin: [85, 60], pa_deg: 35, constellation: 'Orion', match: 'designation', copies_catalogue: false })
let flame = obj('user:x', 'Flame'), horse = obj('user:y', 'Horse')

async function open(page: Page, hash = '#/plan') {
  await page.goto(`/${hash}`)
  await expect(page.getByTestId('deepsky')).toBeVisible()
}

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone') && !/phone/i.test(info.title), 'the phone has no planning screens: see the phone test')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  flame = obj(await makeObject(page, 'Flame'), 'Flame'); horse = obj(await makeObject(page, 'Horse', 86, -2), 'Horse')
  const all = [flame, horse]
  await page.route('**/api/sky/night**', (r) => json(r, 200, night))
  await page.route('**/api/sky/tonight**', (r) => json(r, 200, { site: { lat_deg: 40, lon_deg: -105 }, objects: all.map((o) => ({ id: o.id, name: o.name, kind: o.kind, mag: 4, best_time: NOW, max_alt_deg: 60, hours_above: 5, meets: true, moon_separation_deg: 95, warning: null })) }))
  await page.route(/\/api\/sky\/objects(\?|\/)/, (r) => {
    const u = new URL(r.request().url())
    if (u.pathname === '/api/sky/objects') return json(r, 200, { objects: all })
    const o = all.find((x) => decodeURIComponent(u.pathname).endsWith(x.id)) ?? flame
    return json(r, 200, { object: o, visibility: vis })
  })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await clearPlans(page)
  await page.evaluate(() => localStorage.clear()).catch(() => {})
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('the rail reads Targets, Frame and Night, and Targets opens on the list with the candidates on the night axis', async ({ page }) => {
  await open(page)
  await expect(page.getByRole('navigation').first()).toContainText(/Targets[\s\S]*Frame[\s\S]*Night[\s\S]*Monitor/)
  await expect(page.getByTestId('targets-list')).toBeVisible()
  await expect(page.getByTestId('targets-row')).toHaveCount(2)
  await expect(page.getByTestId('targets-free-time')).toContainText('free')
  // the first candidate is on the card, and nothing was written or moved by looking
  await expect(page.getByTestId('object-name')).toContainText('Flame')
  expect(((await (await page.request.get('/api/plans')).json()).plans ?? []).length).toBe(0)
})

test('Add to the night is one request with Undo; the card then offers Edit in Night', async ({ page }) => {
  await open(page)
  await page.getByTestId('targets-row').nth(1).click()
  await expect(page.getByTestId('object-name')).toContainText('Horse')
  await page.getByTestId('plan-add-to-plan').click()
  await expect.poll(async () => (await activePlan(page))?.form.targets.map((x: { object: { id: string } }) => x.object.id)).toEqual([horse.id])
  await expect(page.getByTestId('plan-card-position')).toContainText('1')
  await expect(page.getByTestId('plan-edit-seq')).toBeVisible()
  await page.getByTestId('plan-edit-seq').click()
  await expect(page).toHaveURL(/#\/sequence$/)
})

test('a search pick only selects, and / focuses the field', async ({ page }) => {
  await open(page)
  await expect(page.getByTestId('targets-list')).toBeVisible()
  await page.keyboard.press('/')
  await expect(page.getByTestId('ds-search-input')).toBeFocused()
  await page.getByTestId('ds-search-input').fill('horse')
  await page.getByTestId('ds-search-result').nth(1).click()
  await expect(page.getByTestId('object-name')).toContainText('Horse')
  await expect(page.getByTestId('ds-search-input')).toHaveValue('')
  expect(((await (await page.request.get('/api/plans')).json()).plans ?? []).length).toBe(0)
})

test('Sky is one tap away, remembered on this device, and List comes back', async ({ page }) => {
  await open(page)
  await page.getByTestId('targets-view-sky').click()
  await expect(page.getByTestId('ds-map-plan')).toBeVisible()
  await expect(page.getByTestId('targets-list')).toHaveCount(0)
  await expect(page.getByTestId('object-name')).toBeVisible()
  await page.reload()
  await expect(page.getByTestId('ds-map-plan')).toBeVisible()
  await page.getByTestId('targets-view-list').click()
  await expect(page.getByTestId('targets-list')).toBeVisible()
})

test('Fits the free time leaves out what has no room beside the night', async ({ page }) => {
  await planWithTargets(page, ['Full'])
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (r) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(r.request().url())![1]
    const plan = await (await page.request.get(`/api/plans/${id}`)).json()
    await json(r, 200, { plan_id: id, rev: plan.rev, night: null, blocking: [], warnings: [], timeline: [], dark: null, sky_checked: true, sky_note: null, totals: { targets: 1, frames: 1, exposure_s: 1 },
      targets: [{ id: plan.form.targets[0].id, number: 1, status: 'imaged', reason: null, start: at(NOW - 3600), end: at(NOW + 4 * 3600), frames_done: 0, frames_total: 1 }] })
  })
  await open(page)
  await expect(page.getByTestId('targets-free-time')).toHaveText('full')
  await page.getByTestId('targets-chip-free').click()
  await expect(page.getByTestId('targets-none-free')).toBeVisible()
  await expect(page.getByTestId('targets-row')).toHaveCount(0)
})

test('an old #sky link and the old #/plan and #/sequence links keep working', async ({ page }) => {
  await open(page, `#sky/${encodeURIComponent(horse.id)}`)
  await expect(page).toHaveURL(/#\/plan$/)
  await expect(page.getByTestId('object-name')).toContainText('Horse')
  await open(page, '#/sequence')
  await expect(page.locator('[data-panel="ds.sequence_tree"]')).toBeVisible()
})

test('the sky draws the real map with the night\'s targets as numbered markers', async ({ page }) => {
  needArtifact()
  await planWithTargets(page, ['First', 'Second'])
  await serveArtifact(page)
  await open(page)
  await page.getByTestId('targets-view-sky').click()
  const map = page.getByTestId('ds-map-plan').getByTestId('sky-map')
  await expect(map).toHaveAttribute('data-state', 'ready', { timeout: 20_000 })
  await expect(map).toHaveAttribute('data-markers', /"1 First"/)
  await expect(map).toHaveAttribute('data-markers', /"2 Second"/)
})

test('a phone has no planning screens: the status page stays', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await page.goto('/#/plan')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect(page.getByTestId('targets-list')).toHaveCount(0)
  await expect(page.getByTestId('ds-map-plan')).toHaveCount(0)
})

test('with the site\'s sky set, the ranking line names it and a row the sky pushed down says "faint, <sky>"', async ({ page }) => {
  const rows = [flame, horse].map((o, i) => ({ id: o.id, name: o.name, kind: o.kind, mag: 4, best_time: NOW, max_alt_deg: 60, hours_above: 5, meets: true, moon_separation_deg: 95, warning: null, sky_penalty: i === 0 ? 0.1 : 0.7 }))
  await page.route('**/api/sky/tonight**', (r) => json(r, 200, { site: { lat_deg: 40, lon_deg: -105 }, params: { sky: { level: 'suburb', sqm: null, sky_mag_arcsec2: 19.5 } }, objects: rows }))
  await open(page, '#/plan')
  await expect(page.getByTestId('targets-ranking')).toContainText('suburb sky')
  const scores = page.getByTestId('targets-row').getByTestId('targets-score')
  await expect(scores.filter({ hasText: 'faint, suburb' })).toHaveCount(1)
  await expect(page.getByTestId('targets-row').filter({ hasText: 'Flame' }).getByTestId('targets-score')).not.toContainText('faint')
  // a meter reading is named by its number
  await page.route('**/api/sky/tonight**', (r) => json(r, 200, { site: { lat_deg: 40, lon_deg: -105 }, params: { sky: { level: 'dark', sqm: 20.4, sky_mag_arcsec2: 20.4 } }, objects: rows }))
  await page.reload()
  await expect(page.getByTestId('targets-ranking')).toContainText('SQM 20.4')
})
