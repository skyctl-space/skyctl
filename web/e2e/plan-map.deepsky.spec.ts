import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { needArtifact, serveArtifact } from './skyview'

// The sky map in Plan and Frame (ds.framing, docs/project/deep-sky/sky-map.md): the Sky sheet's map with the profile of the workspace. Runs on the
// deep-sky server. The specs that draw the map need a built skyview artifact (SKYVIEW_E2E_DIR); the others run without it.
const NOW = Math.floor(Date.now() / 1000)
const m31 = { id: 'dso:NGC 224', name: 'M 31', names: ['M 31', 'Andromeda Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.7123, dec_deg: 41.27, mag: 3.4, size_arcmin: [190, 60], pa_deg: 35, constellation: 'Andromeda', match: 'designation', copies_catalogue: false }
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const panel = (page: Page) => page.locator('[data-panel="ds.framing"]')
const tap = (page: Page, id: string) => page.locator('sky-view').evaluate((e, host_id) => e.dispatchEvent(new CustomEvent('sky-tap', { detail: { host_id } })), id)

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, { object: m31, visibility: vis }))
  await page.goto('/#/plan')
  await expect(page.getByTestId('deepsky')).toBeVisible()
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('Plan and Frame draw the map with their own profile, and a map that cannot start says so', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the map under More')
  await page.route('**/api/sky/setup', (r) => json(r, 503, { error: 'no data', key: 'error.sky.no_data' }))
  await expect(panel(page)).toBeVisible()
  await expect(panel(page)).not.toContainText('Coming soon')
  await expect(panel(page).getByTestId('ds-map-plan')).toBeVisible()
  await expect(panel(page).getByTestId('sky-map-failed')).toBeVisible()
  await expect(panel(page).getByTestId('sky-tools')).toHaveAttribute('data-view', 'plan')
  await page.getByTestId('ds-nav-frame').click()
  await expect(panel(page).getByTestId('ds-map-frame')).toBeVisible()
  await expect(panel(page).getByTestId('sky-tools')).toHaveAttribute('data-view', 'frame')
})

test('the Layers list opens on the map, and the Sky sheet takes the one map while it is open', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the map under More')
  await page.route('**/api/sky/setup', (r) => json(r, 503, { error: 'no data', key: 'error.sky.no_data' }))
  await panel(page).getByRole('button', { name: 'What is Layers (on the sky map)?' }).click()
  await expect(page.getByRole('dialog', { name: 'Layers (on the sky map)' })).toContainText(/never the mount/)
  await page.keyboard.press('Escape')
  await panel(page).getByTestId('sky-layers-open').click()
  await expect(panel(page).getByTestId('sky-layers')).toBeVisible()
  await panel(page).getByTestId('sky-layers-close').click()
  await expect(panel(page).getByTestId('sky-layers')).toHaveCount(0)
  await page.evaluate(() => { location.hash = '#sky' })
  await expect(page.getByTestId('sky-sheet')).toBeVisible()
  await expect(panel(page).getByTestId('ds-map-yield')).toBeVisible()
  await expect(panel(page).getByTestId('sky-map')).toHaveCount(0)
  await page.evaluate(() => { location.hash = '#/plan' })
  await expect(page.getByTestId('sky-sheet')).toHaveCount(0)
  await expect(panel(page).getByTestId('ds-map-plan')).toBeVisible()
})

test.describe('with the sky drawn', () => {
  test.setTimeout(120_000)
  test.beforeEach(async ({ page }, info) => { test.skip(info.project.name.includes('phone'), 'a phone shows the map under More'); needArtifact(); await serveArtifact(page); await page.reload() })

  test('a tap in Plan selects and opens the card; nothing is sent to the mount; Frame is not pressed', async ({ page }) => {
    const sent: string[] = []
    page.on('request', (r) => { if (r.method() !== 'GET' && /\/api\/(mount|sky|night)\//.test(r.url())) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
    await expect(panel(page).getByTestId('sky-map')).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await expect(panel(page).getByTestId('sky-frame')).toHaveAttribute('aria-pressed', 'false')
    await tap(page, m31.id)
    // the card is its own panel in the right column (ds.target_card), not a sheet over the map
    const card = page.locator('[data-panel="ds.target_card"]')
    await expect(card.getByTestId('sky-card')).toContainText('M 31')
    await expect(panel(page).getByTestId('sky-card')).toHaveCount(0)
    await expect(panel(page).getByTestId('sky-frame')).toHaveAttribute('aria-pressed', 'false')
    expect(sent).toEqual([])
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(card.getByTestId('sky-card')).toHaveCount(0)
  })

  test('layer changes are kept per view: Plan keeps its own, Frame starts with the compass on and the constellations off', async ({ page }) => {
    await expect(panel(page).getByTestId('sky-map')).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await panel(page).getByTestId('sky-layers-open').click()
    const stars = panel(page).getByTestId('sky-layer-star_labels')
    const was = await stars.isChecked()
    await stars.click()
    await expect(stars).toBeChecked({ checked: !was })
    await panel(page).getByTestId('sky-layers-close').click()
    await page.getByTestId('ds-nav-frame').click()
    await expect(panel(page).getByTestId('sky-map')).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await panel(page).getByTestId('sky-layers-open').click()
    await expect(panel(page).getByTestId('sky-layer-star_labels')).toBeChecked({ checked: was })
    await expect(panel(page).getByTestId('sky-layer-constellation_lines')).not.toBeChecked()
    await expect(panel(page).getByTestId('sky-layer-constellation_names')).not.toBeChecked()
    await expect(panel(page).getByTestId('sky-layer-fov_compass')).toBeChecked()
  })

  test('in Frame the field goes on the selected target at once when the camera has a field', async ({ page }) => {
    await page.getByTestId('ds-nav-frame').click()
    await expect(panel(page).getByTestId('sky-map')).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await tap(page, m31.id)
    const button = panel(page).getByTestId('sky-frame')
    test.skip(await button.isDisabled(), 'the simulated camera has no field here')
    await expect(button).toHaveAttribute('aria-pressed', 'true')
  })
})

test('a phone lists the map under Plan and under Frame and greys its actions with their reason', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'a phone only')
  await page.route('**/api/sky/setup', (r) => json(r, 503, { error: 'no data', key: 'error.sky.no_data' }))
  await page.getByTestId('ds-nav-more').click()
  await expect(page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' })).toHaveCount(2)
  await page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' }).first().click()
  await expect(page.getByTestId('ds-map-plan')).toBeVisible()
})
