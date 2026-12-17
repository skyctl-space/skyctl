import { expect, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// A card that goes on below its edge says so (data-more: the fade and the arrow), and stops saying it at the end of the scroll.

const json = (route: Route, body: unknown) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(body) })
const NOW = Math.floor(Date.now() / 1000)
const m31 = { id: 'dso:NGC 224', name: 'NGC 224', names: ['NGC 224', 'M 31', 'Andromeda Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.712, dec_deg: 41.27, mag: 3.4, size_arcmin: [177.8, 69.7], pa_deg: 35, constellation: 'And', copies_catalogue: false }
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: -20, az_deg: 20, above_limit: false }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 58, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 40 } }

test('the card says that it goes on below, until its end is reached', async ({ page }) => {
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
  await page.setViewportSize({ width: 320, height: 568 })
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, { object: m31, visibility: vis }))
  await page.goto('/#sky/dso%3ANGC%20224')
  const card = page.getByTestId('sky-card-scroll')
  await expect(card).toHaveAttribute('data-more', '')
  const arrow = () => card.evaluate((e) => getComputedStyle(e, '::after').content)
  expect(await arrow()).toContain('▾')
  await card.evaluate((e) => { e.scrollTop = e.scrollHeight })
  await expect(card).not.toHaveAttribute('data-more', '')
  await card.evaluate((e) => { e.scrollTop = 0 })
  await expect(card).toHaveAttribute('data-more', '')
  // a screen tall enough for all of it says nothing (with the map over it the card has only half of the sheet, so this is very tall: Linux fonts run longer)
  await page.setViewportSize({ width: 390, height: 2600 })
  await expect(card).not.toHaveAttribute('data-more', '')
})
