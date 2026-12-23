import path from 'node:path'
import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The Focuser and Guide camera Inspectors, picture first (visual/04 and /11): position, nudges, the last autofocus curve; guide picture, graph and scale.
// With SKYCTL_INSPECTOR_SHOTS=<folder> the tests also calibrate and start the guider and write the screens at the mockups' size (1180 x 820), night and red.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, p: string, data: unknown) => page.request.put(`/api${p}`, { data })
const post = (page: Page, p: string, data: unknown = {}) => page.request.post(`/api${p}`, { data })
const inspector = (page: Page) => page.locator('[data-panel="ds.device_inspector"]')
const SHOTS = process.env.SKYCTL_INSPECTOR_SHOTS

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  await page.goto('/')
  await resetSimulators(page)
  await post(page, '/focuser/close')
  await post(page, '/guide/stop')
  await post(page, '/guide-camera/disconnect')
  await put(page, '/box', { mode: 'deepsky' })
  await page.setViewportSize({ width: 1180, height: 820 })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await post(page, '/night/autofocus/stop')
  await post(page, '/guide/stop')
  await post(page, '/mount/stop')
  await post(page, '/guide-camera/disconnect')
  await post(page, '/focuser/close')
  await stopCapture(page)
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/camera/manual-exposure', { enabled: false })
  await put(page, '/camera/control', { id: 'exposure_us', value: 2000 })
  await put(page, '/profile', { id: 'sun_ha' })
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  await post(page, '/notices/ack')
  await put(page, '/box', { mode: 'solar' })
})

async function shoot(page: Page, name: string, callout: string) {
  if (!SHOTS) return
  for (const theme of ['night', 'red']) {
    await put(page, '/ui', { key: 'ui.theme', value: theme })
    await page.goto('/#/equipment')
    await page.reload()
    await page.getByTestId(`eq-co-${callout}`).click()
    await page.waitForTimeout(callout === 'guide_camera' ? 8000 : 1500)
    await page.screenshot({ path: path.join(SHOTS, `${theme}-${name}.png`) })
  }
}

test('the Focuser Inspector: the position big, four nudges, the last autofocus as a curve', async ({ page }) => {
  test.setTimeout(120_000)
  await put(page, '/profile', { id: 'other' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 4 })
  await put(page, '/camera/manual-exposure', { enabled: true })
  await put(page, '/camera/control', { id: 'exposure_us', value: 500_000 })
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
  await post(page, '/focuser/open', { driver: 'simulator', id: 'sim_eaf' })
  await page.goto('/#/equipment')
  await page.getByTestId('eq-co-focuser').click()
  const p = inspector(page)
  const at = p.getByTestId('eq-focuser-at')
  const before = (await status(page)).focuser.position as number
  await expect(at).toHaveText(String(before))
  await p.getByTestId('mon-step-100').click()
  await expect.poll(async () => (await status(page)).focuser.position).toBe(before + 100)
  await expect(at).toHaveText(String(before + 100))
  // the fold names what is inside, and holds the settings the focuser keeps
  await expect(p.locator('.disc-sum')).toContainText('backlash')
  await p.locator('.disc > summary').click()
  await expect(p.getByLabel('Maximum position')).toBeVisible()
  await p.locator('.disc > summary').click()
  await expect.poll(async () => (await post(page, '/night/autofocus', {})).ok(), { timeout: 20_000 }).toBe(true)
  await expect.poll(async () => (await status(page)).star_focus?.phase, { timeout: 90_000 }).toMatch(/done|failed/)
  await expect(p.getByTestId('eq-focus-curve')).toBeVisible()
  await shoot(page, 'focuser', 'focuser')
})

test('the Guide camera Inspector: the picture, what it guides through, the scale and the graph', async ({ page }) => {
  test.setTimeout(240_000)
  const sim = (await (await page.request.get('/api/guide-camera/list')).json()).find((d: { driver: string }) => d.driver === 'simulator-guide')
  await post(page, '/guide-camera/connect', { driver: sim.driver, id: sim.id })
  await expect.poll(async () => (await status(page)).guide_camera?.connected).toBe(true)
  await put(page, '/guide-camera/settings', { focal_mm: 400, pixel_um: 3.75, exposure_s: 0.5 })
  await page.goto('/#/equipment')
  await page.getByTestId('eq-co-guide_camera').click()
  const p = inspector(page)
  await expect(p.getByTestId('ds-guide-picture')).toBeVisible()
  await expect(p.getByTestId('ds-guide-plot')).toBeVisible()
  await expect(p.getByTestId('ds-guide-scale')).toContainText('″/px')
  await expect(p.getByTestId('eq-guide-focal')).toContainText('400 mm')
  await expect(p.getByTestId('ds-guide-settings')).toBeHidden()
  if (SHOTS) {
    await post(page, '/mount/tracking', { enabled: true })
    if (!(await status(page)).guide?.calibrated) await post(page, '/guide/calibrate')
    await expect.poll(async () => (await status(page)).guide?.calibration, { timeout: 180_000 }).toBeTruthy()
    await expect.poll(async () => (await post(page, '/guide/start')).ok(), { timeout: 30_000 }).toBe(true)
    await expect.poll(async () => (await status(page)).guide?.state, { timeout: 60_000 }).toBe('guiding')
    await page.waitForTimeout(30_000)
    await shoot(page, 'guide-camera', 'guide_camera')
  }
})
