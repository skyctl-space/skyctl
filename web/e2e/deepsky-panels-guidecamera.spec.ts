import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { listView, openAdvanced } from './equipment-list'

// The guide camera in Devices and its picture in Guiding (slice G4), on the simulators' "Simulated guide camera".
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const row = (page: Page) => panel(page, 'device_inspector').locator('[data-device="guide_camera"]')

test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.post('/api/notices/ack')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

async function equipment(page: Page) {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
}

test('the guide camera is listed, connected, set up with its optics and disconnected', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'read only on a phone')
  const seen: string[] = []
  page.on('request', (r) => { if (r.url().includes('/api/guide-camera/')) seen.push(`${r.method()} ${new URL(r.url()).pathname}`) })
  // the simulators never list the main camera as a guide camera: a list that does (a real box with two cameras) is played back with one entry in the main role
  await page.route('**/api/guide-camera/list', async (route) => {
    const real = await (await route.fetch()).json()
    await route.fulfill({ json: [{ driver: 'zwo', id: 'main-cam', name: 'Main imaging camera', in_use_as: 'main' }, ...real] })
  })
  await equipment(page)
  await page.getByTestId('eq-row-guide_camera').click()
  const g = row(page)
  await expect(g).toContainText('Not connected')
  // a camera open as the main camera is listed greyed with its reason, never hidden
  const taken = g.locator('.ds-guide-found').filter({ hasText: 'in use as the main camera' })
  await expect(taken.getByRole('button')).toBeDisabled()
  await g.getByRole('button', { name: /^Connect Simulated guide camera/ }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.connected).toBe(true)
  await expect(g).toContainText('Simulated guide camera')
  await expect(g.getByTestId('ds-guide-scale')).toContainText('Set the guide optics')
  await openAdvanced(g)
  // the optics: one Apply sends exposure, gain, focal length and pixel size together
  let body: Record<string, number> | null = null
  page.on('request', (r) => { if (r.method() === 'PUT' && r.url().endsWith('/api/guide-camera/settings')) body = r.postDataJSON() })
  await g.getByLabel('Focal length of the guide scope (mm)').fill('400')
  await g.getByLabel('Pixel size (µm)').fill('4.5')
  await g.getByLabel('Exposure (s)').fill('1.5')
  await g.getByRole('button', { name: 'Apply' }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.scale_arcsec_px).toBeCloseTo(2.32, 1)
  expect(body).toMatchObject({ focal_mm: 400, pixel_um: 4.5, exposure_s: 1.5 })
  await expect(g.getByTestId('ds-guide-scale')).toContainText('″/px')
  // a preset sends the exposure alone, and a recording does not block the settings
  await g.getByRole('button', { name: '4 s' }).click()
  await expect.poll(async () => (await status(page)).guide_camera?.exposure_s).toBe(4)
  // the same as the main telescope fills the focal length from the main setup
  const main = (await status(page)).optics.effective_focal_mm
  if (main == null) {
    await expect(g.getByRole('button', { name: 'Same as the main telescope' })).toBeDisabled()
    await expect(g).toContainText('focal length is not set')
  } else {
    await g.getByRole('button', { name: 'Same as the main telescope' }).click()
    await expect(g.getByLabel('Focal length of the guide scope (mm)')).toHaveValue(String(Math.round(main)))
  }
  await g.getByRole('button', { name: 'Disconnect' }).click()
  await expect.poll(async () => (await status(page)).guide_camera).toBeFalsy()
  await expect(g).toContainText('Not connected')
  expect(seen).toEqual(expect.arrayContaining(['GET /api/guide-camera/list', 'POST /api/guide-camera/connect', 'PUT /api/guide-camera/settings', 'POST /api/guide-camera/disconnect']))
})

test('the box refuses the main camera as the guide camera with its reason', async ({ page }) => {
  await page.goto('/')
  const r = await page.request.post('/api/guide-camera/connect', { data: { driver: 'simulator', id: 'sim0' } })
  expect(r.status()).toBe(400)
  expect(await r.text()).toContain('one camera cannot be both')
})

test('the guide picture is asked for only while a guide camera is connected, and the lost and back notices reach the status bar', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the desktop layout')
  let pictures = 0
  await page.route('**/guide.jpg*', (route) => { pictures++; void route.continue() })
  await equipment(page)
  await page.goto('/#/monitor')
  await expect(panel(page, 'guiding')).toContainText('No guide camera')
  expect(pictures).toBe(0)
  await page.request.post('/api/guide-camera/connect', { data: { driver: 'simulator-guide', id: (await (await page.request.get('/api/guide-camera/list')).json()).find((d: { driver: string }) => d.driver === 'simulator-guide').id } })
  await expect.poll(() => pictures).toBeGreaterThan(0)
  await panel(page, 'guiding').getByTestId('ds-guide-more').locator('summary').click()
  // the first picture takes a whole exposure of the loop (4 s on the simulator): wait for the server to have one, then for the page to show it
  await expect.poll(async () => (await page.request.get('/guide.jpg')).status(), { timeout: 30_000 }).toBe(200)
  await expect(panel(page, 'guiding').getByTestId('ds-guide-picture')).toBeVisible()
  await expect(panel(page, 'guiding')).toContainText('Stars: not counted yet')
  // it drops: the notice says so and the capture is untouched; it comes back by itself
  await page.request.post('/api/debug/sim-guide-camera-drop')
  // The bar shows ONE message, the newest first, and the camera is found again about 5 s after it dropped: "back" then covers "stopped answering" and a
  // poll that looks every so often (a loaded machine) may never see the first one on the bar. Both notices stay in the server's list until they are
  // dismissed: wait for them there, then read them in the bar's open list, which holds every message.
  const said = async () => ((await status(page)).notices as { text: string; acked?: boolean }[]).filter((n) => !n.acked).map((n) => n.text).join('\n')
  await expect.poll(said, { timeout: 90_000 }).toContain('The guide camera is back')
  expect(await said()).toContain('The guide camera stopped answering')
  await page.locator('.sbar .sbar-btn').click()
  await expect(page.locator('.sbar-pop')).toContainText('The guide camera stopped answering')
  await expect(page.locator('.sbar-pop')).toContainText('The guide camera is back')
})

test('on a phone the guide camera row only says what is connected', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await page.request.post('/api/guide-camera/connect', { data: { driver: 'simulator-guide', id: (await (await page.request.get('/api/guide-camera/list')).json()).find((d: { driver: string }) => d.driver === 'simulator-guide').id } })
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByRole('button', { name: 'Devices' }).click()
  const r = panel(page, 'devices').locator('[data-device="guide_camera"]')
  await expect(r).toContainText('Simulated guide camera')
  await expect(r.getByRole('button')).toHaveCount(0)
  await expect(r.getByRole('spinbutton')).toHaveCount(0)
})
