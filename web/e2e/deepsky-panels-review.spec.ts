import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'
import { showPanel } from './panel-menu'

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
  // the viewer is the main area and shows the picked file as chips (name, size), the Library is the right column (cohesion mockup 10-review)
  await expect(panel(page, 'viewer').getByTestId('ds-viewer-chips')).toContainText(file)
  await expect(panel(page, 'viewer').getByRole('link', { name: 'Download' })).toBeVisible()
  // the Library has the drive line with a link to Settings > Storage; Storage's own card (no live summary, so not in the default layout) is one menu item away
  await expect(panel(page, 'library').getByTestId('ds-drive-settings')).toBeVisible()
  await showPanel(page, 'storage', 'library')
  await expect(panel(page, 'storage').getByTestId('ds-storage-settings')).toBeVisible()
  await expect(panel(page, 'storage').getByLabel('Save to')).toBeVisible()
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('Storage on the deep-sky screen counts frames of the current exposure, never minutes of video at the live view\'s rate', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads the free space only')
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_cooled' } })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/review')
  await showPanel(page, 'storage', 'library')
  const s = panel(page, 'storage')
  await expect(s.getByTestId('storage-frames-left')).toContainText(/more frames? of .* of exposure/)
  await expect(s).not.toContainText('fps')
  await expect(s).not.toContainText('of recording')
})
