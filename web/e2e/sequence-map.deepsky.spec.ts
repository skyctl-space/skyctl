import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { needArtifact, serveArtifact } from './skyview'

// The Sequence workspace, layout A (docs/project/deep-sky/sky-map.md, sequencer.md, shell.md): the sky map is the main area, the plan is a tabbed column on
// the right, Run state under the tabs, Map only with its foot bar, the column's width range. Runs on the deep-sky server; a laptop (fine pointer) and a
// tablet (touch) are two viewports of the one test. The specs that draw the map need a built skyview artifact (SKYVIEW_E2E_DIR).
const TABLET = { width: 1180, height: 820 }
const LAPTOP = { width: 1440, height: 900 }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const NOW = Math.floor(Date.now() / 1000)
const m31 = { id: 'dso:NGC 224', name: 'M 31', names: ['M 31'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.7123, dec_deg: 41.27, mag: 3.4, size_arcmin: [190, 60], pa_deg: 35, constellation: 'Andromeda', match: 'designation', copies_catalogue: false }
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const box = async (page: Page, sel: string) => (await page.locator(sel).first().boundingBox())!

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'there is no Sequence on a phone')
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, { object: m31, visibility: vis }))
  await page.goto('/#/sequence')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect(panel(page, 'framing')).toBeVisible()
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.evaluate(() => new Promise<void>((ok) => { const r = indexedDB.open('skyctl'); r.onsuccess = () => { const tx = r.result.transaction('device', 'readwrite'); tx.objectStore('device').delete('layouts'); tx.oncomplete = () => { r.result.close(); ok() } } }))
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done' } })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const menu = async (page: Page, id: string, item: string) => {
  await panel(page, id).getByRole('button', { name: /^Menu of/ }).click()
  await page.getByTestId(`pm-${item}`).click()
}
const columnWidth = async (page: Page) => Math.round((await box(page, '.ws-right')).width)
const mapShare = async (page: Page) => (await box(page, '[data-slot=main]')).width / (await box(page, '.area')).width

test('layout A: the map is the main area; the tabs are Target form, Sequence tree, Inspector, Dry run, Tonight; Run state under them; Flip a strip', async ({ page }) => {
  await expect(page.locator('[data-slot=main] [data-panel="ds.framing"]')).toBeVisible()
  const right = page.locator('[data-slot=right]')
  await expect(right.getByRole('tab')).toHaveText(['Target form', 'Sequence tree', 'Inspector', 'Dry run', 'Tonight timeline'])
  await expect(panel(page, 'target_form')).toBeVisible()
  const order = await right.locator('> [data-panel]').evaluateAll((els) => els.map((e) => e.getAttribute('data-panel')))
  expect(order).toEqual(['ds.target_form', 'ds.run_state', 'ds.flip', ...(page.viewportSize()!.width >= 1280 ? ['ds.decision_log'] : [])])
  await expect(panel(page, 'flip')).toHaveClass(/strip/)
  await expect(page.getByTestId('ds-stop-motion')).toBeVisible()
  // the tab is remembered with the layout
  await right.getByRole('tab', { name: 'Inspector' }).click()
  await expect(panel(page, 'inspector')).toBeVisible()
  await page.getByTestId('ds-nav-monitor').click()
  await page.getByTestId('ds-nav-sequence').click()
  await expect(panel(page, 'inspector')).toBeVisible()
  // a laptop also has the Decision log as a strip; a tablet brings it back from a menu
  await expect(panel(page, 'decision_log')).toHaveCount(page.viewportSize()!.width >= 1280 ? 1 : 0)
})

test('the column keeps the map over 60 percent of the width at the default and at the widest, on a tablet and on a laptop', async ({ page }) => {
  for (const [size, def, max] of [[TABLET, 384, 420], [LAPTOP, 372, 520]] as const) {
    await page.setViewportSize(size)
    await expect.poll(() => columnWidth(page)).toBe(def)
    expect(await mapShare(page)).toBeGreaterThanOrEqual(0.6)
    for (let i = 0; i < 12; i++) await menu(page, 'target_form', 'wider')
    await expect.poll(() => columnWidth(page)).toBe(max)
    expect(await mapShare(page)).toBeGreaterThanOrEqual(0.6)
    for (let i = 0; i < 16; i++) await menu(page, 'target_form', 'narrower')
    await expect.poll(() => columnWidth(page)).toBe(300)
    await menu(page, 'target_form', 'reset-width')
    await expect.poll(() => columnWidth(page)).toBe(def)
  }
})

test('the edge answers the arrow keys, and the width is kept per size class', async ({ page }) => {
  await page.setViewportSize(TABLET)
  await expect.poll(() => columnWidth(page)).toBe(384)
  const edge = page.getByTestId('ws-resize')
  await edge.focus()
  await page.keyboard.press('ArrowLeft')
  await expect.poll(() => columnWidth(page)).toBe(408)
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('ArrowLeft')
  await expect.poll(() => columnWidth(page)).toBe(420)
  await page.setViewportSize(LAPTOP)
  await expect.poll(() => columnWidth(page)).toBe(372)
  await page.setViewportSize(TABLET)
  await expect.poll(() => columnWidth(page)).toBe(420)
})

test('Map only hides the column, keeps Stop motion and Pause in a foot bar, and comes back on the same tab; it is kept per size class', async ({ page }) => {
  await page.setViewportSize(TABLET)
  const right = page.locator('[data-slot=right]')
  await right.getByRole('tab', { name: 'Dry run' }).click()
  await expect(page.getByRole('button', { name: 'Map only', exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'What is Map only?' }).click()
  await expect(page.getByRole('dialog', { name: 'Map only' })).toContainText(/takes the whole width/)
  await page.keyboard.press('Escape')
  await page.getByTestId('ws-map-only').click()
  await expect(page.locator('[data-slot=right]')).toHaveCount(0)
  await expect.poll(async () => (await box(page, '[data-slot=main]')).width / (await box(page, '.area')).width).toBeGreaterThan(0.95)
  const foot = page.getByTestId('ws-foot')
  await expect(foot).toBeVisible()
  expect((await foot.boundingBox())!.height).toBeGreaterThanOrEqual(48)
  await expect(page.getByTestId('ds-foot-text')).toBeVisible()
  await expect(page.getByTestId('ds-foot-pause')).toBeVisible()
  const sent = page.waitForRequest((r) => r.url().endsWith('/api/mount/stop') && r.method() === 'POST')
  await page.getByTestId('ds-foot-stop-motion').click()
  await sent
  // another size class has its own state
  await page.setViewportSize(LAPTOP)
  await expect(page.getByTestId('ws-foot')).toHaveCount(0)
  await expect(page.locator('[data-slot=right]')).toBeVisible()
  await page.setViewportSize(TABLET)
  await expect(page.getByTestId('ws-foot')).toBeVisible()
  // it never changes by itself, and Show plan puts the column back on the tab it had
  await page.getByTestId('ws-show-plan').click()
  await expect(page.getByTestId('ws-foot')).toHaveCount(0)
  await expect(panel(page, 'dry_run')).toBeVisible()
  // the menu has the same entry
  await menu(page, 'dry_run', 'map-only')
  await expect(page.getByTestId('ws-foot')).toBeVisible()
  await page.getByTestId('ws-show-plan').click()
})

test('the Map only choice survives a reload', async ({ page }) => {
  await page.getByTestId('ws-map-only').click()
  await expect(page.getByTestId('ws-foot')).toBeVisible()
  await expect.poll(() => page.evaluate(() => new Promise<string>((ok) => {
    const open = indexedDB.open('skyctl')
    open.onsuccess = () => { const get = open.result.transaction('device').objectStore('device').get('layouts'); get.onsuccess = () => { open.result.close(); ok(JSON.stringify(get.result ?? null)) } }
  }))).toContain('mapOnly')
  await page.reload()
  await expect(page.getByTestId('ws-foot')).toBeVisible()
  await page.getByTestId('ws-show-plan').click()
})

test('Run state has no recovery to show when the box found no cut run', async ({ page }) => {
  await expect(page.getByTestId('ds-recovery-soon')).toHaveCount(0)
  await expect(page.getByTestId('run-recovery')).toHaveCount(0)
})

test.describe('with the sky drawn', () => {
  test.setTimeout(120_000)
  test.beforeEach(async ({ page }) => { needArtifact(); await serveArtifact(page); await page.reload() })
  const tap = (page: Page, id: string) => page.locator('sky-view').evaluate((e, host_id) => e.dispatchEvent(new CustomEvent('sky-tap', { detail: { host_id } })), id)

  test('the Sequence profile: no Frame button, objects and labels off, the Moon and the meridian on', async ({ page }) => {
    const map = panel(page, 'framing')
    await expect(map.getByTestId('sky-map')).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await expect(map.getByTestId('sky-frame')).toHaveCount(0)
    await map.getByTestId('sky-layers-open').click()
    for (const [id, on] of [['deep_sky_objects', false], ['deep_sky_labels', false], ['constellation_lines', false], ['star_labels', false], ['planets', true], ['meridian', true]] as const) {
      await expect(map.getByTestId(`sky-layer-${id}`), id).toBeChecked({ checked: on })
    }
  })

  test('a tap names the object with Open in Plan, sends nothing to the mount and offers no Go to; Open in Plan selects it there', async ({ page }) => {
    const sent: string[] = []
    page.on('request', (r) => { if (r.method() !== 'GET' && /\/api\/(mount|sky|night|goto)/.test(r.url())) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
    await expect(panel(page, 'framing').getByTestId('sky-map')).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await tap(page, m31.id)
    const chip = page.getByTestId('ds-map-tap')
    await expect(chip).toContainText('M 31')
    await expect(page.getByTestId('sky-card')).toHaveCount(0)
    await expect(page.getByRole('button', { name: /Go there now|Go to/ })).toHaveCount(0)
    expect(sent).toEqual([])
    await page.getByTestId('ds-map-open-plan').click()
    await expect(page.getByTestId('ds-map-plan')).toBeVisible()
    await expect(page.getByTestId('sky-card')).toContainText('M 31')
    expect(sent).toEqual([])
  })
})
