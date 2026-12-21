import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Library, Viewer and Storage panels of the Deep sky screen, on the simulators.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/camera/close')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const status = async (page: Page) => (await page.request.get('/api/status')).json()

test('a recording is found in the library and the viewer says what is in it', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
  await expect.poll(async () => !!(await status(page)).camera).toBe(true)
  // the first frame takes a moment: the recording is refused until there is one
  await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 5, format: 'ser' } })).ok()).toBe(true)
  await expect.poll(async () => (await status(page)).capture.last_file, { timeout: 20_000 }).toBeTruthy()
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 20_000 }).toBe('idle')
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/review')
  const lib = panel(page, 'library')
  const file = ((await status(page)).capture.last_file as string).split('/').pop()!
  await lib.getByRole('searchbox').fill(file)
  await lib.getByRole('button', { name: 'Search', exact: true }).click()
  await lib.getByRole('button', { name: new RegExp(file.replace(/[.]/g, '\\.')) }).first().click()
  // the viewer is stacked on the library in the main region
  await page.getByRole('tab', { name: 'Viewer' }).or(panel(page, 'viewer').locator('h2')).first().click()
  await expect(panel(page, 'viewer')).toContainText(file)
  await expect(panel(page, 'storage').getByLabel('Save to')).toBeVisible()
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('Storage on the deep-sky screen counts frames of the current exposure, never minutes of video at the live view\'s rate', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads the free space only')
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_cooled' } })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/review')
  const s = panel(page, 'storage')
  await expect(s.getByTestId('storage-frames-left')).toContainText(/more frames? of .* of exposure/)
  await expect(s).not.toContainText('fps')
  await expect(s).not.toContainText('of recording')
})
