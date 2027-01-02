import { expect, Page, test } from '@playwright/test'
import { openAdvanced } from './equipment-list'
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
  await page.request.put('/api/guide/settings', { data: { dec_mode: 'both', backlash_ms: 0, backlash_adjust: true, min_move_auto: { ra: true, dec: true }, ra: { algorithm: 'hysteresis', aggression: 0.7, hysteresis: 0.1 }, dec: { algorithm: 'resist_switch', aggression: 1, fast_switch: true }, max_ra_ms: 2500, max_dec_ms: 2500, max_move_px: 10, subframes: false } })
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

test('Read only a box around the star is a switch under Advanced, on the simulated camera (which reports a region of interest), and the setting is kept', async ({ page }) => {
  await connect(page)
  await page.goto('/#/equipment')
  await page.getByTestId('eq-co-guide_camera').click()
  await openAdvanced(page.locator('[data-device="guide_camera"]'))
  // the fold closes by itself once the optics are known; the person opens it
  const fold = page.locator('[data-device="guide_camera"] .disc')
  if ((await fold.getAttribute('open')) === null) await fold.locator('> summary').click()
  const flip = () => expect(async () => {
    if ((await fold.getAttribute('open')) === null) await fold.locator('> summary').click()
    await sw.click({ force: true, timeout: 3000 })
  }).toPass()
  const sw = page.getByRole('switch', { name: 'Read only a box around the star' })
  await expect(sw).toBeEnabled()
  await expect(sw).not.toBeChecked()
  await expect(page.getByTestId('eq-sub-why')).toContainText('The whole frame is read at the start')
  expect((await status(page)).guide_camera.roi_supported).toBe(true)
  await flip()
  await expect.poll(async () => (await settings(page)).subframes).toBe(true)
  await flip()
  await expect.poll(async () => (await settings(page)).subframes).toBe(false)
})

test('the min move is Auto and follows the scale until a number is typed, and Back to Auto undoes it', async ({ page }) => {
  await connect(page)
  await page.goto('/#/equipment')
  await page.getByTestId('eq-co-guide_camera').click()
  const box = page.getByTestId('eq-corrections')
  // 240 mm and 3.75 um: 3.22 "/px, PHD2's smart default max(0.1515 + 0.1548 / scale, 0.15)
  const scale = (206.265 * 3.75) / 240
  const smart = Math.round((0.1515 + 0.1548 / scale) * 100) / 100
  await expect(box.getByTestId('eq-min-ra-auto')).toHaveText('Auto')
  await expect(box.getByTestId('eq-min-dec-auto')).toBeVisible()
  await expect(box.getByTestId('eq-min-ra')).toHaveValue(String(smart))
  await expect(box.getByTestId('eq-min-why')).toContainText(`${scale.toFixed(2)}″/px`)
  const doc = await settings(page)
  expect(doc.min_move_auto).toEqual({ ra: true, dec: true })
  expect(doc.min_move_px.ra).toBeCloseTo(0.1515 + 0.1548 / scale, 10)
  // the optics change: the number follows by itself
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 480, pixel_um: 3.75, exposure_s: 0.5 } })
  await expect.poll(async () => (await settings(page)).min_move_px.ra).toBeCloseTo(0.1515 + 0.1548 / (scale / 2), 10)
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 240, pixel_um: 3.75, exposure_s: 0.5 } })
  await expect.poll(async () => (await settings(page)).min_move_px.ra).toBeCloseTo(0.1515 + 0.1548 / scale, 10)
  // a typed number is the person's own: no tag on that axis, the other still follows
  await box.getByTestId('eq-min-dec').fill('0.35')
  await box.getByTestId('eq-min-dec').press('Enter')
  await expect.poll(async () => (await settings(page)).min_move_auto).toEqual({ ra: true, dec: false })
  await expect(box.getByTestId('eq-min-dec-auto')).toHaveCount(0)
  await expect(box.getByTestId('eq-min-ra-auto')).toBeVisible()
  await expect(box.getByTestId('eq-min-why')).toContainText('Dec is your own 0.35 px')
  await box.getByTestId('eq-min-dec-back').click()
  await expect.poll(async () => (await settings(page)).min_move_auto).toEqual({ ra: true, dec: true })
  await expect(box.getByTestId('eq-min-dec-auto')).toBeVisible()
})

test('each axis chooses how it corrects in Advanced, with only that method\'s values', async ({ page }) => {
  await connect(page)
  await page.goto('/#/equipment')
  await page.getByTestId('eq-co-guide_camera').click()
  await openAdvanced(page.locator('[data-device="guide_camera"]'))
  const ra = page.getByTestId('eq-axis-ra')
  const dec = page.getByTestId('eq-axis-dec')
  // PHD2's defaults, under plain names
  await expect(ra.getByTestId('eq-ra-method')).toContainText('Smoothed')
  await expect(ra.getByTestId('eq-ra-method')).not.toContainText('PHD2')
  await expect(dec.getByTestId('eq-dec-method')).toContainText('Resist a change of side')
  await expect(dec.getByTestId('eq-dec-aggression')).toHaveValue('100')
  await expect(ra.getByTestId('eq-ra-aggression')).toHaveValue('70')
  // RA does not offer Resist Switch; a method has its own values only
  await ra.getByTestId('eq-ra-method').click()
  await expect(ra.getByTestId('eq-ra-resist_switch')).toHaveCount(0)
  await ra.getByTestId('eq-ra-low_pass_2').click()
  await expect.poll(async () => (await settings(page)).ra.algorithm).toBe('low_pass_2')
  await expect(ra.getByTestId('eq-ra-hysteresis')).toHaveCount(0)
  await ra.getByTestId('eq-ra-aggressiveness').fill('60')
  await ra.getByTestId('eq-ra-aggressiveness').press('Enter')
  await expect.poll(async () => (await settings(page)).ra.aggressiveness).toBe(60)
  // a value out of PHD2's range is refused and the box goes back to what it held
  await dec.getByTestId('eq-dec-aggression').fill('150')
  await dec.getByTestId('eq-dec-aggression').press('Enter')
  await expect.poll(async () => (await settings(page)).dec.aggression).toBe(1)
  await page.getByTestId('eq-max-ra').fill('1200')
  await page.getByTestId('eq-max-ra').press('Enter')
  await expect.poll(async () => (await settings(page)).max_ra_ms).toBe(1200)
  // Dec guiding Off greys the Dec box with its reason, never hides it
  await page.getByTestId('eq-dec-off').click()
  await expect(dec.getByTestId('eq-dec-method')).toBeDisabled()
  await expect(dec).toContainText('Dec guiding is Off')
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
  // PHD2's estimate at this scale is either a number (applied as it is) or the smart default (applied as Auto: the axes follow the scale)
  await expect.poll(async () => {
    const d = await settings(page)
    return rec.min_move_auto?.ra ? d.min_move_auto.ra : Math.abs(d.min_move_px.ra - rec.min_move_px.ra) < 1e-9
  }).toBe(true)
  await expect(apply).toBeDisabled()
  await sheet.getByTestId('ga-close').click()
  await expect(page.getByTestId('ga')).toHaveCount(0)
})
