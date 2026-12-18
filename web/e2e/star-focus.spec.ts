import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Star size and autofocus on stars (Focus tab), on the simulated star field (Sim scene 4): the stars grow with the distance of the simulated focuser from
// its best position (4300), so the sweep has a known answer.

const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { focuser: { position: number } | null; star_focus: { phase: string; pass: number; passes: number; best: number | null; message: string } | null }
const put = async (page: Page, path: string, data: unknown) => { const r = await page.request.put(`/api${path}`, { data }); if (!r.ok() && !path.includes('manual-exposure')) throw new Error(`${path}: ${await r.text()}`); return r }

test.describe('star size and autofocus on stars', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page); await page.request.post('/api/focuser/close') })
  test.afterEach(async ({ page }) => {
    await page.request.post('/api/night/autofocus/stop', { data: {} })
    await stopCapture(page)
    await page.request.post('/api/focuser/close')
    await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
    await put(page, '/camera/manual-exposure', { enabled: false })
    await put(page, '/camera/control', { id: 'exposure_us', value: 2000 })
    await page.evaluate(() => localStorage.removeItem('rf.exposureMode')).catch(() => {})
    await put(page, '/profile', { id: 'sun_ha' })
  })
  // The page owns the exposure mode (it keeps it in the browser and pushes it): Still and two seconds are chosen on the page, like a person does.
  const stars = async (page: Page) => {
    await put(page, '/profile', { id: 'other' })
    await put(page, '/camera/control', { id: 'sim_scene', value: 4 })
    await page.goto('/')
    await page.getByRole('radiogroup', { name: 'Exposure mode' }).getByRole('radio', { name: 'Still' }).click()
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure).toBe(true)
    await put(page, '/camera/control', { id: 'exposure_us', value: 2_000_000 })
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean; controls: { id: string; value: number }[] } }).camera.controls.find((c) => c.id === 'exposure_us')?.value).toBe(2_000_000)
    await page.getByRole('tab', { name: /^Focus/ }).click()
  }

  test('on the Sun profile the star size is greyed with its reason and the Sun autofocus is unchanged', async ({ page }) => {
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await page.goto('/')
    await page.getByRole('tab', { name: /^Focus/ }).click()
    await page.getByText('Star size', { exact: true }).click()
    await expect(page.getByTestId('star-size-measure')).toBeDisabled()
    await expect(page.getByText('Star size is measured on stars: choose the Other profile')).toBeVisible()
    await expect(page.getByRole('switch', { name: 'Then a finer pass' })).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Start autofocus', exact: true })).toBeVisible()
  })

  test('the star size is a number with a count, and shows none where there are no stars', async ({ page }) => {
    await stars(page)
    // Still mode takes a picture only when asked: two seconds of exposure, then the measure has something to read
    await page.request.post('/api/camera/expose')
    await expect.poll(async () => (await (await page.request.get('/api/focus/star-size')).json()).measured, { timeout: 30_000 }).toBe(true)
    await page.getByTestId('star-size-measure').click()
    await expect(page.getByTestId('star-size-result')).toContainText('Median of', { timeout: 30_000 })
    await expect(page.getByTestId('star-size-result')).toContainText('HFR')
    await expect(page.getByTestId('star-size-result')).toContainText('FWHM')
    const v = await (await page.request.get('/api/focus/star-size')).json()
    expect(v.measured).toBe(true)
    expect(v.stars).toBeGreaterThan(20)
    expect(v.hfr_px).toBeGreaterThan(1.5)
    expect(v.hfr_px).toBeLessThan(4)
    // the Sun scene has no stars: no number, a reason
    await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
    await expect.poll(async () => { await page.request.post('/api/camera/expose'); await new Promise((r) => setTimeout(r, 1500)); return (await (await page.request.get('/api/focus/star-size')).json()).measured }, { timeout: 60_000 }).toBe(false)
  })

  test('autofocus on stars sweeps, then a finer pass, and ends within a few steps of the best focus', async ({ page }) => {
    test.setTimeout(300_000)
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await stars(page)
    await expect(page.getByRole('switch', { name: 'Then a finer pass' })).toBeChecked()
    await expect(page.getByTestId('autofocus-start'), await page.locator('#af-why').textContent({ timeout: 3000 }).catch(() => 'no reason line')).toBeEnabled({ timeout: 20_000 })
    await page.getByTestId('autofocus-start').click()
    await expect(page.getByTestId('star-autofocus')).toBeVisible({ timeout: 30_000 })
    await expect.poll(async () => (await status(page)).star_focus?.phase, { timeout: 240_000 }).not.toBe('running')
    const s = (await status(page)).star_focus!
    expect(s.message).toContain('Focused')
    expect(s.phase).toBe('done')
    expect(s.passes).toBe(2)
    expect(Math.abs(s.best! - 4300)).toBeLessThan(60)
    await expect(page.getByTestId('star-autofocus-result')).toContainText('Focused')
  })
})
