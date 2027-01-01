import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// "Pause corrections while recording" (Track tab, Guiding settings): off by default, saved with the other guiding settings, kept after a
// reload, greyed with its reason for a planet (ADR 0021). The engine's behaviour is tested in the engine and tracking tests.

type Gp = { window_s: number; deadband_px: number; gain: number; speed: number; fast_speed: number; fast_above_px: number; pause_while_recording?: boolean }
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

test.describe('Pause corrections while recording', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await forgetTheLightLearned(page)
    // the guiding settings are on the Track tab once something is being tracked
    await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { tracking: unknown }).tracking != null, { timeout: 15_000 }).toBe(true)
    const gp = await params(page)
    await page.request.put('/api/guiding/params', { data: { ...gp, pause_while_recording: false } })
  })
  test.afterEach(async ({ page }) => {
    const gp = await params(page)
    await page.request.put('/api/guiding/params', { data: { ...gp, pause_while_recording: false } })
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  })

  test('is off by default, is saved with the guiding settings and survives a reload @one-viewport', async ({ page }) => {
    const sect = await openSettings(page)
    const box = sect.getByRole('checkbox', { name: 'Pause corrections while recording' })
    await expect(box).not.toBeChecked()
    await expect(sect.getByText('Corrections are sent between bursts, not while frames are being recorded.')).toBeVisible()
    await expect(sect.getByText(/one continuous video/)).toBeVisible()
    await box.check()
    await sect.getByRole('button', { name: /^Save/ }).click()
    await expect.poll(async () => (await params(page)).pause_while_recording).toBe(true)
    const again = await openSettings(page)
    await expect(again.getByRole('checkbox', { name: 'Pause corrections while recording' })).toBeChecked()
  })

  test('an older client that does not send the field leaves the setting alone @one-viewport', async ({ page }) => {
    const gp = await params(page)
    await page.request.put('/api/guiding/params', { data: { ...gp, pause_while_recording: true } })
    const { pause_while_recording: _drop, ...without } = gp
    await page.request.put('/api/guiding/params', { data: without })
    expect((await params(page)).pause_while_recording).toBe(true)
  })

  test('is greyed with its reason for a planet, never hidden @one-viewport', async ({ page }) => {
    await page.request.put('/api/profile', { data: { id: 'planet' } })
    const sect = await openSettings(page)
    const box = sect.getByRole('checkbox', { name: 'Pause corrections while recording' })
    await expect(box).toBeDisabled()
    await expect(sect.getByText(/Not available here: a planet is recorded as one continuous video/)).toBeVisible()
  })
})
