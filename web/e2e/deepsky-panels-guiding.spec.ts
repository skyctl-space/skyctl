import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Guiding card of the Monitor (slice G9): state badge, RMS, the stars followed, Calibrate (with its pier side), Start, Stop, Dither now and the guide log,
// on the simulators' "Simulated guide camera" and the simulated mount. A phone reads the state only.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const card = (page: Page) => page.locator('[data-panel="ds.guiding"]')

async function connect(page: Page) {
  const list = await (await page.request.get('/api/guide-camera/list')).json()
  const sim = list.find((d: { driver: string }) => d.driver === 'simulator-guide')
  await page.request.post('/api/guide-camera/connect', { data: { driver: sim.driver, id: sim.id } })
  await expect.poll(async () => (await status(page)).guide_camera?.connected).toBe(true)
}

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/guide/stop')
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/guide/stop')
  await page.request.post('/api/mount/stop')
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.post('/api/notices/ack')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('with no guide camera the card says so and its buttons are greyed with the reason', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the desktop layout')
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  await expect(card(page).getByTestId('ds-guide-none')).toContainText('No guide camera')
  await expect(card(page).getByTestId('ds-guide-start')).toBeDisabled()
  await expect(card(page).getByTestId('ds-guide-calibrate')).toBeDisabled()
})

test('before the guide optics are set nothing can be calibrated and the card says why', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the desktop layout')
  await page.setViewportSize({ width: 1440, height: 900 })
  await connect(page)
  // the optics are kept per camera: a box that already has them (an earlier run on this server) cannot show this
  test.skip((await status(page)).guide_camera.scale_arcsec_px != null, 'the optics were set by an earlier run')
  await page.request.post('/api/mount/tracking', { data: { enabled: true } })
  await page.goto('/#/monitor')
  const c = card(page)
  await expect(c.getByTestId('ds-guide-calibrate')).toBeDisabled()
  await expect(c.getByTestId('ds-guide-why')).toContainText('guide optics')
  await expect(c.getByTestId('ds-guide-start')).toBeDisabled()
  await expect(c.getByTestId('ds-guide-dither-now')).toBeDisabled()
  await expect(c.getByTestId('ds-guide-dither-why')).toContainText('needs the guider')
  // the missing optics are typed here, not on another screen
  const fix = c.getByTestId('ds-guide-fix-optics')
  await fix.getByTestId('ds-guide-fix-focal').fill('400')
  const pixel = fix.getByTestId('ds-guide-fix-pixel')
  if (await pixel.count()) await pixel.fill('3.75')
  await fix.getByTestId('ds-guide-fix-apply').click()
  await expect.poll(async () => (await status(page)).guide_camera.scale_arcsec_px).toBeTruthy()
  await expect(fix).toHaveCount(0)
})

test('calibrate, start, dither and stop through the card, with the reason where a control is greyed', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the desktop layout')
  test.setTimeout(240_000)
  await page.setViewportSize({ width: 1440, height: 900 })
  await connect(page)
  await page.request.post('/api/mount/tracking', { data: { enabled: true } })
  await expect.poll(async () => (await status(page)).mount.tracking).toBe(true)
  await page.goto('/#/monitor')
  const c = card(page)
  // the state is the card header's badge; the picture, the calibration, the dither amount and the log are under More (approved Monitor drawing)
  const state = c.getByTestId('pf-badge')
  await expect(state).toContainText('Not guiding')
  await c.getByTestId('ds-guide-more').locator('summary').click()
  // the optics are kept per camera and so is the calibration (by the optics): a focal length of its own makes this run start with none
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 300 + (Date.now() % 600), pixel_um: 3.75, exposure_s: 0.5 } })
  await expect(c.getByTestId('ds-guide-calibrate')).toBeEnabled()
  // a calibration is kept per guide camera and mount: a server that ran this before brings it back, and Start is then open; a fresh one has none
  if ((await status(page)).guide?.calibrated) {
    await expect(c.getByTestId('ds-guide-cal')).toContainText('Calibrated')
  } else {
    await expect(c.getByTestId('ds-guide-cal')).toHaveText('Not calibrated')
    await expect(c.getByTestId('ds-guide-start')).toBeDisabled()
    await expect(c.getByTestId('ds-guide-why')).toContainText('Calibrate first')
  }
  const seen: string[] = []
  page.on('request', (r) => { if (r.method() === 'POST' && r.url().includes('/api/guide/')) seen.push(new URL(r.url()).pathname) })
  await c.getByTestId('ds-guide-calibrate').click()
  await expect.poll(async () => (await status(page)).guide?.state, { timeout: 30_000 }).toBe('calibrating')
  await expect(state).toContainText('Calibrating')
  await expect(c.getByTestId('ds-guide-stop')).toBeVisible()
  await expect.poll(async () => (await status(page)).guide?.calibration, { timeout: 180_000 }).toBeTruthy()
  await expect(c.getByTestId('ds-guide-cal')).toContainText('Calibrated')
  await expect(c.getByTestId('ds-guide-calibrate')).toHaveText('Calibrate again')
  await c.getByTestId('ds-guide-start').click()
  await expect.poll(async () => (await status(page)).guide?.state, { timeout: 60_000 }).toMatch(/selecting|guiding/)
  await expect(state).toContainText(/Looking for stars|Guiding/)
  await expect(state).toHaveText('Guiding', { timeout: 60_000 })
  await expect(c.getByTestId('ds-guide-stars')).toContainText(/\d+ of \d+/)
  await expect(c.getByTestId('ds-guide-rms')).toContainText('″')
  await expect(c.getByTestId('ds-guide-picture')).toBeVisible()
  // the dither: the amount goes in the request, and the count shows when it was made
  let body: { arcsec?: number } | null = null
  page.on('request', (r) => { if (r.url().endsWith('/api/guide/dither')) body = r.postDataJSON() })
  await c.getByTestId('ds-guide-amount').fill('5')
  await expect(c.getByTestId('ds-guide-dither-now')).toBeEnabled()
  await c.getByTestId('ds-guide-dither-now').click()
  await expect.poll(async () => (await status(page)).guide?.dither?.count, { timeout: 30_000 }).toBeGreaterThan(0)
  expect(body).toMatchObject({ arcsec: 5 })
  await expect(c.getByTestId('ds-guide-dither')).toContainText('Dithers: 1')
  // the run's pattern is said under it (the walk, the default; its step is the amount typed)
  await expect(c.getByTestId('ds-guide-dither-pattern')).toContainText('Pattern: Walk')
  // the guide log of this run is one tap away as an analysis (it used to be the raw text in a new tab: that is in the analysis' menu now)
  const link = c.getByTestId('ds-guide-log')
  await expect(link).toBeVisible({ timeout: 30_000 })
  await expect(link).toHaveText('Analyse this guiding')
  await c.getByTestId('ds-guide-stop').click()
  await expect.poll(async () => (await status(page)).guide?.state, { timeout: 30_000 }).toBe('idle')
  await expect(state).toContainText('Not guiding')
  expect(seen).toEqual(expect.arrayContaining(['/api/guide/calibrate', '/api/guide/start', '/api/guide/dither', '/api/guide/stop']))
})

test('a parked mount greys Calibrate and Start with its reason', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the desktop layout')
  await page.setViewportSize({ width: 1440, height: 900 })
  await connect(page)
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 400, pixel_um: 3.75 } })
  await page.request.post('/api/mount/tracking', { data: { enabled: false } })
  await expect.poll(async () => (await status(page)).mount.tracking).toBe(false)
  await page.goto('/#/monitor')
  await expect(card(page).getByTestId('ds-guide-calibrate')).toBeDisabled()
  await expect(card(page).getByTestId('ds-guide-why')).toContainText('not tracking')
  // one tap, asked first, under the reason
  await card(page).getByTestId('ds-guide-fix-track').click()
  expect((await status(page)).mount.tracking).toBe(false)
  await card(page).getByRole('alertdialog').getByRole('button', { name: 'Change tracking' }).click()
  await expect.poll(async () => (await status(page)).mount.tracking).toBe(true)
})

test('a phone reads the guiding state and has no control', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await connect(page)
  await page.goto('/')
  const c = card(page)
  await expect(c.getByTestId('ds-guide-state')).toBeVisible()
  await expect(c.getByRole('button')).toHaveCount(0)
  await expect(c.getByRole('spinbutton')).toHaveCount(0)
})
