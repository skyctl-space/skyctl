import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Framing block of the object card (milestone I9, the part without the map): numbers from the server's /api/sky/framing and a small drawing. The card's own
// routes and the framing answers are made by the test; one test asks the real server on the simulators.

const NOW = Math.floor(Date.now() / 1000)
const m31 = { id: 'dso:NGC 224', name: 'M 31', names: ['M 31', 'Andromeda Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.712, dec_deg: 41.27, mag: 3.4, size_arcmin: [190, 60], pa_deg: 35, constellation: 'Andromeda', match: 'designation', copies_catalogue: false }
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })

const withField = {
  field: { width_deg: 1.139, height_deg: 0.776, diagonal_deg: 1.378, scale_arcsec_px: 0.99, frame_px: [4144, 2822] },
  field_missing: [], sampling_arcsec_px: 0.99, angle: { source: 'solve', angle_deg: 20 }, parity: 'normal',
  percent_of_short_side: 408.1, object_px: 11515, verdict: 'too_big', object_angle_in_frame_deg: 15,
}
const noField = { field: null, field_missing: ['focal_length'], sampling_arcsec_px: null, angle: { source: 'none', angle_deg: null }, parity: 'normal', percent_of_short_side: null, object_px: null, verdict: null, object_angle_in_frame_deg: null }

async function openCard(page: Page, framing: unknown, object: typeof m31 | object = m31) {
  await page.route(/\/api\/sky\/objects\?/, (r) => json(r, 200, { q: 'm31', limit: 20, objects: [object], pack: { state: 'ready' } }))
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, { object, visibility: vis }))
  await page.route(/\/api\/sky\/framing\?/, (r) => json(r, 200, framing))
  await page.goto('/#sky')
  await page.getByTestId('sky-search').fill('m31')
  await page.getByTestId('sky-result').first().click()
  await expect(page.getByTestId('sky-card')).toBeVisible()
}

test.describe('Sky framing', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

  test('the card shows the field, the sampling, the object size, the verdict and the drawing', async ({ page }) => {
    await openCard(page, withField)
    const block = page.getByTestId('sky-framing')
    await expect(block).toContainText('Framing')
    await expect(page.getByTestId('sky-framing-facts')).toContainText('1.14° × 0.78°')
    await expect(page.getByTestId('sky-framing-facts')).toContainText('0.99″ per pixel')
    await expect(page.getByTestId('sky-framing-facts')).toContainText('408 % of the short side')
    await expect(page.getByTestId('sky-framing-verdict')).toHaveAttribute('data-verdict', 'too_big')
    await expect(page.getByTestId('sky-framing-svg')).toBeVisible()
    await expect(page.getByTestId('sky-framing-object')).toHaveCount(1)
    const over = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth && document.documentElement.scrollHeight <= window.innerHeight)
    expect(over).toBe(true)
  })

  test('a planet is sized in arcseconds, and Saturn says the rings are not counted', async ({ page }) => {
    const saturn = { ...m31, id: 'body:Saturn', name: 'Saturn', names: ['Saturn'], kind: 'body', group: 'body', epoch: 'date', mag: null, size_arcmin: [0.303, 0.303], pa_deg: null, constellation: null }
    await openCard(page, { ...withField, percent_of_short_side: 0.7, object_px: 18, verdict: 'too_small' }, saturn)
    await expect(page.getByTestId('sky-meta')).toContainText('18.2″ wide, the disc without the rings')
    await expect(page.getByTestId('sky-framing-facts')).toContainText('0.7 % of the short side')
  })

  test('without optics the block stays, greyed, and says what is missing', async ({ page }) => {
    await openCard(page, noField)
    const block = page.getByTestId('sky-framing')
    await expect(block).toBeVisible()
    await expect(block).toHaveAttribute('aria-disabled', 'true')
    await expect(page.getByTestId('sky-framing-reason')).toContainText("telescope's focal length")
    await expect(page.getByTestId('sky-framing-svg')).toHaveCount(0)
  })

  test('the real server frames an object once the optics are known', async ({ page }) => {
    await page.request.put('/api/optics', { data: { focal_length_mm: 1000, focal_multiplier: 1, pixel_size_um: 4.8, binning: 1 } })
    let v: any // eslint-disable-line @typescript-eslint/no-explicit-any
    await expect.poll(async () => { v = await (await page.request.get('/api/sky/framing?ra_hours=6&dec_deg=0&major_arcmin=20&pa_deg=35&angle=20')).json(); return v.field !== null }).toBe(true)
    expect(v.sampling_arcsec_px).toBeGreaterThan(0.98)
    expect(v.sampling_arcsec_px).toBeLessThan(1.0)
    expect(v.corners).toHaveLength(4)
    expect(v.object_angle_in_frame_deg).toBe(15)
    expect(['fits', 'too_big', 'too_small']).toContain(v.verdict)
    expect((await page.request.get('/api/sky/framing?ra_hours=99&dec_deg=0')).status()).toBe(400)
  })
})
