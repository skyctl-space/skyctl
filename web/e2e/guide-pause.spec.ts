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

test.describe('Pause corrections while recording', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    // the guiding settings are on the Track tab once something is being tracked
    await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
    try {
      await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { tracking: unknown }).tracking != null, { timeout: 15_000 }).toBe(true)
    } catch (e) {
      const st = (await (await page.request.get('/api/status')).json()) as any
      const ev = await (await page.request.get('/api/debug/events')).text()
      throw new Error('DIAG ' + JSON.stringify({ mean: st.camera?.mean, peak: st.camera?.peak, ctl: st.camera?.controls?.map((c: any) => [c.id, c.value]), flats: st.flats, sun: st.sun, tr: st.tracking, mt: st.mount?.tracking, foc: st.focuser, cap: st.capture?.state, ev: ev.slice(-1500) }))
    }
    const gp = await params(page)
    await page.request.put('/api/guiding/params', { data: { ...gp, pause_while_recording: false } })
  })
  test.afterEach(async ({ page }) => {
    const gp = await params(page)
    await page.request.put('/api/guiding/params', { data: { ...gp, pause_while_recording: false } })
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  })

  test('is off by default, is saved with the guiding settings and survives a reload', async ({ page }) => {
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

  test('an older client that does not send the field leaves the setting alone', async ({ page }) => {
    const gp = await params(page)
    await page.request.put('/api/guiding/params', { data: { ...gp, pause_while_recording: true } })
    const { pause_while_recording: _drop, ...without } = gp
    await page.request.put('/api/guiding/params', { data: without })
    expect((await params(page)).pause_while_recording).toBe(true)
  })

  test('is greyed with its reason for a planet, never hidden', async ({ page }) => {
    await page.request.put('/api/profile', { data: { id: 'planet' } })
    const sect = await openSettings(page)
    const box = sect.getByRole('checkbox', { name: 'Pause corrections while recording' })
    await expect(box).toBeDisabled()
    await expect(sect.getByText(/Not available here: a planet is recorded as one continuous video/)).toBeVisible()
  })
})
