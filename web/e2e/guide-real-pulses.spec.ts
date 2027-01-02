import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// "Real-length pulses" (Track tab, Guiding settings; issue #540): off by default, applied at once (it has its own route, not the Save button), kept
// after a reload, and it says that it works over USB only. What the pulses are is tested in the tracking crate's closed-loop tests.

type Gp = { window_s: number; deadband_px: number; gain: number; speed: number; fast_speed: number; fast_above_px: number; pause_while_recording?: boolean; real_pulses?: boolean }
const params = async (page: Page) => ((await (await page.request.get('/api/status')).json()) as { guide_params: Gp }).guide_params

async function openSettings(page: Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Track/ }).click()
  const sect = page.locator("[data-tour='guiding-settings']")
  if (!(await sect.evaluate((el) => (el as HTMLDetailsElement).open))) await sect.locator(':scope > summary').click()
  return sect
}

/**
 * The engine calls a picture "dark" (and measures nothing) when it is under a quarter of the light it learned (`bright_ref`), and once dark it stays
 * dark while the sensitivity is more than twice what it was when the dark began (the corona rule, `hold_dark`). A spec before this one in the same
 * server can leave that state behind (a short exposure or the flat scene), and a lit Sun is then "dark" for good: nothing is tracked and the Track tab
 * has nothing to show (main's shard 3, 2026-12-21). What a person does to get out of it is what this does: another profile and back forgets the
 * learned light, and a low sensitivity for the settling time (5 s, read from the engine, not waited for) judges the picture again. Nothing is loosened.
 */
async function forgetTheLightLearned(page: Page) {
  const st = async () => (await (await page.request.get('/api/status')).json()) as { camera: { controls: { id: string; value: number }[] } }
  const was = (id: string) => (async () => (await st()).camera.controls.find((c) => c.id === id)!.value)()
  const [exp, gain] = [await was('exposure_us'), await was('gain')]
  await page.request.put('/api/profile', { data: { id: 'moon' } })
  await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 50 } })
  await page.request.put('/api/camera/control', { data: { id: 'gain', value: 0 } })
  await expect.poll(async () => ((await (await page.request.get('/api/debug/state')).json()) as { seconds_since_exposure_change: number }).seconds_since_exposure_change, { timeout: 30_000 }).toBeGreaterThan(6)
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: exp } })
  await page.request.put('/api/camera/control', { data: { id: 'gain', value: gain } })
  // the light learned at the low sensitivity (the black level is not proportional to it) would call the lit picture dark again: forget it once more
  await page.request.put('/api/profile', { data: { id: 'moon' } })
  await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
}

test.describe('Real-length pulses', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await forgetTheLightLearned(page)
    await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { tracking: unknown }).tracking != null, { timeout: 15_000 }).toBe(true)
    await page.request.put('/api/guiding/real-pulses', { data: { enabled: false } })
  })
  test.afterEach(async ({ page }) => {
    await page.request.put('/api/guiding/real-pulses', { data: { enabled: false } })
  })

  test('is off by default, applies at once, survives a reload and says it is for USB @one-viewport', async ({ page }) => {
    const sect = await openSettings(page)
    const box = sect.getByRole('switch', { name: 'Real-length pulses' })
    await expect(box).not.toBeChecked()
    await expect(sect.getByText(/Used over USB only/)).toBeVisible()
    await box.check()
    await expect.poll(async () => (await params(page)).real_pulses).toBe(true)
    const again = await openSettings(page)
    await expect(again.getByRole('switch', { name: 'Real-length pulses' })).toBeChecked()
    await again.getByRole('switch', { name: 'Real-length pulses' }).uncheck()
    await expect.poll(async () => (await params(page)).real_pulses ?? false).toBe(false)
  })
})
