import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { listView } from './equipment-list'

// Nothing is clipped on the deep-sky screen (L5, group 2): the rail's words fit in English, French and Spanish, Settings uses the window's height and
// opens on its first section, the Optics card shows its last row, and the Calibration library's three steps read in the side column. Simulators only.
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })

test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await put(page, '/box', { mode: 'deepsky' })
})
test.afterEach(async ({ page }) => {
  await post(page, '/camera/close')
  await put(page, '/box', { mode: 'solar' })
})

for (const lang of ['en', 'fr', 'es']) {
  test(`the rail's words fit the rail in ${lang}, also in a wide fallback font`, async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'a phone shows icons only')
    await page.addInitScript((l) => localStorage.setItem('rf-lang', l), lang)
    await page.setViewportSize({ width: 1463, height: 812 })
    await page.goto('/#/plan')
    // only the hash changed since the beforeEach: the language is read when the page loads
    await page.reload()
    await expect(page.getByTestId('deepsky')).toBeVisible()
    await expect(page.locator('html')).toHaveAttribute('lang', lang)
    await page.addStyleTag({ content: '.ds { font-family: Verdana, "DejaVu Sans", sans-serif !important }' })
    const rail = page.locator('.rail')
    const railBox = (await rail.boundingBox())!
    const items = page.locator('.rail .nav-item')
    expect(await items.count()).toBeGreaterThanOrEqual(6)
    for (const item of await items.all()) {
      const w = await item.locator('span').evaluate((s) => ({ scroll: s.scrollWidth, client: s.clientWidth, text: s.textContent }))
      expect(w.scroll, `"${w.text}" is cut off`).toBeLessThanOrEqual(w.client)
      const b = (await item.boundingBox())!
      expect(b.x + b.width).toBeLessThanOrEqual(railBox.x + railBox.width + 0.5)
    }
  })
}

test('Settings opens on its first section, however the last visit ended, and a deep link still names its own', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone opens the list')
  await page.addInitScript(() => localStorage.setItem('rf-settings-last', 'help'))
  await page.setViewportSize({ width: 1463, height: 812 })
  await page.goto('/#/plan')
  await page.getByTestId('settings-gear').click()
  const first = page.getByTestId('settings-list').getByRole('button').first()
  await expect(first).toHaveAttribute('aria-current', 'true')
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'box')
  // the dialog uses the height of the window (it was 600 px on an 812 px window)
  const h = (await page.locator('.settings-dialog').boundingBox())!.height
  expect(h).toBeGreaterThan(740)
  await page.keyboard.press('Escape')
  await page.goto('/#settings/storage')
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'storage')
})

test('the Optics card shows its last row, and the Calibration library reads as a stack of three steps in the side column', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows one panel at a time')
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
  await page.setViewportSize({ width: 1463, height: 812 })
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('eq-row-optics').click()
  const optics = page.locator('[data-panel="ds.device_inspector"]')
  await expect(optics.getByText('Scale', { exact: true })).toBeVisible()
  const body = optics.locator('.pf-body')
  expect(await body.evaluate((e) => e.scrollHeight - e.clientHeight)).toBeLessThanOrEqual(1)
  await page.getByTestId('eq-row-calibration').click()
  const cal = page.locator('[data-panel="ds.device_inspector"]')
  const steps = cal.locator('.cb-main')
  await expect(steps).toHaveCount(3)
  const boxes = await steps.evaluateAll((l) => l.map((e) => { const r = e.getBoundingClientRect(); return { x: r.x, y: r.y } }))
  expect(boxes[1].x).toBe(boxes[0].x)
  expect(boxes[1].y).toBeGreaterThan(boxes[0].y)
  for (const s of await cal.locator('.cb-state').all()) expect(await s.evaluate((e) => e.scrollWidth <= e.clientWidth + 1)).toBe(true)
})
