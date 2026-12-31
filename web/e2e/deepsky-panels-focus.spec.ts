import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Focus assist on the Monitor (the switch in the Live view's header) and the autofocus of its Focuser card, on the simulated star field (Sim scene 4).
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const live = (page: Page) => page.locator('[data-panel="ds.live_view"]')
const focuser = (page: Page) => page.locator('[data-panel="ds.focus"]')

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the picture only')
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/focuser/close')
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.setViewportSize({ width: 1440, height: 900 })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.request.post('/api/night/autofocus/stop', { data: {} })
  await stopCapture(page)
  await page.request.post('/api/focuser/close')
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/camera/manual-exposure', { enabled: false })
  await put(page, '/camera/control', { id: 'exposure_us', value: 2000 })
  await put(page, '/profile', { id: 'sun_ha' })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const stars = async (page: Page) => {
  await put(page, '/profile', { id: 'other' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 4 })
  await put(page, '/camera/manual-exposure', { enabled: true })
  await put(page, '/camera/control', { id: 'exposure_us', value: 2_000_000 })
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
}

test('Focus assist is greyed with its reason on the Sun profile', async ({ page }) => {
  await page.goto('/#/monitor')
  await expect(live(page).getByTestId('ds-fa-toggle')).toBeDisabled()
  await expect(live(page).locator('#ds-fa-why')).toContainText('Star size is measured on stars')
})

test('the chips of a solar profile wrap under each other: the reason is whole and does not overlap the other chips (UI review F24)', async ({ page }) => {
  await put(page, '/profile', { id: 'sun_ha' })
  await put(page, '/camera/manual-exposure', { enabled: true }) // adds the "No picture yet" chip beside the reason
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/monitor')
  const why = live(page).locator('#ds-fa-why')
  await expect(why).toBeVisible()
  await expect.poll(async () => why.evaluate((e) => e.scrollWidth <= e.clientWidth + 1)).toBe(true) // not cut
  const other = live(page).locator('.lv-info .lv-chip').first()
  if (await other.count()) {
    const a = (await why.boundingBox())!
    const b = (await other.boundingBox())!
    expect(a.x + a.width <= b.x + 1 || b.x + b.width <= a.x + 1 || a.y + a.height <= b.y + 1 || b.y + b.height <= a.y + 1, 'the chips overlap').toBe(true)
  }
})

test('Focus assist puts the HFR of the last finished frame on the picture', async ({ page }) => {
  await stars(page)
  await page.request.post('/api/camera/expose')
  await expect.poll(async () => (await status(page)).camera.picture_ready, { timeout: 30_000 }).toBe(true)
  await page.goto('/#/monitor')
  await live(page).getByRole('button', { name: 'What is Focus assist?' }).click()
  await expect(page.getByRole('dialog', { name: 'Focus assist' })).toContainText(/takes no extra exposure/)
  await page.keyboard.press('Escape')
  await live(page).getByTestId('ds-fa-toggle').click()
  await expect(live(page).getByTestId('ds-fa-hfr')).toContainText(/HFR \d+\.\d+ px/, { timeout: 30_000 })
  await expect(live(page).getByTestId('ds-fa-chips').locator('[data-chip=stars]')).toHaveText(/\d+ stars/)
  await expect(live(page).getByTestId('ds-fa-best')).toContainText(/best \d+\.\d+/)
  await live(page).getByTestId('ds-view-follow').click()
  await expect(live(page).getByTestId('ds-fa')).toHaveCount(0)
})

test('the focus loop is greyed while a sequence exposes and on when it is idle', async ({ page }) => {
  await stars(page)
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  // the loop is offered only with a focuser, a still exposure and no sequence: wait for each of the three before looking at the button
  await expect.poll(async () => { const s = await status(page); return [!!s.focuser, !!s.camera?.manual_exposure, s.capture.state] }, { timeout: 15_000 }).toEqual([true, true, 'idle'])
  // The page that was open while the camera was reopened sends ITS mode (Video) to the server a moment later, which would switch the Still exposure off under this
  // test: open the page again in Still, the mode the server is in, so that what it sends is what the test set (exposureMode.ts)
  await page.addInitScript(() => localStorage.setItem('rf.exposureMode', 'long'))
  await page.goto('/#/monitor')
  await page.reload()
  await live(page).getByTestId('ds-fa-toggle').click()
  const loop = focuser(page).getByTestId('ds-fa-loop')
  await expect(loop).toBeEnabled()
  await page.request.post('/api/camera/expose')
  await expect.poll(async () => (await status(page)).camera.picture_ready, { timeout: 30_000 }).toBe(true)
  await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 5, format: 'fits' } })).ok(), { timeout: 20_000 }).toBe(true)
  await expect(loop).toBeDisabled()
  await expect(focuser(page).locator('#ds-fa-loop-why')).toContainText('A sequence is exposing')
  await stopCapture(page)
  await expect(loop).toBeEnabled()
  await loop.click()
  await focuser(page).getByRole('button', { name: 'Autofocus' }).click()
  await expect.poll(async () => (await status(page)).star_focus?.phase, { timeout: 60_000 }).toBeTruthy()
})
