import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { overflowing } from './overflow'

// An unguided night by hand on the simulators: the test exposure and the screen's stretch in Live view, one target in the Target form, Start, Pause and
// Abort in Run state. Runs on the deep-sky server (see playwright.config.ts).
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const preview = async (page: Page) => (await page.request.get('/api/preview')).json()
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
})
test.afterEach(async ({ page }) => {
  await stopCapture(page)
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } })
  await page.request.put('/api/preview', { data: { stretch: false } })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

// the Monitor has no Video or Still: the mode is chosen in the Sequence's Target form, then the person goes back to the Monitor
const still = async (page: Page) => {
  await page.getByTestId('ds-nav-sequence').click()
  await panel(page, 'target_form').getByRole('radio', { name: 'Still' }).click()
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
  await page.getByTestId('ds-nav-monitor').click()
}

test('a test exposure, the faint stretch and the histogram', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the picture only')
  await page.getByTestId('ds-nav-monitor').click()
  const live = panel(page, 'live_view')
  await still(page)
  await live.getByLabel('Long exposure time').selectOption('1')
  await expect.poll(async () => (await status(page)).camera.controls.find((c: { id: string }) => c.id === 'exposure_us').value).toBe(1_000_000)
  await live.getByTestId('ds-expose').click()
  await expect.poll(async () => (await status(page)).camera.picture_ready).toBe(true)
  await live.getByRole('radio', { name: 'Faint' }).click()
  await expect.poll(() => preview(page)).toEqual({ stretch: true, faint: true })
  await live.getByRole('radio', { name: 'Off' }).click()
  await expect.poll(() => preview(page)).toEqual({ stretch: false, faint: false })
  await live.getByRole('button', { name: 'Histogram' }).click()
  await expect(live.getByTestId('ds-histogram')).toBeVisible()
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('the Monitor has no Video and follows a running sequence with a progress bar', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the sequence is not on a phone')
  await page.getByTestId('ds-nav-monitor').click()
  await still(page)
  const live = panel(page, 'live_view')
  await expect(live.getByRole('radio', { name: 'Video' })).toHaveCount(0)
  await expect(live.getByTestId('ds-follow')).toHaveCount(0)
  await live.getByLabel('Long exposure time').selectOption('1')
  await panel(page, 'run_state').getByTestId('ds-start').click()
  await expect.poll(async () => (await status(page)).capture.state).toBe('sequence')
  const bar = live.getByTestId('ds-follow')
  await expect(bar).toBeVisible()
  await expect(bar).toContainText(/Frame \d+ of 30/)
  await expect(bar).toHaveAttribute('aria-valuemax', '1')
})

test('the target form starts FITS frames with the name, and Run state counts them', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the sequence is not on a phone')
  await page.getByTestId('ds-nav-monitor').click()
  await still(page)
  // the exposure of a run by hand with no target is the camera's, set in the Live view
  await panel(page, 'live_view').getByLabel('Long exposure time').selectOption('1')
  await page.getByTestId('ds-nav-sequence').click()
  const form = panel(page, 'target_form')
  await form.getByLabel('Name of the files').fill('M 42')
  await form.getByLabel('Frames 1').fill('3')
  await form.getByLabel('Frames 1').press('Enter')
  await expect(form.getByRole('radio', { name: 'One FITS per frame' })).toBeChecked()
  await expect(form.getByTestId('ds-total')).toHaveText('3 × 1 s = 3 s of exposure')
  const sent = page.waitForRequest((r) => r.url().endsWith('/api/capture/sequence') && r.method() === 'POST')
  await form.getByTestId('ds-form-start').click()
  expect((await sent).postDataJSON()).toEqual({ name: 'M 42', frames: 3, format: 'fits' })
  // idle also is the state before the sequence has started: wait for the finished sequence (its folder named after the target), not for idle alone
  await expect.poll(async () => { const c = (await status(page)).capture; return c.state === 'idle' && String(c.last_file ?? '').includes('M_42') }, { timeout: 30_000 }).toBe(true)
  const file = (await status(page)).capture.last_file as string
  const list = await (await page.request.get(`/api/files/list?path=${encodeURIComponent(file)}`)).json()
  expect(list.entries.filter((e: { name: string }) => e.name.endsWith('.fits'))).toHaveLength(3)
})

test('the hand run starts in Run state; the run bar pauses it and asks before Abort', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'no Start on a phone')
  await page.getByTestId('ds-nav-monitor').click()
  await still(page)
  await panel(page, 'live_view').getByLabel('Long exposure time').selectOption('1')
  const run = panel(page, 'run_state')
  await expect(run.getByTestId('ds-start')).toHaveText('Start 30 frames')
  await run.getByTestId('ds-start').click()
  await expect.poll(async () => (await status(page)).capture.state).toBe('sequence')
  const bar = page.getByTestId('runbar')
  await bar.getByTestId('ds-pause').click()
  await expect.poll(async () => (await status(page)).capture.paused).toBe(true)
  await expect(bar.getByTestId('ds-pause')).toHaveText('Resume run')
  await bar.getByTestId('ds-pause').click()
  await expect.poll(async () => (await status(page)).capture.state).toBe('sequence')
  await expect(bar.getByTestId('ds-pause')).toHaveText('Pause run')
  await bar.getByTestId('runbar-more').click()
  await bar.getByTestId('ds-abort').click()
  await bar.getByRole('alertdialog').getByRole('button', { name: 'Stop', exact: true }).click()
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 30_000 }).toBe('idle')
})
