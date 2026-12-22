import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The map panel's rail (ds.framing, ADR 0084, slice S2): docked at a PANEL width of 880 px, a sheet inside the panel below it, the Target tab, Add to list in the
// card's menu, no rail in Sequence, and the retired panel ds.target_card. Runs on the deep-sky server; the map itself is not needed.
const NOW = Math.floor(Date.now() / 1000)
const m31 = { id: 'dso:NGC 224', name: 'M 31', names: ['M 31', 'Andromeda Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.7123, dec_deg: 41.27, mag: 3.4, size_arcmin: [190, 60], pa_deg: 35, constellation: 'Andromeda', match: 'designation', copies_catalogue: false }
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const box = async (page: Page, id: string) => { const b = await page.getByTestId(id).boundingBox(); expect(b).not.toBeNull(); return b! }

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.route(/\/api\/sky\/objects(\?|\/)/, (r) => {
    const u = new URL(r.request().url())
    return u.pathname === '/api/sky/objects' ? json(r, 200, { objects: [m31] }) : json(r, 200, { object: m31, visibility: vis })
  })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

async function open(page: Page, info: { project: { name: string } }, ws = 'plan') {
  await page.goto(`/#/${ws}`)
  await expect(page.getByTestId('deepsky')).toBeVisible()
  if (info.project.name.includes('phone')) {
    await page.getByTestId('ds-nav-more').click()
    await page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' }).first().click()
  }
  await expect(page.getByTestId('ds-panelbox')).toBeVisible()
}
const pick = async (page: Page) => { await page.getByTestId('ds-search-input').fill('m31'); await page.getByTestId('ds-search-result').click() }

test('the rail docks at a panel width of 880 px and is a sheet below it; the map keeps its size in the sheet', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone is always a sheet')
  await open(page, info)
  // the panel's own width decides, not the window's
  for (const [w, rail] of [[879, 'sheet'], [880, 'dock'], [700, 'sheet'], [1000, 'dock']] as const) {
    await page.addStyleTag({ content: `.pf-body > .ds-panelbox { align-self: flex-start; width: ${w}px !important; }` })
    await expect(page.getByTestId('ds-panelbox')).toHaveAttribute('data-rail', rail)
    expect(Math.round((await box(page, 'ds-panelbox')).width)).toBe(w)
  }
  await page.addStyleTag({ content: '.pf-body > .ds-panelbox { width: 880px !important; }' })
  await expect(page.getByTestId('ds-rail')).toBeVisible()
  expect(Math.round((await box(page, 'ds-rail')).width)).toBe(344)
  expect(Math.round((await box(page, 'ds-map-plan')).width)).toBeGreaterThanOrEqual(536)
  await page.addStyleTag({ content: '.pf-body > .ds-panelbox { width: 879px !important; }' })
  await expect(page.getByTestId('ds-sheet')).toBeVisible()
  const map = await box(page, 'ds-map-plan')
  const handle = page.getByTestId('ds-sheet-handle')
  // the Plan tab is the one that opens with nothing selected, and it lifts the sheet to half
  await expect(page.getByTestId('ds-sheet')).toHaveAttribute('data-h', 'half')
  await handle.click(); await expect(page.getByTestId('ds-sheet')).toHaveAttribute('data-h', 'full')
  await handle.click(); await expect(page.getByTestId('ds-sheet')).toHaveAttribute('data-h', 'peek')
  await handle.click(); await expect(page.getByTestId('ds-sheet')).toHaveAttribute('data-h', 'half')
  expect(await box(page, 'ds-map-plan')).toEqual(map)
  // the sheet stays inside the panel
  const sheet = await box(page, 'ds-sheet'), panel = await box(page, 'ds-panelbox')
  expect(sheet.y + sheet.height).toBeLessThanOrEqual(panel.y + panel.height + 1)
})

for (const ws of ['plan', 'frame'] as const) {
  test(`a pick opens the Target tab with the object (${ws}), Add to list is in the card's menu, and ds.target_card is gone`, async ({ page }, info) => {
    await open(page, info, ws)
    await expect(page.locator('[data-panel="ds.target_card"]')).toHaveCount(0)
    await pick(page)
    // Frame opens on its Frame tab (a phone has no Frame tab); the Target tab is one press away
    if (ws === 'frame' && !info.project.name.includes('phone')) {
      await expect(page.getByTestId('ds-tab-frame').first()).toHaveAttribute('aria-selected', 'true')
      await page.getByTestId('ds-tab-target').first().click()
    }
    const card = page.getByTestId('ds-panelbox').getByTestId('sky-card')
    await expect(card).toContainText('M 31')
    await expect(page.getByTestId('ds-tab-target').first()).toHaveAttribute('aria-selected', 'true')
    if (info.project.name.includes('phone')) { await expect(page.getByTestId('sky-card-menu')).toHaveCount(0); return }
    await expect(page.getByTestId('plan-frame-target')).toHaveCount(0)
    await expect(card.getByRole('button', { name: 'Add to list' })).toHaveCount(0)
    await page.getByTestId('sky-card-menu').click()
    await expect(card.getByRole('button', { name: 'Add to list' })).toBeVisible()
  })
}

test('a phone gets the sheet, read only', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'a phone only')
  await open(page, info)
  await expect(page.getByTestId('ds-panelbox')).toHaveAttribute('data-rail', 'sheet')
  await expect(page.getByTestId('plan-add-to-plan')).toHaveCount(0)
})

test('the column starts hidden behind Column where the rail would not dock, and the button shows and hides it (a width rule)', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone has no column')
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, info)
  // Plan at 1280: the column (372) would leave the map panel under 880, so it starts hidden and the rail docks
  const col = page.getByTestId('ws-column')
  await expect(col).toHaveAttribute('aria-pressed', 'false')
  await expect(page.locator('.ws-right')).toHaveCount(0)
  await expect(page.getByTestId('ds-panelbox')).toHaveAttribute('data-rail', 'dock')
  // opening it gives the sheet (the panel is narrower), closing it docks the rail again
  await col.click()
  await expect(col).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator('.ws-right')).toHaveCount(1)
  await expect(page.getByTestId('ds-panelbox')).toHaveAttribute('data-rail', 'sheet')
  await col.click()
  await expect(page.getByTestId('ds-panelbox')).toHaveAttribute('data-rail', 'dock')
  // a wide window keeps the column (the panel stays 880 px or more)
  await page.setViewportSize({ width: 1920, height: 1000 })
  await page.goto('/#/frame')
  await expect(page.getByTestId('ds-panelbox')).toBeVisible()
  await expect(page.getByTestId('ws-column')).toHaveAttribute('aria-pressed', 'true')
  await expect(page.getByTestId('ds-panelbox')).toHaveAttribute('data-rail', 'dock')
  // Sequence has no rail and keeps its column whatever the width
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/#/sequence')
  await expect(page.getByTestId('ws-column')).toHaveCount(0)
  await expect(page.locator('.ws-right')).toHaveCount(1)
})
