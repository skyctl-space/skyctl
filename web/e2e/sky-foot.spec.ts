import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The foot of the object card (Go to, and the question that replaces it) lies below the card's own scrolling region, at the foot of the sheet's body (never over the card:
// sky-foot-anchor.spec.ts), so the last control of a long card can always be scrolled into view and is never under the foot: idle, asking, near the Sun, and with the STOP strip.

const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const NOW = Math.floor(Date.now() / 1000)
const m33 = { id: 'dso:M 33', name: 'M 33', names: ['M 33', 'Triangulum Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.5641, dec_deg: 30.66, mag: 5.7, size_arcmin: [70.8, 41.7], pa_deg: 23, constellation: 'Triangulum', copies_catalogue: false }
const vis = {
  site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses',
  rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 },
}
const ok = { would: 'go', kind: 'ok', ra_hours: 1.57, dec_deg: 30.7, separation_sun_deg: 124, alt_deg: 58, below_limit: false, ends_tracking_on: true, turn_deg: 14 }
const nearSun = { would: 'refuse', kind: 'sun', reason: 'Venus is 11 degrees from the Sun, which is up: a telescope without a solar filter must not point there.', reason_key: 'error.goto.near_the_sun', reason_params: { name_The: 'Venus', sep: '11' }, ra_hours: 1.57, dec_deg: 30.7, separation_sun_deg: 11.2, alt_deg: 38, ends_tracking_on: true, turn_deg: 11, near_sun: { ticket: 'tk', expires_s: 60, separation_deg: 11.2 } }

/** The card with its Add to list picker open over many lists: the longest card there is. */
async function openLongCard(page: Page, w: number, h: number) {
  await page.setViewportSize({ width: w, height: h })
  // eight lists, answered by the test (the real store is rate limited when a test makes many)
  await page.route(/\/api\/sky\/lists(\?.*)?$/, (r) => json(r, 200, { lists: Array.from({ length: 8 }, (_, i) => ({ id: `l${i}`, name: `List ${i}`, rev: 1, count: i })) }))
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, { object: m33, visibility: vis }))
  await page.route(/\/api\/mount\/goto$/, (r) => json(r, 200, ok))
  await page.goto('/#sky/dso%3AM%2033')
  await expect(page.getByTestId('sky-card')).toBeVisible()
  await page.getByTestId('sky-add-button').click()
  await expect(page.getByTestId('sky-pick-new')).toBeVisible()
}

/** Scroll the sheet's body to its end and say that the last control lies wholly above the foot and inside the body. */
async function expectLastClear(page: Page) {
  await page.getByTestId('sky-card-scroll').evaluate((e) => { e.scrollTop = e.scrollHeight })
  const last = page.getByTestId('sky-pick-new')
  await expect.poll(async () => {
    const b = await last.boundingBox(), f = await page.getByTestId('sky-foot').boundingBox(), body = await page.getByTestId('sky-body').boundingBox()
    if (!b || !f || !body) return 'missing'
    if (b.y + b.height > f.y + 0.5) return `under the foot: ${b.y + b.height} > ${f.y}`
    if (b.y < body.y - 0.5) return `above the body: last ${b.y}-${b.y + b.height}, body ${body.y}-${body.y + body.height}, foot ${f.y}-${f.y + f.height}`
    return 'clear'
  }).toBe('clear')
  // the page itself never scrolls
  expect(await page.evaluate(() => document.scrollingElement!.scrollTop)).toBe(0)
}

for (const [w, h] of [[320, 568], [360, 640], [390, 700], [1280, 800]]) {
  test.describe(`foot room ${w}x${h}`, () => {
    test.beforeEach(async ({ page }) => {
      await resetSimulators(page)
      await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
      await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
    })

    test('the last control of a long card clears the foot', async ({ page }) => {
      await openLongCard(page, w, h)
      await expectLastClear(page)
    })

    test('and while Go to asks, and near the Sun', async ({ page }) => {
      await openLongCard(page, w, h)
      await page.getByTestId('sky-goto').click()
      await expect(page.getByTestId('sky-foot')).toHaveClass(/asking/)
      await expectLastClear(page)
      await page.getByTestId('sky-ask-cancel').click()
      await page.unroute(/\/api\/mount\/goto$/)
      await page.route(/\/api\/mount\/goto$/, (r) => json(r, 200, nearSun))
      await page.getByTestId('sky-goto').click()
      await expect(page.getByTestId('sky-ask-tick')).toBeVisible()
      await expectLastClear(page)
    })
  })
}
