import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { skyName } from '../src/sky/darkness'

// Sky darkness (#1391): set in Settings > Site and clock (and asked once, skippably, in the first-time setup), kept on the box with the site, named on the
// Site section's line. The ranking line and "faint, <sky>" on Targets are in targets.deepsky.spec.ts's neighbour below (they need the deep-sky server).

const darkness = async (page: Page) => (await page.request.get('/api/sky/darkness')).json()

test.describe('sky darkness', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  })
  test.afterEach(async ({ page }) => { await page.request.put('/api/sky/darkness', { data: { level: 'unknown' } }) })

  test('the sky in words: a level, a meter reading, or nothing', () => {
    expect(skyName({ level: 'suburb', sqm: null })).toBe('suburb')
    expect(skyName({ level: 'dark', sqm: 20.4 })).toBe('SQM 20.4')
    expect(skyName({ level: 'unknown', sqm: null })).toBeNull()
    expect(skyName(null)).toBeNull()
  })

  test('Settings, Site and clock: five choices, Not set first and on; a choice is kept on the box and named in the section', async ({ page }) => {
    await page.goto('/#settings/site')
    const box = page.getByTestId('sky-darkness')
    await expect(box).toBeVisible()
    await expect(box.getByRole('radio')).toHaveCount(5)
    await expect(page.getByTestId('sky-darkness-unknown')).toHaveAttribute('aria-checked', 'true')
    await page.getByTestId('sky-darkness-suburb').click()
    await expect(page.getByTestId('sky-darkness-suburb')).toHaveAttribute('aria-checked', 'true')
    await expect.poll(async () => (await darkness(page)).level).toBe('suburb')
    for (const r of await box.getByRole('radio').all()) expect((await r.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    await page.reload()
    await expect(page.getByTestId('sky-darkness-suburb')).toHaveAttribute('aria-checked', 'true')
    await page.getByTestId('sky-darkness-unknown').click()
    await expect.poll(async () => (await darkness(page)).set).toBe(false)
  })

  test('a meter reading replaces the level; emptying the box takes it away; a reading outside the range is refused and says so', async ({ page }) => {
    await page.goto('/#settings/site')
    await page.getByTestId('sky-darkness-rural').click()
    const sqm = page.getByTestId('sky-darkness-sqm')
    const saved = () => page.waitForResponse((r) => r.url().includes('/api/sky/darkness') && r.request().method() === 'PUT')
    await Promise.all([saved(), sqm.fill('20.4').then(() => sqm.press('Enter'))])
    await expect.poll(async () => (await darkness(page)).sqm).toBe(20.4)
    expect((await darkness(page)).sky_mag_arcsec2).toBe(20.4)
    await Promise.all([saved(), sqm.fill('').then(() => sqm.press('Enter'))])
    await expect.poll(async () => (await darkness(page)).sqm).toBeNull()
    await Promise.all([saved(), sqm.fill('40').then(() => sqm.press('Enter'))])
    await expect(page.getByTestId('sky-darkness').getByRole('alert')).toBeVisible()
    expect((await darkness(page)).sqm).toBeNull()
  })

  test('the first-time setup asks once after the site and lets it be left alone', async ({ page }) => {
    await page.goto('/#settings/box')
    await page.getByRole('button', { name: 'Run setup again' }).click()
    const next = page.locator('.modal-foot button.primary')
    await expect(page.locator('[data-wiz-heading]').first()).toHaveText('Name this computer')
    await next.click() // the mode, then the place
    await expect(page.locator('[data-wiz-heading]').first()).not.toHaveText('Name this computer')
    await next.click()
    await expect(page.getByTestId('setup-place')).toBeVisible()
    await expect(page.getByTestId('setup-darkness')).toBeVisible()
    await page.getByTestId('sky-darkness-city').click()
    await expect.poll(async () => (await darkness(page)).level).toBe('city')
    await page.getByTestId('sky-darkness-unknown').click()
    await expect.poll(async () => (await darkness(page)).level).toBe('unknown')
  })
})
