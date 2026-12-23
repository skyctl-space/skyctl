import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// No live video in deep sky (owner, 2026-12-22): the screen keeps the camera in single exposures by itself, asks nobody to switch anything, leaves a recording
// alone, and gives the camera its video setting back when the box returns to the solar screen. Runs on the deep-sky server against the simulators.
const camera = async (page: Page) => (await (await page.request.get('/api/status')).json()).camera
const single = async (page: Page) => (await camera(page)).manual_exposure as boolean
const exposure = async (page: Page) => (await camera(page)).controls.find((c: { id: string }) => c.id === 'exposure_us').value as number

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await stopCapture(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } })
})

test('the screen puts the camera in single exposures by itself, on a phone too, and the solar screen gets its video back', async ({ page }, info) => {
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect.poll(() => single(page)).toBe(true)
  await expect.poll(() => exposure(page)).toBeGreaterThan(1_000_000)
  await expect(page.getByTestId('switch-to-still')).toHaveCount(0)
  // something puts it back on video (a run that ended, another program): the screen takes it again
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await expect.poll(() => single(page), { timeout: 15_000 }).toBe(true)
  if (!info.project.name.includes('phone')) {
    for (const ws of ['monitor', 'frame', 'equipment', 'sequence']) {
      await page.goto(`/#/${ws}`)
      await expect(page.getByTestId('deepsky')).toBeVisible()
      await expect(page.getByRole('radio', { name: /^(Video|Still)$/ })).toHaveCount(0)
      await expect(page.getByText(/Switch to Still|Video mode|in Still/)).toHaveCount(0)
    }
  }
  await page.request.put('/api/box', { data: { mode: 'solar' } })
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
  await expect.poll(() => single(page), { timeout: 15_000 }).toBe(false)
  await expect.poll(() => exposure(page)).toBe(2000)
})

test('a recording is left as it is', async ({ page }) => {
  await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 500, format: 'fits' } })).ok()).toBe(true)
  const puts: string[] = []
  page.on('request', (r) => { if (r.url().endsWith('/api/camera/manual-exposure')) puts.push(r.method()) })
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect(page.getByTestId('ds-stop-motion').first()).toBeVisible()
  expect(await single(page)).toBe(false)
  expect(puts).toEqual([])
})
