import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Sky sheet follows the profile (milestone I10, ADR 0021): the profile chooses the first tab and the order of the bodies, and it never hides or locks
// anything. The profile is set through the real simulator API; the sky's own routes are answered by the test (the simulators have no sky pack).

const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const json = (route: import('@playwright/test').Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })

async function open(page: Page, profile: string) {
  await put(page, '/profile', { id: profile })
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 503, { error: 'no data', key: 'error.sky.no_data' }))
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByTestId('sky-entry').click()
  await expect(page.getByTestId('sky-sheet')).toBeVisible()
}

test.describe('Sky sheet and the profile', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await page.addInitScript(() => localStorage.removeItem('rf-sky-recents'))
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }); await put(page, '/profile', { id: 'sun_ha' }) })

  for (const p of ['sun_white', 'sun_ha']) {
    test(`${p}: opens on the solar system with the Sun's safety words up front; search stays available`, async ({ page }) => {
      await open(page, p)
      await expect(page.getByTestId('sky-solar')).toBeVisible()
      await expect(page.getByTestId('sky-sun-safety')).toContainText('solar filter')
      await expect(page.getByTestId('sky-solar-row').first()).toHaveAttribute('data-body', 'sun')
      await expect(page.getByTestId('sky-search')).toBeEnabled()
      await page.getByTestId('sky-tab-recent').click()
      await expect(page.getByTestId('sky-home')).toContainText('A name or a number still finds')
      const w = await page.evaluate(() => [document.documentElement.scrollWidth, window.innerWidth])
      expect(w[0]).toBeLessThanOrEqual(w[1])
    })
  }

  test('moon: the Moon is the first row and says its phase', async ({ page }) => {
    await open(page, 'moon')
    await expect(page.getByTestId('sky-solar-row').first()).toHaveAttribute('data-body', 'moon')
    await expect(page.getByTestId('sky-moon-line')).toContainText(/% lit, (waxing|waning)/)
    await expect(page.getByTestId('sky-sun-safety')).toHaveCount(0)
  })

  test('planet: the planets that are up come first, highest first; a body is never locked', async ({ page }) => {
    await open(page, 'planet')
    const rows = page.getByTestId('sky-solar-row')
    await expect(rows.first()).not.toHaveAttribute('data-body', 'sun')
    const alts = await page.evaluate(async () => (await (await fetch('/api/status')).json()).sky_targets.filter((b: { id: string }) => b.id !== 'sun' && b.id !== 'moon').map((b: { id: string; altitude_deg: number }) => [b.id, b.altitude_deg]))
    const up = (alts as [string, number][]).filter((a) => a[1] >= 0).sort((a, b) => b[1] - a[1]).map((a) => a[0])
    if (up.length) await expect(rows.first()).toHaveAttribute('data-body', up[0])
    await rows.first().click()
    await expect(page).toHaveURL(/#sky\/body%3A/)
  })

  test('other: deep sky leads, the solar system is the last tab and still opens', async ({ page }) => {
    await open(page, 'other')
    await expect(page.getByTestId('sky-solar')).toHaveCount(0)
    await expect(page.getByTestId('sky-sheet').getByRole('tab').first()).toHaveAttribute('data-testid', 'sky-tab-recent')
    await page.getByTestId('sky-tab-solar').click()
    await expect(page.getByTestId('sky-solar')).toBeVisible()
    await expect(page.getByTestId('sky-sun-safety')).toHaveCount(0)
  })
})
