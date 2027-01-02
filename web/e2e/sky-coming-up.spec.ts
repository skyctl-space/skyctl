import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { needArtifact, serveArtifact } from './skyview'
import { describe, nightOf, orderEvents, SkyEvent } from '../src/sky/eventWords'

// Coming up (#1389): the next eight weeks, in the Sky sheet's Solar system tab. The events route is answered by the test so the dates do not depend on the day.
const NOW = Math.floor(Date.now() / 1000)
const DAY = 86400
const ev = (kind: SkyEvent['kind'], days: number, extra: Partial<SkyEvent> = {}): SkyEvent => ({ kind, t: NOW + days * DAY, t_local: '21:30', ...extra })
const events: SkyEvent[] = [
  ev('moon_phase', 2, { body: 'moon', phase: 'new', alt_deg: 20 }),
  ev('meteor_shower', 4, { name: 'perseids', zhr: 100, moon_illuminated: 0.1 }),
  ev('moon_conjunction', 6, { body: 'moon', other: 'saturn', value: 2, alt_deg: 25 }),
  ev('opposition', 9, { body: 'jupiter', value: 180, alt_deg: -5 }),
  ev('solar_eclipse', 12, { body: 'sun', phase: 'annular', value: 0.3, here: { visible: false } }),
  ev('moon_phase', 14, { body: 'moon', phase: 'full', alt_deg: 20 }),
  ev('greatest_elongation', 16, { body: 'venus', phase: 'west', value: 46.9, alt_deg: 10 }),
  ev('moon_phase', 18, { body: 'moon', phase: 'first_quarter', alt_deg: 30 }),
  ev('lunar_eclipse', 20, { body: 'moon', phase: 'total', here: { visible: true } }),
]
const m33 = { id: 'dso:M 33', name: 'M 33', names: ['M 33', 'Triangulum Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.5641, dec_deg: 30.66, mag: 5.7, size_arcmin: [70.8, 41.7], pa_deg: 23, constellation: 'Triangulum', match: 'designation', copies_catalogue: false }
const vis = (alt: number) => ({
  site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: alt, az_deg: 225, above_limit: alt >= 30, look: { compass: 'sw', fists: alt < 0 ? 0 : Math.max(1, Math.round(alt / 10)), level: alt < 0 ? 'below' : alt < 10 ? 'low' : alt >= 80 ? 'overhead' : 'above' } }, state: 'crosses',
  rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 },
})
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })

test.describe('Coming up: the words and the order', () => {
  test('each kind says its sentence, a hidden eclipse and a body below the horizon are dimmed with the reason', () => {
    const rows = events.map((e) => describe(e, 'UTC'))
    expect(rows[0].title).toBe('New Moon')
    expect(rows[1].title).toBe('Perseids peak')
    expect(rows[2].title).toBe('the Moon near Saturn')
    expect(rows[3].dim).toBe(true)
    expect(rows[3].sub).toContain('below the horizon')
    expect(rows[4].dim).toBe(true)
    expect(rows[4].sub).toBe('Not visible from your site')
    expect(rows[8].dim).toBe(false)
  })
  test('an event before noon belongs to the night before', () => {
    expect(nightOf(Date.UTC(2027, 0, 13, 1, 58) / 1000, 'UTC', 1)).toBe('2027-01-12')
    expect(nightOf(Date.UTC(2027, 0, 12, 21, 30) / 1000, 'UTC', 21)).toBe('2027-01-12')
    expect(nightOf(Date.UTC(2027, 0, 12, 2, 0) / 1000, 'America/Denver', 19)).toBe('2027-01-11')
  })
  test('the profile orders and never hides: eight rows, the lead kinds first, the showers last on the Sun and planet profiles', () => {
    const kinds = (p: 'planet' | 'moon' | 'sun_ha' | 'deep_sky') => orderEvents(p, events).map((e) => e.kind)
    expect(kinds('moon')).not.toContain('greatest_elongation') // nine events, eight rows: the last one that leads nothing is left for the month
    expect(kinds('sun_ha')).toContain('solar_eclipse')
    expect(orderEvents('sun_ha', events)).toHaveLength(8)
    expect(orderEvents('planet', events).some((e) => e.kind === 'opposition')).toBe(true)
    expect(orderEvents('deep_sky', events).some((e) => e.kind === 'meteor_shower')).toBe(true)
    expect(orderEvents('sun_ha', events.slice(0, 3)).map((e) => e.kind)).toContain('meteor_shower') // with room, it is there
  })
})

test.describe('Coming up: the Sky sheet', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await page.route('**/api/sky/events**', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ days: 56, from: NOW, site: { lat_deg: 40, lon_deg: -105 }, events }) }))
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }); await put(page, '/profile', { id: 'sun_ha' }) })

  test('the list sits under the bodies; the rows are 44 px; a dimmed row still opens', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await page.getByTestId('sky-entry').click()
    const list = page.getByTestId('coming-up')
    await expect(list).toBeVisible()
    await expect(list.getByTestId('coming-row')).toHaveCount(8)
    for (const r of await list.getByTestId('coming-row').all()) expect((await r.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    await expect(list.getByTestId('coming-row').filter({ hasText: 'Annular solar eclipse' })).toBeEnabled()
  })

  test('a tap moves the map to that date and time with a chip to go back; Go to is greyed with its reason until Back', async ({ page }) => {
    needArtifact()
    test.setTimeout(120_000)
    await serveArtifact(page)
    await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ object: m33, visibility: vis(58) }) }))
    await page.goto('/#sky')
    await expect.poll(() => page.getByTestId('sky-map').getAttribute('data-state'), { timeout: 60_000 }).toBe('ready')
    await expect(page.getByTestId('sky-when-chip')).toHaveCount(0)
    await page.getByTestId('coming-row').filter({ hasText: 'New Moon' }).click()
    await expect(page.getByTestId('sky-when-chip')).toContainText('Showing: New Moon')
    await page.getByTestId('sky-solar-row').first().click() // a card, with the map still on that date
    await expect(page.getByTestId('sky-goto-why')).toContainText('another date or time')
    await page.getByTestId('sky-when-back').click()
    await expect(page.getByTestId('sky-when-chip')).toHaveCount(0)
    await expect(page.getByTestId('sky-goto-why').filter({ hasText: 'another date or time' })).toHaveCount(0)
  })
})
