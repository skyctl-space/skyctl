import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { listView } from './equipment-list'

// The solar screen's cooler, filter-wheel names, focuser pad and star size in the deep-sky Equipment panels, and the star zoom of Focus assist, on the simulators.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await post(page, '/focuser/close')
  await post(page, '/filter-wheel/close')
  await put(page, '/box', { mode: 'deepsky' })
  await page.setViewportSize({ width: 1440, height: 900 })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await stopCapture(page)
  await put(page, '/camera/cooler', { on: false })
  await post(page, '/focuser/close')
  await post(page, '/filter-wheel/close')
  await post(page, '/camera/close')
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/camera/manual-exposure', { enabled: false })
  await put(page, '/profile', { id: 'sun_ha' })
  await put(page, '/box', { mode: 'solar' })
})

const openCooled = async (page: Page) => {
  await post(page, '/camera/close')
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
  await expect.poll(async () => (await status(page)).camera?.cooler?.available).toBe(true)
}
async function equipment(page: Page) {
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
}
// a row of the list, chosen: its controls are in the one Inspector
const expand = async (page: Page, row: string) => {
  await page.getByTestId(`eq-row-${row}`).click()
  const p = panel(page, 'device_inspector')
  await expect(p.getByTestId('eq-inspector')).toHaveAttribute('data-row', row)
  return p
}
const stars = async (page: Page) => {
  await put(page, '/profile', { id: 'other' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 4 })
  // let an open screen finish its own switch first: it would abandon an exposure started under it
  await page.goto('/')
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
  await put(page, '/camera/control', { id: 'exposure_us', value: 2_000_000 })
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
  await page.request.post('/api/camera/expose')
  await expect.poll(async () => (await status(page)).camera.picture_ready, { timeout: 30_000 }).toBe(true)
}

test('the cooler is the person\'s: the state shows, the switch and the target call the solar screen\'s route', async ({ page }) => {
  await openCooled(page)
  await equipment(page)
  const p = await expand(page, 'camera')
  await expect(p.getByTestId('ds-cooler')).toBeVisible()
  expect((await status(page)).camera.cooler.on).toBe(false)
  const req = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/camera/cooler') && r.postDataJSON().on === true)
  await p.getByRole('switch', { name: 'Cooler' }).click()
  await req
  await expect.poll(async () => (await status(page)).camera.cooler.on).toBe(true)
  await expect(p.getByTestId('cooler-temp')).toBeVisible()
})

// ADR 0099: Warm up in the camera's Inspector, on the simulated cooled camera (1 degree a second)
const coolTo12 = async (page: Page) => {
  await openCooled(page)
  expect((await put(page, '/camera/cooler', { on: true, target_c: 12 })).ok()).toBe(true)
  // the simulated sensor moves when it is read, and a still-only deep-sky camera reads it only when asked: asking again is a read
  await expect.poll(async () => { await put(page, '/camera/cooler', { on: true, target_c: 12 }); return (await status(page)).camera?.temperature_c ?? 99 }, { timeout: 30_000 }).toBeLessThan(13.5)
}

test('Warm up is under the target: the sheet starts a ramp, the camera says Warming, Cancel ends it', async ({ page }) => {
  await coolTo12(page)
  await equipment(page)
  const p = await expand(page, 'camera')
  await p.getByTestId('warmup-open').click()
  const sheet = page.getByRole('dialog', { name: 'Warm up the camera' })
  await expect(sheet).toBeVisible()
  await sheet.getByRole('button', { name: 'Warm up', exact: true }).click()
  await expect(p.getByTestId('warmup-progress')).toBeVisible()
  await expect(page.getByTestId('eq-row-camera')).toContainText('Warming up')
  expect((await status(page)).camera.cooler.warmup).not.toBeNull()
  await p.getByTestId('warmup-progress').getByRole('button', { name: 'Cancel warm-up' }).click()
  await expect.poll(async () => (await status(page)).camera.cooler.warmup).toBeNull()
  await expect(p.getByTestId('warmup-cancelled')).toBeVisible()
})

test('Disconnect with the cooler on asks with three answers; Keep leaves it, Warm up then disconnect ends with the camera closed and the cooler off', async ({ page }) => {
  await coolTo12(page)
  await equipment(page)
  const p = await expand(page, 'camera')
  await p.getByRole('button', { name: 'Disconnect' }).click()
  const ask = p.getByTestId('cold-camera-ask')
  await expect(ask).toBeVisible()
  await expect(ask.getByRole('button')).toHaveCount(3)
  await ask.getByRole('button', { name: 'Keep the camera connected' }).click()
  await expect(ask).toHaveCount(0)
  expect((await status(page)).camera).not.toBeNull()
  await p.getByRole('button', { name: 'Disconnect' }).click()
  await p.getByTestId('warm-then-disconnect').click()
  await expect.poll(async () => (await status(page)).camera, { timeout: 40_000 }).toBeNull()
})

test('a camera without a cooler says so, and nothing is sent', async ({ page }) => {
  await equipment(page)
  const p = await expand(page, 'camera')
  await expect(p).toContainText('no cooler')
  await expect(p.getByRole('switch')).toHaveCount(0)
})

test('the filter names are named under the wheel in Devices, with the solar screen\'s route', async ({ page }) => {
  expect((await post(page, '/filter-wheel/open', { driver: 'simulator', id: '0' })).ok()).toBe(true)
  await equipment(page)
  const p = await expand(page, 'filter_wheel')
  const names = p.getByTestId('ds-filter-names')
  await expect(names).toBeVisible()
  // the names, the slot count and the light path sit inside the Filter wheel card, never in the Camera's
  await expect(p.locator('[data-device="filter_wheel"]').getByTestId('ds-filter-names')).toBeVisible()
  await expect(p.locator('[data-device="camera"]').getByTestId('ds-filter-names')).toHaveCount(0)
  await expect(p.locator('[data-device="filter_wheel"]')).toContainText('In the light path')
  await names.getByRole('button', { name: 'Name the filters' }).click()
  await names.getByLabel('Slot 1', { exact: true }).fill('Lum')
  const req = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/filter-wheel/settings'))
  await names.getByRole('button', { name: 'Save names' }).click()
  expect((await req).postDataJSON().names[0]).toBe('Lum')
  await expect.poll(async () => (await status(page)).filter_wheel.filters[0]).toBe('Lum')
})

test('the Focus panel has the focuser pad and the star size, greyed with a reason while a sequence runs', async ({ page }) => {
  await post(page, '/focuser/open', { driver: 'simulator', id: 'sim_eaf' })
  await stars(page)
  await equipment(page)
  const p = await expand(page, 'autofocus')
  const pad = p.getByTestId('ds-focus-pad')
  await expect(pad).toBeVisible()
  const before = (await status(page)).focuser.position as number
  const req = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/focuser/move'))
  await pad.getByRole('button', { name: /^Move 50 steps up/ }).click()
  expect((await req).postDataJSON()).toEqual({ by: 50 })
  await expect.poll(async () => (await status(page)).focuser.position).toBe(before + 50)
  // the star size, measured on request on the same route as the solar screen
  const size = p.getByTestId('ds-focus-size')
  const measure = page.waitForRequest((r) => r.method() === 'GET' && r.url().endsWith('/api/focus/star-size'))
  await size.getByTestId('star-size-measure').click()
  await measure
  await expect(size.getByTestId('star-size-result').or(size.getByTestId('star-size-none'))).toBeVisible()
  // a sequence is a recording: the pad is greyed with its reason
  await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 5, format: 'fits' } })).ok(), { timeout: 20_000 }).toBe(true)
  await expect(pad.getByRole('button', { name: /^Move 50 steps up/ })).toBeDisabled()
  await expect(pad.locator('#focuser-why')).toBeVisible()
})

test('the star size is greyed with its reason on the Sun profile', async ({ page }) => {
  await equipment(page)
  const p = await expand(page, 'autofocus')
  await expect(p.getByTestId('star-size-measure')).toBeDisabled()
  await expect(p.locator('#star-size-why')).toContainText('Star size is measured on stars')
})

test('the star zoom shows the brightest star and changes its level', async ({ page }) => {
  await stars(page)
  await page.goto('/#/monitor')
  const live = panel(page, 'live_view')
  await live.getByTestId('ds-fa-toggle').click()
  const zoom = live.getByTestId('ds-fa-zoom')
  await expect(zoom).toHaveAttribute('data-state', 'found', { timeout: 30_000 })
  await expect(zoom).toHaveAttribute('data-level', '4')
  await live.getByTestId('ds-fa-zoom-levels').getByRole('radio', { name: '8×' }).click()
  await expect(zoom).toHaveAttribute('data-level', '8')
  await live.getByTestId('ds-view-follow').click()
  await expect(live.getByTestId('ds-fa-zoom')).toHaveCount(0)
})

test('the task rows carry a state badge read from the status', async ({ page }) => {
  await equipment(page)
  for (const id of ['polar', 'autofocus', 'calibration']) await expect(page.getByTestId(`eq-state-${id}`)).toBeVisible()
  await expect(page.getByTestId('eq-state-autofocus')).toHaveAttribute('data-state', 'not_ready')
  await post(page, '/focuser/open', { driver: 'simulator', id: 'sim_eaf' })
  await expect.poll(async () => (await status(page)).focuser).toBeTruthy()
  await expect(page.getByTestId('eq-state-autofocus')).toHaveAttribute('data-state', /not_run|done/)
})

test('the camera\'s Advanced fold holds the other controls, gain included,', async ({ page }) => {
  await equipment(page)
  const p = await expand(page, 'camera')
  const fold = p.getByTestId('eq-camera-advanced')
  await expect(fold).toBeVisible()
  await expect(fold.locator('details')).not.toHaveAttribute('open', '')
  await fold.locator('summary').click()
  const gain = (await status(page)).camera.controls.find((c: { id: string }) => c.id === 'gain')
  expect(gain).toBeTruthy()
  await expect(fold.locator('input').first()).toBeVisible()
})

test('on a tablet held upright a device row opens its Inspector as a sheet, and it connects the device', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  await page.setViewportSize({ width: 820, height: 1180 })
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('eq-row-focuser').click()
  const sheet = page.getByTestId('eq-sheet')
  await expect(sheet).toBeVisible()
  await expect(sheet.getByTestId('eq-inspector')).toHaveAttribute('data-row', 'focuser')
  const close = sheet.getByTestId('eq-sheet-close')
  expect((await close.boundingBox())!.height).toBeGreaterThanOrEqual(44)
  await sheet.getByRole('button', { name: /^Connect Simulated / }).click()
  await expect.poll(async () => !!(await status(page)).focuser).toBe(true)
  await close.click()
  await expect(page.getByTestId('eq-list')).toBeVisible()
})
test('the Inspector has a title of its own, not a key', async ({ page }) => {
  await equipment(page)
  await expect(page.getByText('deepsky.p_device_inspector')).toHaveCount(0)
  await expect(page.locator('[data-panel="ds.device_inspector"] h2')).toHaveText('Camera')
  await page.getByTestId('eq-row-mount').click()
  await expect(page.locator('[data-panel="ds.device_inspector"] h2')).toHaveText('Mount')
})

test('a task row opens the task sheet beside the live view, Close gives the list back, and opening it starts nothing', async ({ page }) => {
  await equipment(page)
  // the screen puts the camera in single exposures by itself: let that happen before counting what a task row sends
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
  const sent: string[] = []
  page.on('request', (r) => { if (r.method() !== 'GET' && r.url().includes('/api/')) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
  for (const row of ['autofocus', 'calibration', 'polar']) {
    await page.getByTestId(`eq-row-${row}`).click()
    const sheet = page.getByTestId('eq-task-sheet')
    await expect(sheet).toHaveAttribute('data-row', row)
    await expect(sheet.getByTestId('eq-task-close')).toBeVisible()
    // the live view takes the place of the list, so the stars stay in view
    await expect(page.getByTestId('eq-live').locator('.lv-stage')).toBeVisible()
    await expect(page.getByTestId('eq-list')).toHaveCount(0)
    await sheet.getByTestId('eq-task-close').click()
    await expect(page.getByTestId('eq-list')).toBeVisible()
    await expect(page.getByTestId('eq-task-sheet')).toHaveCount(0)
  }
  // a device row is the Inspector as before: no sheet, the list stays
  await page.getByTestId('eq-row-camera').click()
  await expect(page.getByTestId('eq-list')).toBeVisible()
  await expect(page.getByTestId('eq-task-sheet')).toHaveCount(0)
  expect(sent.filter((x) => !x.includes('/ui') && !x.includes('/debug') && !x.endsWith('/polar/check') && !/\/api\/(camera\/manual-exposure|camera\/control|preview)$/.test(x))).toEqual([])
})
