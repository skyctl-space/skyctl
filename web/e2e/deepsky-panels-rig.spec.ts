import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// Equipment as a drawing of the rig (slice E2, visual/03-equipment): a callout per device, the box, "Before the night", the camera picture first, and the
// Picture / List switch. With SKYCTL_RIG_SHOTS=<folder> the test also writes the screens at the mockups' size and at an iPad upright and a desktop.
const put = (page: Page, url: string, data: unknown) => page.request.put(`/api${url}`, { data })
const post = (page: Page, url: string, data: unknown = {}) => page.request.post(`/api${url}`, { data })
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const SETUP = 'Askar V80 + reducer'
const url = `/optics/setups/${encodeURIComponent(SETUP)}`

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads the plain rows (deepsky-panels-devices.spec.ts)')
  await page.goto('/')
  await resetSimulators(page)
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  await put(page, '/box', { mode: 'deepsky' })
  await put(page, url, { aperture_mm: 80, focal_length_mm: 384, focal_multiplier: 1, activate: false })
  expect((await post(page, `${url}/apply`)).ok()).toBe(true)
  await put(page, '/profile', { id: 'deep_sky' })
  await post(page, '/camera/close')
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
  await expect.poll(async () => (await status(page)).camera?.cooler?.available).toBe(true)
  for (const [u, body] of [['/filter-wheel/open', { driver: 'simulator', id: '0' }], ['/focuser/open', { driver: 'simulator', id: 'sim_eaf' }], ['/guide-camera/connect', { driver: 'simulator-guide', id: 'simg0' }]] as const) await post(page, u, body)
  await page.setViewportSize({ width: 1180, height: 820 })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await put(page, '/camera/cooler', { on: false })
  await post(page, '/guide-camera/disconnect')
  for (const d of ['/filter-wheel/close', '/rotator/close', '/focuser/close', '/camera/close']) await post(page, d)
  await page.request.delete(`/api${url}`)
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  await put(page, '/profile', { id: 'sun_ha' })
  await put(page, '/box', { mode: 'solar' })
})

const open = async (page: Page) => {
  await page.goto('/#/equipment')
  await expect(page.getByTestId('eq-rig')).toBeVisible()
  await expect(page.getByTestId('eq-rig').locator('svg.dwg')).toBeVisible()
}
const shot = async (page: Page, name: string) => {
  const dir = process.env.SKYCTL_RIG_SHOTS
  if (dir) await page.screenshot({ path: `${dir}/${name}.png` })
}
/** Controls a person can see in the workspace (rule 7: at most 25). */
const controls = (page: Page) => page.locator('.ws-main, .ws-right').locator('button, input, select, summary, a[href]').filter({ visible: true }).count()

test('the rig is drawn with a callout per device, and a callout chooses the Inspector without sending anything', async ({ page }) => {
  await open(page)
  for (const id of ['optics', 'guide_camera', 'filter_wheel', 'mount', 'box', 'focuser', 'camera']) await expect(page.getByTestId(`eq-co-${id}`), id).toBeVisible()
  // no rotator, no callout (ADR 0045); no flat cover, a tag on the drawing
  await expect(page.getByTestId('eq-co-rotator')).toHaveCount(0)
  await expect(page.getByTestId('eq-co-flat_cover')).toHaveText('No flat cover')
  await expect(page.locator('[data-panel="ds.devices"] h2')).toHaveText(SETUP)
  await expect(page.getByTestId('eq-head-facts')).toContainText('devices · drawing: Refractor')
  await expect(page.getByTestId('eq-co-optics')).toContainText('384 mm · f/4.8')
  // the sensor's temperature, or, before the camera has read one, that the cooler is off
  await expect(page.getByTestId('eq-co-camera')).toContainText(/°C|cooler off/)
  await expect(page.getByTestId('eq-co-camera')).toHaveAttribute('aria-pressed', 'true')
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
  const sent: string[] = []
  page.on('request', (r) => { if (r.method() !== 'GET' && r.url().includes('/api/')) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
  await page.getByTestId('eq-co-focuser').click()
  await expect(page.getByTestId('eq-inspector')).toHaveAttribute('data-row', 'focuser')
  await expect(page.locator('[data-panel="ds.device_inspector"] h2')).toHaveText('Focuser')
  await page.getByTestId('eq-co-box').click()
  await expect(page.getByTestId('eq-box')).toBeVisible()
  expect(sent.filter((x) => !/\/(ui|debug)|\/api\/(camera\/manual-exposure|camera\/control|preview)$/.test(x))).toEqual([])
})

test('the camera is shown picture first: the cooler, its history and the darks, within the control budget', async ({ page }) => {
  await open(page)
  const insp = page.locator('[data-panel="ds.device_inspector"]')
  await expect(insp.getByTestId('eq-darks-match')).toBeVisible()
  await expect(insp.getByTestId('cooler-history')).toContainText('starts when the cooler is switched on')
  const req = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/camera/cooler') && r.postDataJSON().on === true)
  await insp.getByRole('switch', { name: 'Cooler' }).click()
  await req
  await expect.poll(async () => (await status(page)).camera.cooler.on).toBe(true)
  const target = (await status(page)).camera.cooler.target_c as number
  await insp.getByRole('button', { name: 'Target 1 degree colder' }).click()
  await expect.poll(async () => (await status(page)).camera.cooler.target_c).toBe(target - 1)
  await expect(insp.getByTestId('cooler-history')).not.toContainText('starts when', { timeout: 20_000 })
  await expect.poll(() => controls(page)).toBeLessThanOrEqual(25)
  console.log(`equipment picture: ${await controls(page)} controls at 1180x820`)
  await expect.poll(async () => (await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shot(page, 'night-1180')
  await page.setViewportSize({ width: 1440, height: 900 })
  await shot(page, 'night-desktop')
})

test('a tile opens its task sheet beside the live view and starts nothing', async ({ page }) => {
  await open(page)
  for (const id of ['calibration', 'polar', 'autofocus']) {
    await expect(page.getByTestId(`eq-tile-state-${id}`)).toBeVisible()
    await page.getByTestId(`eq-open-${id}`).click()
    await expect(page.getByTestId('eq-task-sheet')).toHaveAttribute('data-row', id)
    await expect(page.getByTestId('eq-live').locator('.lv-stage')).toBeVisible()
    await page.getByTestId('eq-task-close').click()
    await expect(page.getByTestId('eq-rig')).toBeVisible()
  }
})

test('Picture / List keeps the list, and the choice is kept', async ({ page }) => {
  await open(page)
  await page.getByTestId('eq-view-list').click()
  await expect(page.getByTestId('eq-list')).toBeVisible()
  await expect(page.getByTestId('eq-row-box')).toBeVisible()
  await page.reload()
  await expect(page.getByTestId('eq-list')).toBeVisible()
  await page.getByTestId('eq-view-picture').click()
  await expect(page.getByTestId('eq-rig')).toBeVisible()
})

test('an iPad held upright starts with the list; the picture is one tap away and a callout opens the sheet', async ({ page }) => {
  await page.setViewportSize({ width: 820, height: 1180 })
  await page.goto('/#/equipment')
  await expect(page.getByTestId('eq-list')).toBeVisible()
  await shot(page, 'night-ipad-portrait-list')
  await page.getByTestId('eq-view-picture').click()
  await expect(page.getByTestId('eq-rig')).toBeVisible()
  await expect.poll(async () => (await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shot(page, 'night-ipad-portrait-picture')
  await page.getByTestId('eq-co-focuser').click()
  await expect(page.getByTestId('eq-sheet').getByTestId('eq-inspector')).toHaveAttribute('data-row', 'focuser')
  await page.getByTestId('eq-sheet-close').click()
  await expect(page.getByTestId('eq-rig')).toBeVisible()
})

test('red night: the drawing, the callouts and the cooler have no green or blue', async ({ page }) => {
  await put(page, '/camera/cooler', { on: true, target_c: 0 })
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await open(page)
  await page.reload()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'red')
  const bad = await page.locator('.ws-main, .ws-right').evaluateAll((roots) => {
    const out: string[] = []
    for (const root of roots) for (const el of [root, ...root.querySelectorAll('*')]) {
      if (el.closest('.lv-stage')) continue
      const s = getComputedStyle(el)
      for (const p of ['color', 'fill', 'stroke', 'borderTopColor', 'backgroundColor'] as const) {
        const m = /rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?/.exec(s[p])
        if (m && m[4] !== '0' && (+m[2] > 0 || +m[3] > 0)) out.push(`${el.tagName}.${el.getAttribute('class')} ${p} ${s[p]}`)
      }
    }
    return [...new Set(out)].slice(0, 10)
  })
  expect(bad).toEqual([])
  await shot(page, 'red-1180')
})

test('the drawing follows the optical setup: an SCT with an off-axis guider, a Newtonian', async ({ page }) => {
  for (const [body, kind, facts, name] of [
    [{ aperture_mm: 280, focal_length_mm: 1960, drawing_type: 'sct', guiding: 'oag' }, 'sct', 'guiding: off-axis', 'sct-oag'],
    [{ aperture_mm: 200, focal_length_mm: 760, drawing_type: 'newtonian', guiding: 'guide_scope' }, 'newtonian', 'drawing: Newtonian', 'newtonian'],
  ] as const) {
    await put(page, url, { focal_multiplier: 1, activate: false, ...body })
    await post(page, `${url}/apply`)
    await page.goto('/')
    await open(page)
    await expect(page.getByTestId('eq-rig')).toHaveAttribute('data-drawing', kind)
    await expect(page.getByTestId('eq-head-facts')).toContainText(facts)
    await expect.poll(async () => (await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
    await shot(page, `night-${name}`)
  }
})
