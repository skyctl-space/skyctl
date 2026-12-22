import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Focus panel's daytime hint: advisory only (the box never refuses by the clock), from status.sky_sun.
test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone has no docks')
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.post('/api/focuser/close')
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  await page.setViewportSize({ width: 1440, height: 900 })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.request.post('/api/focuser/close')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const withSun = async (page: import('@playwright/test').Page, altitude: number) => {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.sky_sun = { altitude_deg: altitude, azimuth_deg: 180, ra_hours: 6, dec_deg: 23, hour_angle_h: 0, minutes_to_meridian: 0 }; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  // the page's socket opened in beforeEach, before this route existed: open it again so every status the page sees carries the faked Sun
  await page.reload()
}
const open = async (page: import('@playwright/test').Page) => {
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  const toggle = page.getByTestId('pc-ds.focus')
  await expect(toggle).toBeVisible()
  if ((await toggle.getAttribute('aria-expanded')) === 'false') await toggle.click()
}

test('with the Sun up the Focus panel says stars are hard to find and Start stays available', async ({ page }) => {
  await withSun(page, 30)
  await open(page)
  await expect(page.getByTestId('ds-focus-day')).toContainText('stars are hard to find')
  await expect(page.getByTestId('ds-focus-start')).toBeDisabled() // greyed only for Still mode here, never for the clock
  await expect(page.locator('#ds-focus-why')).not.toContainText('Sun')
})

test('with the Sun well below the horizon there is no hint', async ({ page }) => {
  await withSun(page, -30)
  await open(page)
  await expect(page.getByTestId('ds-focus')).toBeVisible()
  await expect(page.getByTestId('ds-focus-day')).toHaveCount(0)
})
