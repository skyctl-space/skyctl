import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { needArtifact, serveArtifact } from './skyview'
import { DENSITY_OFFSET } from '../src/sky/starDensity'
import { viewLayers } from '../src/sky/views'

// Star density (Settings > Sky): Fewer / Standard / More shift the map's limiting magnitude, which follows the field of view, by -1 / 0 / +1.

test('the shift is -1, 0, +1 magnitudes and reaches the layers handed to the map only when asked for', () => {
  expect(DENSITY_OFFSET).toEqual({ fewer: -1, standard: 0, more: 1 })
  expect(viewLayers('sheet', {})).toEqual({ horizon_fill: true })
  expect(viewLayers('sheet', {}, 'off', 0).star_offset).toBe(0)
  expect(viewLayers('sheet', {}, 'on', -1).star_offset).toBe(-1)
})

test.describe('on the page', () => {
  test.setTimeout(120_000)
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
    await page.addInitScript(() => { localStorage.removeItem('rf-sky-star-density'); localStorage.removeItem('rf-sky-recents'); localStorage.removeItem('rf-sky-panel') })
  })

  test('Settings > Sky has the control: Standard by default, the choice is kept on this device', async ({ page }) => {
    await page.goto('/#settings/sky')
    const box = page.getByTestId('sky-density-setting')
    await expect(box.getByRole('radio')).toHaveCount(3)
    await expect(box.getByRole('radio', { name: 'Standard' })).toBeChecked()
    await box.getByRole('radio', { name: 'Fewer' }).click()
    expect(await page.evaluate(() => localStorage.getItem('rf-sky-star-density'))).toBe('fewer')
    await box.getByRole('radio', { name: 'More' }).click()
    expect(await page.evaluate(() => localStorage.getItem('rf-sky-star-density'))).toBe('more')
    await box.getByRole('radio', { name: 'Standard' }).click()
    expect(await page.evaluate(() => localStorage.getItem('rf-sky-star-density'))).toBeNull()
  })

  test('the choice reaches the component as star_offset, and Standard puts it back to 0', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await page.addInitScript(() => localStorage.setItem('rf-sky-star-density', 'fewer'))
    await page.goto('/#sky')
    const el = page.locator('sky-view')
    await expect.poll(() => page.getByTestId('sky-map').getAttribute('data-state'), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => el.evaluate((e: any) => e.layers.star_offset), { timeout: 30_000 }).toBe(-1)
    await page.evaluate(() => { localStorage.removeItem('rf-sky-star-density'); window.dispatchEvent(new Event('skyctl-star-density')) })
    await expect.poll(() => el.evaluate((e: any) => e.layers.star_offset), { timeout: 30_000 }).toBe(0)
  })
})
