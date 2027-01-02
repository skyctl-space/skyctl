import { expect, Page, Route, test } from '@playwright/test'
import { listView } from './equipment-list'
import { resetSimulators } from './reset'

// The clear bugs of the UI review of 2026-12-23 and the owner's answers of that day, on the deep-sky server (the map itself is not needed).
const NOW = Math.floor(Date.now() / 1000)
const star = { id: 'star:71683', name: 'Rigil Kentaurus', names: ['Rigil Kentaurus'], kind: 'star', group: 'star', source: 'catalogue', epoch: 'j2000', ra_hours: 14.66, dec_deg: -60.8, mag: 0, match: 'name', copies_catalogue: false }
const curve = Array.from({ length: 25 }, (_, i) => [NOW + i * 1800, i < 18 ? 0 : (i - 18) * 3])
const vis = { site: { lat_deg: 10, lon_deg: -84 }, t: NOW, limit_deg: 30, now: { alt_deg: 12, az_deg: 180, above_limit: false }, state: 'never_rises', rise: null, transit: NOW + 7200, set: null, transit_alt_deg: 19, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 136 }, curve, dark_windows: [] }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const isPhone = (name: string) => name.includes('phone')

test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 10, longitude: -84 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.route(/\/api\/sky\/objects(\?|\/)/, (r) => {
    const u = new URL(r.request().url())
    if (u.pathname === '/api/sky/objects') return json(r, 200, { objects: [star] })
    if (u.pathname.includes('bad')) return json(r, 400, { error: 'an object id starts with dso:, star:, body: or user:', key: 'error.sky.bad_id' })
    return json(r, 200, { object: star, visibility: vis })
  })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

async function plan(page: Page) {
  await page.goto('/#/plan')
  await page.getByTestId('targets-view-sky').click()
  await expect(page.getByTestId('ds-map-plan')).toBeVisible()
}
const pick = async (page: Page) => { await page.getByTestId('ds-search-input').fill('rigil'); await page.getByTestId('ds-search-result').click() }

test('a phone has no sky map: no More entry, and a sky link lands on the status with a line that says where the map is', async ({ page }, info) => {
  test.skip(!isPhone(info.project.name), 'a phone only')
  await page.goto('/#sky/star%3A71683')
  await expect(page.getByTestId('phone-status')).toBeVisible()
  await expect(page.getByTestId('ps-map-elsewhere')).toHaveText('The sky map is on a tablet or a laptop.')
  await expect(page.getByTestId('ds-map-plan')).toHaveCount(0)
  await page.getByTestId('ds-nav-more').click()
  await expect(page.getByTestId('phone-more')).toBeVisible()
  await expect(page.getByTestId('phone-more').getByRole('button', { name: 'Targets' })).toHaveCount(0)
})

test('a star that stays under the limit says "never above", Go to stays pressable, and the run bar has the one filled button', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'no planning screens on a phone')
  await plan(page)
  await pick(page)
  await expect(page.getByTestId('object-facts')).toContainText('never above 30°')
  await page.getByTestId('object-more').locator('summary').click()
  await expect(page.getByTestId('object-more').getByTestId('sky-goto')).toBeVisible()
  await expect(page.getByTestId('plan-add-to-plan')).not.toHaveClass(/primary/)
  await expect(page.locator('button.primary:visible')).toHaveCount(1)
})

test('a greyed Go to keeps its dashed border in the red theme', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'no map on a phone')
  await page.request.post('/api/mount/disconnect')
  await plan(page)
  await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'red'))
  await pick(page)
  await page.getByTestId('object-more').locator('summary').click()
  const go = page.getByTestId('sky-goto')
  await expect(go).toHaveAttribute('aria-disabled', 'true')
  await expect(go).toHaveCSS('border-top-style', 'dashed')
})

test('the altitude chart is drawn one unit a pixel, so its numbers are not stretched', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'no map on a phone')
  await page.setViewportSize({ width: 820, height: 1180 })
  await plan(page)
  await pick(page)
  const svg = page.getByTestId('plan-curve').locator('svg')
  await expect.poll(async () => svg.evaluate((e) => Math.abs(e.getBoundingClientRect().width - Number(e.getAttribute('viewBox')!.split(' ')[2])))).toBeLessThanOrEqual(1)
  expect((await svg.boundingBox())!.width).toBeGreaterThan(400)
})

test('a bad sky link says the object is unknown, never the server\'s own words', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'no map on a phone')
  await page.goto('/#sky/bad')
  await expect(page.getByTestId('sky-notfound')).toBeVisible()
  await expect(page.getByTestId('deepsky')).not.toContainText('starts with dso:')
})

test('Dismiss can be read in the daylight theme', async ({ page }) => {
  const ratios = await page.evaluate(() => {
    document.documentElement.setAttribute('data-theme', 'day')
    const lum = (c: string) => { const [r, g, b] = c.match(/[\d.]+/g)!.map(Number).map((v) => v / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b }
    return ['warn', 'bad'].map((tone) => {
      const bar = document.createElement('footer'); bar.className = `sbar ${tone}`
      const b = document.createElement('button'); b.className = 'sbar-dismiss'; b.textContent = 'Dismiss'
      bar.append(b); document.body.append(bar)
      const a = lum(getComputedStyle(b).color), back = lum(getComputedStyle(bar).backgroundColor)
      bar.remove()
      return (Math.max(a, back) + 0.05) / (Math.min(a, back) + 0.05)
    })
  })
  for (const r of ratios) expect(r).toBeGreaterThan(4.5)
})

test('the plans are read once when the page loads, however many panels want them', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'the Plan panels')
  let reads = 0
  page.on('request', (r) => { if (r.method() === 'GET' && new URL(r.url()).pathname === '/api/plans') reads++ })
  await plan(page)
  await expect(page.getByTestId('night-picker')).toBeVisible()
  await page.waitForLoadState('networkidle')
  expect(reads).toBeLessThanOrEqual(2)
})

test('the Logs lanes mark what the story tells', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'a phone has the sentences only')
  await page.request.post('/api/focuser/close')
  const found = await (await page.request.get('/api/focusers')).json()
  await page.request.post('/api/focuser/open', { data: { driver: found[0].driver, id: found[0].id } })
  await page.goto('/#/logs')
  await expect(page.getByTestId('logs-timeline').locator('[data-lane="focus"]').getByTestId('logs-mark').first()).toBeAttached()
  await page.request.post('/api/focuser/close')
})

test('a simulated camera is not offered until Show simulators is ticked', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'read only on a phone')
  await page.request.post('/api/camera/close')
  await page.request.post('/api/mount/disconnect')
  await page.request.put('/api/ui', { data: { key: 'ui.show_simulators', value: false } })
  await page.route('**/api/cameras', (r) => json(r, 200, [{ driver: 'asi', id: '0', name: 'ZWO ASI2600MM Pro' }, { driver: 'simulator', id: 'sim0', name: 'Simulated solar camera' }]))
  await page.goto('/#/equipment')
  // the page read the setting when it loaded (ticked, by resetSimulators): a hash change does not load it again
  await page.reload()
  await page.getByTestId('eq-row-camera').click()
  const p = page.locator('[data-panel="ds.device_inspector"]')
  await expect(p.getByRole('button', { name: /ASI2600MM/ })).toBeVisible()
  await expect(p.getByRole('button', { name: /Simulated/ })).toHaveCount(0)
  await p.locator('#ds-sim-camera').check()
  await expect(p.getByRole('button', { name: /Simulated/ })).toBeVisible()
  await page.request.put('/api/ui', { data: { key: 'ui.show_simulators', value: true } })
})

/** A stand-in for the sky map's component: the element the page drives, drawing nothing (the real one is not in the repository). */
const STAND_IN = `export class SkyViewElement extends HTMLElement {
  static observedAttributes = ['pack-base']
  ready = Promise.resolve()
  layers = {}
  layerDefs = []
  attributeChangedCallback() { setTimeout(() => this.dispatchEvent(new CustomEvent('sky-pack')), 0) }
  getView() { return { ra_deg: 0, dec_deg: 0, fov_deg: 30 } }
  hostPosition() { return null }
  selectHostId() {}
}
customElements.define('sky-view', SkyViewElement)`

test('on the drawn map: a tap the box has no card for selects nothing, the greyed Frame button says why, and no deep pack is asked for', async ({ page }, info) => {
  test.skip(isPhone(info.project.name), 'no map on a phone')
  await page.request.post('/api/camera/close')
  await page.route('**/api/sky/setup', (r) => json(r, 200, { pack: { state: 'ready', version: '2026.12.1' }, deep: { state: 'missing' } }))
  await page.route('**/sky/skyview/*/sky-view.js', (r) => r.fulfill({ contentType: 'text/javascript', body: STAND_IN }))
  await page.route(/\/api\/sky\/objects\/star%3A999/, (r) => json(r, 404, { error: 'no such object', key: 'error.sky.no_such_object' }))
  const asked: string[] = []
  page.on('request', (r) => { if (r.url().includes('/sky/deep/')) asked.push(r.url()) })
  await plan(page)
  await expect(page.getByTestId('sky-frame-why')).toHaveText('Frame needs a camera and the optics')
  await expect(page.getByTestId('sky-frame')).toBeDisabled()
  const tap = (id: string) => page.locator('sky-view').evaluate((e, host_id) => e.dispatchEvent(new CustomEvent('sky-tap', { detail: { host_id } })), id)
  const refused = page.waitForResponse((r) => r.url().includes('star%3A999'))
  await tap('star:999')
  await refused
  await expect(page.getByTestId('sky-notfound')).toHaveCount(0)
  await expect(page.getByTestId('object-name')).toHaveCount(0)
  await tap(star.id)
  await expect(page.getByTestId('object-name')).toContainText('Rigil Kentaurus')
  expect(asked).toEqual([])
})
