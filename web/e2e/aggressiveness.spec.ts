import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Aggressiveness slider (Track tab, first control of Guiding settings): one number from gentle to firm sets the guiding window, dead band, gain and fast
// threshold through PUT /api/guiding/aggressiveness (the mapping is in crates/tracking/src/aggressiveness.rs and is unit-tested there). It is
// remembered per profile, explains itself when it is greyed, and the older five-number route keeps working.

type Gp = { window_s: number; deadband_px: number; gain: number; speed: number; fast_speed: number; fast_above_px: number }
const params = async (page: Page) => ((await (await page.request.get('/api/status')).json()) as { guide_params: Gp }).guide_params

/** Aggressiveness is the first control of Guiding settings, a closed row. */
async function openGuidingSettings(page: Page) {
  const row = page.locator("[data-tour='guiding-settings']")
  if (!(await row.evaluate((e) => (e as HTMLDetailsElement).open))) await row.locator(':scope > summary').click()
}

async function openTrack(page: Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Track/ }).click()
  await openGuidingSettings(page)
  return page.getByTestId('aggressiveness')
}

test.describe('Aggressiveness', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    // what an earlier test remembered per profile
    for (const id of ['sun_white', 'sun_ha', 'moon', 'planet', 'other']) await page.request.put('/api/ui', { data: { key: `guiding.aggressiveness.${id}`, value: null } })
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
    await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { tracking: unknown }).tracking != null, { timeout: 15_000 }).toBe(true)
    await page.request.put('/api/guiding/params', { data: { window_s: 10, deadband_px: 3, gain: 0.7, speed: 0.2, fast_speed: 0.8, fast_above_px: 20 } })
  })
  test.afterEach(async ({ page }) => {
    await page.request.put('/api/guiding/params', { data: { window_s: 10, deadband_px: 3, gain: 0.7, speed: 0.2, fast_speed: 0.8, fast_above_px: 20 } })
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  })

  test('sits at Balanced, gentle sets the four numbers at once and leaves the speeds alone', async ({ page }) => {
    const box = await openTrack(page)
    await expect(box.getByTestId('aggr-zone')).toHaveText('Balanced')
    const slider = box.getByRole('slider')
    await slider.focus()
    await page.keyboard.press('Home')
    await expect(box.getByTestId('aggr-zone')).toHaveText('Gentle')
    await expect.poll(async () => (await params(page)).gain).toBe(0.25)
    const gp = await params(page)
    expect(gp).toMatchObject({ window_s: 30, deadband_px: 8, fast_above_px: 40, speed: 0.2, fast_speed: 0.8 })
    // the numbers are under a disclosure
    await box.getByText('The numbers behind it').click()
    await expect(box.getByTestId('aggr-numbers')).toContainText('30 s')
    await expect(box.getByTestId('aggr-numbers')).toContainText('25 %')
    await slider.focus()
    await page.keyboard.press('End')
    await expect.poll(async () => (await params(page)).gain).toBe(0.9)
    await expect(box.getByTestId('aggr-zone')).toHaveText('Firm')
  })

  test('the Windy night button is a gentle preset, and the choice is remembered after a reload', async ({ page }) => {
    const box = await openTrack(page)
    await box.getByRole('button', { name: 'Windy night' }).click()
    await expect.poll(async () => (await params(page)).window_s).toBeGreaterThan(20)
    const gp = await params(page)
    expect(gp.gain).toBeLessThan(0.4)
    // the page keeps its settings a moment before it saves them
    await expect.poll(async () => ((await (await page.request.get('/api/ui')).json()) as Record<string, { level: number } | null>)['guiding.aggressiveness.sun_ha']?.level).toBe(15)
    await page.reload()
    await page.getByRole('tab', { name: /^Track/ }).click()
    await openGuidingSettings(page)
    await expect(page.getByTestId('aggressiveness').getByRole('slider')).toHaveValue('15')
    await expect(page.getByTestId('aggr-zone')).toHaveText('Gentle')
  })

  test('numbers set by hand show as Custom, and the slider takes over again when moved', async ({ page }) => {
    const box = await openTrack(page)
    await box.getByRole('button', { name: 'Windy night' }).click()
    await expect.poll(async () => (await params(page)).gain).toBeLessThan(0.4)
    await page.request.put('/api/guiding/params', { data: { window_s: 12, deadband_px: 4, gain: 0.6, speed: 0.2, fast_speed: 0.8, fast_above_px: 20 } })
    await expect(box.getByTestId('aggr-zone')).toHaveText('Custom')
    await expect(box.getByTestId('aggr-note')).toContainText('set by hand')
    await box.getByRole('slider').focus()
    await page.keyboard.press('Home')
    await expect.poll(async () => (await params(page)).window_s).toBe(30)
  })

  test('on the Moon the firm end is the Moon standard and the note says why', async ({ page }) => {
    await page.request.put('/api/profile', { data: { id: 'moon' } })
    const box = await openTrack(page)
    await expect(box.getByRole('slider')).toHaveValue('100')
    await expect(box.getByTestId('aggr-zone')).toHaveText('Standard')
    await expect(box.getByTestId('aggr-note')).toContainText('never acts below 25 px')
    await box.getByRole('slider').focus()
    await page.keyboard.press('Home')
    await expect.poll(async () => (await params(page)).gain).toBe(0.15)
    expect(await params(page)).toMatchObject({ window_s: 40, deadband_px: 30, fast_above_px: 150 })
  })

  test('the route refuses a level out of range and the five-number route still works', async ({ page }) => {
    const bad = await page.request.put('/api/guiding/aggressiveness', { data: { level: 150 } })
    expect(bad.status()).toBe(400)
    const ok = await page.request.put('/api/guiding/aggressiveness', { data: { level: 50 } })
    expect(ok.ok()).toBe(true)
    expect(await ok.json()).toMatchObject({ level: 50, baseline: 'standard', window_s: 10, deadband_px: 3, gain: 0.7, fast_above_px: 20 })
    const put = await page.request.put('/api/guiding/params', { data: { window_s: 20, deadband_px: 6, gain: 0.5, speed: 0.2, fast_speed: 0.8, fast_above_px: 30 } })
    expect(put.ok()).toBe(true)
    expect(await params(page)).toMatchObject({ window_s: 20, deadband_px: 6, gain: 0.5 })
  })
})
