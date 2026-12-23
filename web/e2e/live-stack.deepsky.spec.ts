import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { overflowing } from './overflow'
import { showPanel } from './panel-menu'

// The live stack (EAA, slices S2 and S3): Start in the Monitor's Live stack card, the Live view switches to the stack with chips on it, Stretch and Colour,
// Stack / Last frame, Snapshot, Reset stack with Undo, Stop. On the simulated star field (Sim scene 4); a phone reads, an iPad has the same card.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const card = (page: Page) => page.locator('[data-panel="ds.live_stack"]')

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  // the simulated colour camera: the stack is three planes and Colour has something to choose
  await page.request.post('/api/camera/close')
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_osc' } })
  await expect.poll(async () => (await status(page)).camera?.width ?? 0, { timeout: 30_000 }).toBeGreaterThan(0)
  await put(page, '/profile', { id: 'other' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 4 })
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/live-stack/stop')
  await stopCapture(page)
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/camera/control', { id: 'exposure_us', value: 2000 })
  await put(page, '/profile', { id: 'sun_ha' })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

async function open(page: Page, w: number, h: number) {
  await page.setViewportSize({ width: w, height: h })
  await page.goto('/#/monitor')
  // the Monitor's column holds Guiding and Image history (cohesion K3): the Live stack is shown from the menu until the map starts it
  await showPanel(page, 'live_stack', 'guiding')
}

test('Start stacks the frames, the Live view shows the stack, and the display choices, Snapshot, Reset, Undo and Stop work', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads only')
  await open(page, 1440, 900)
  await expect(card(page).getByTestId('ds-ls-start')).toBeEnabled() // (an earlier test's stack may still be on the box: the state line is not checked here)
  await card(page).getByTestId('ds-ls-length').selectOption('2')
  await card(page).getByTestId('ds-ls-start').click()
  await expect(card(page).getByTestId('ds-ls-state')).toHaveText('Stacking', { timeout: 30_000 })
  await expect(card(page).getByTestId('ds-ls-frames')).toContainText(/[2-9]\d* frames|\d{2,} frames/, { timeout: 60_000 })
  await expect(page.getByTestId('ds-stack-picture')).toBeVisible()
  const chips = page.getByTestId('ds-stack-chips')
  await expect(chips.locator('[data-chip=stack]')).toContainText('of light')
  await expect(chips.locator('[data-chip=aligned]')).toContainText('stars')
  // the picture is a real JPEG of the stack
  const r = await page.request.get('/api/live-stack/picture')
  expect(r.status()).toBe(200)
  expect((await r.body()).subarray(0, 2).toString('hex')).toBe('ffd8')
  // display: a colour camera offers all three, the choice is the box's
  await card(page).getByTestId('ds-ls-stretch-strong').click()
  await expect.poll(async () => (await status(page)).live_stack?.stretch).toBe('strong')
  await card(page).getByTestId('ds-ls-colour-mono').click()
  await expect.poll(async () => (await status(page)).live_stack?.colour_mode).toBe('mono')
  // Last frame brings the stream back
  await card(page).getByTestId('ds-ls-view-last').click()
  await expect(page.getByTestId('ds-stack-picture')).toHaveCount(0)
  await card(page).getByTestId('ds-ls-view-stack').click()
  await expect(page.getByTestId('ds-stack-picture')).toBeVisible()
  // Focus assist measures and marks the last frame, so the stack is not laid over it
  await page.getByTestId('ds-fa-toggle').click()
  await expect(page.getByTestId('ds-stack-picture')).toHaveCount(0)
  await page.getByTestId('ds-view-follow').click()
  await expect(page.getByTestId('ds-stack-picture')).toBeVisible()
  // Snapshot says where it saved
  await card(page).getByTestId('ds-ls-snapshot').click()
  await expect(card(page).getByTestId('ds-ls-saved')).toContainText(/Saved: stacks\/.*\.png/, { timeout: 30_000 })
  // Stop, then Reset and Undo
  await card(page).getByTestId('ds-ls-stop').click()
  await expect(card(page).getByTestId('ds-ls-state')).toContainText('Stopped', { timeout: 30_000 })
  const n = (await status(page)).live_stack.frames_added
  await card(page).getByTestId('ds-ls-reset').click()
  await expect.poll(async () => (await status(page)).live_stack.frames_added).toBe(0)
  await card(page).getByTestId('ds-ls-undo').click()
  await expect.poll(async () => (await status(page)).live_stack.frames_added).toBe(n)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('Start is greyed with its reason while a recording runs', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads only')
  await open(page, 1440, 900)
  await page.request.post('/api/capture/sequence', { data: { frames: 100000, format: 'fits' } })
  await expect.poll(async () => (await status(page)).capture.state).toBe('sequence')
  await expect(card(page).getByTestId('ds-ls-start')).toBeDisabled()
  await expect(card(page).getByTestId('ds-ls-why')).toContainText('stop it first')
})

test('an iPad has the card and nothing runs off the screen', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the tablet layout')
  await open(page, 1024, 768)
  await expect(card(page).getByTestId('ds-ls-state')).toBeVisible()
  await page.request.post('/api/live-stack/start', { data: { exposure_s: 2 } })
  await expect(page.getByTestId('ds-stack-picture')).toBeVisible({ timeout: 60_000 })
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('a phone shows the state and the counts, with no button', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await page.request.post('/api/live-stack/start', { data: { exposure_s: 2 } })
  await expect.poll(async () => (await status(page)).live_stack?.frames_added ?? 0, { timeout: 60_000 }).toBeGreaterThan(0)
  await page.goto('/')
  await expect(card(page).getByTestId('ds-ls-state')).toBeVisible()
  await expect(card(page).getByTestId('ds-ls-frames')).toContainText('frame')
  await expect(card(page).getByRole('button')).toHaveCount(0)
})
