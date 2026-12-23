import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Guiding Assistant and the guide corrections (docs/project/deep-sky/guiding-assistant), on the simulated guide camera and mount. The engine's own
// tests drive the backlash test; here: the corrections in the Inspector, the sheet's steps, a measurement stopped early, and Apply.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const settings = async (page: Page) => (await page.request.get('/api/guide/settings')).json()

async function connect(page: Page) {
  const list = await (await page.request.get('/api/guide-camera/list')).json()
  const sim = list.find((d: { driver: string }) => d.driver === 'simulator-guide')
  await page.request.post('/api/guide-camera/connect', { data: { driver: sim.driver, id: sim.id } })
  await expect.poll(async () => (await status(page)).guide_camera?.connected).toBe(true)
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 240, pixel_um: 3.75, exposure_s: 0.5 } })
  await page.request.post('/api/mount/tracking', { data: { enabled: true } })
  await expect.poll(async () => (await status(page)).mount.tracking).toBe(true)
}

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows status only')
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/guide/stop')
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.request.post('/api/guide/assistant/stop')
  await page.request.post('/api/guide/stop')
  await page.request.put('/api/guide/settings', { data: { dec_mode: 'both', backlash_ms: 0, backlash_adjust: true, min_move_px: { ra: 0.15, dec: 0.15 }, aggression: 0.7 } })
  await page.request.post('/api/mount/stop')
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.post('/api/notices/ack')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('the corrections are set in the guide camera Inspector, and a one-way mode greys the compensation with its reason', async ({ page }) => {
  await connect(page)
  await page.goto('/#/equipment')
  await page.getByTestId('eq-co-guide_camera').click()
  const box = page.getByTestId('eq-corrections')
  await expect(box.getByTestId('eq-backlash')).toBeEnabled()
  await box.getByTestId('eq-backlash').fill('240')
  await box.getByTestId('eq-backlash').press('Enter')
  await expect.poll(async () => (await settings(page)).backlash_ms).toBe(240)
  await box.getByTestId('eq-dec-north_only').click()
  await expect.poll(async () => (await settings(page)).dec_mode).toBe('north_only')
  await expect(box.getByTestId('eq-backlash')).toBeDisabled()
  await expect(box).toContainText('never turns round')
  await box.getByTestId('eq-min-ra').fill('0.3')
  await box.getByTestId('eq-min-ra').press('Enter')
  await expect.poll(async () => (await settings(page)).min_move_px.ra).toBe(0.3)
})

test('the Assistant opens from the Guiding menu, measures with corrections off, and its recommendations are applied', async ({ page }) => {
  test.setTimeout(300_000)
  await connect(page)
  if (!(await status(page)).guide?.calibrated) {
    await page.request.post('/api/guide/calibrate')
    await expect.poll(async () => (await status(page)).guide?.calibrated, { timeout: 200_000 }).toBe(true)
  }
  await page.request.post('/api/guide/start', { data: {} })
  await expect.poll(async () => (await status(page)).guide?.state, { timeout: 30_000 }).toBe('guiding')
  await page.goto('/#/monitor')
  await page.locator('[data-panel="ds.guiding"] .pf-more').click()
  await page.getByTestId('pm-assistant').click()
  const sheet = page.getByTestId('ga-sheet')
  await expect(sheet).toHaveAttribute('data-step', '1')
  await expect(sheet).toContainText('Nothing moves')
  await sheet.getByRole('switch', { name: 'Then measure the Dec backlash' }).click()
  await sheet.getByTestId('ga-len-2').click()
  await sheet.getByTestId('ga-start').click()
  await expect(sheet).toHaveAttribute('data-step', '2')
  await expect(page.getByTestId('ga-chip')).toContainText('corrections off')
  // a measurement stopped after half a minute still gives its result
  await expect.poll(async () => (await status(page)).guide?.assistant?.elapsed_s ?? 0, { timeout: 90_000 }).toBeGreaterThanOrEqual(31)
  await sheet.getByTestId('ga-stop').click()
  await expect(sheet).toHaveAttribute('data-step', '4')
  await expect(sheet.getByTestId('ga-table')).toBeVisible()
  expect((await status(page)).guide.assistant ?? null).toBeNull()
  const rec = (await (await page.request.get('/api/guide/assistant')).json()).results[0].recommended
  const apply = sheet.getByTestId('ga-apply-all')
  if (await apply.isEnabled()) await apply.click()
  await expect.poll(async () => (await settings(page)).min_move_px.ra).toBe(rec.min_move_px.ra)
  await expect(apply).toBeDisabled()
  await sheet.getByTestId('ga-close').click()
  await expect(page.getByTestId('ga')).toHaveCount(0)
})
