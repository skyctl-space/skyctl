import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { discPoint, featureSlug, litPath } from '../src/sky/MoonTerminator'

// On the terminator (#1390): the block under the Moon row of the Sky sheet. The Moon route is the box's own (the sky's maths, no sky pack), so the test asks
// it for real and checks the shape of the answer against what the page draws.
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })

test.describe('On the terminator: the drawing', () => {
  test('a feature is placed on the disc by its latitude and longitude, east to the right and north up; the far side has no mark', () => {
    const c = discPoint(0, 0, 0, 50)!
    expect(c.x).toBeCloseTo(0); expect(c.y).toBeCloseTo(0)
    expect(discPoint(0, 59, 0, 50)!.x).toBeGreaterThan(40) // Mare Crisium: the right, near the limb
    expect(discPoint(45, 0, 0, 50)!.y).toBeLessThan(0) // north is up
    expect(discPoint(0, 120, 0, 50)).toBeNull()
  })
  test('the lit part: whole at full, none at new, the right side when the Sun is east of the middle, a crescent or a gibbous by how far', () => {
    expect(litPath(0, 0, 50)).toContain('A 50.00 50') // full: the terminator ellipse is as wide as the disc
    const half = litPath(90, 0, 50) // first quarter: a straight terminator
    expect(half).toContain('A 0.00 50')
    expect(litPath(180, 0, 50)).toContain('A 50.00 50') // new: the lit part is the limb and the ellipse cancels it
    expect(litPath(45, 0, 50)).toMatch(/^M 0 -50 A 50 50 0 0 1 0 50 A 35\.36 50 0 0 1/) // gibbous on the right: back through the dark side
    expect(litPath(135, 0, 50)).toMatch(/A 35\.36 50 0 0 0 0 -50/) // crescent on the right: back through the lit side
    expect(litPath(-45, 0, 50)).toMatch(/^M 0 -50 A 50 50 0 0 0 0 50/) // the left side when the Sun is west
  })
  test('a name is the key of its description', () => {
    expect(featureSlug('Mons Rümker')).toBe('mons_rumker')
    expect(featureSlug('Vallis Schröteri')).toBe('vallis_schroteri')
    expect(featureSlug('J. Herschel')).toBe('j_herschel')
  })
})

test.describe('On the terminator: the Sky sheet', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
  })
  test.afterEach(async ({ page }) => { await put(page, '/profile', { id: 'sun_ha' }) })
  const open = async (page: Page) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await page.getByTestId('sky-entry').click()
    await expect(page.getByTestId('moon-terminator')).toBeVisible()
  }

  test('on the Moon profile it is open: a line, the drawing and up to six features with our words', async ({ page }) => {
    await put(page, '/profile', { id: 'moon' })
    await open(page)
    const block = page.getByTestId('moon-terminator')
    await expect(block.getByTestId('moon-terminator-toggle')).toHaveAttribute('aria-expanded', 'true')
    await expect(block.getByTestId('moon-terminator-line')).toContainText('% lit')
    await expect(block.getByTestId('moon-disc')).toBeVisible()
    const rows = block.getByTestId('moon-feature')
    await expect.poll(() => rows.count()).toBeGreaterThan(0)
    expect(await rows.count()).toBeLessThanOrEqual(6)
    await expect(block.getByTestId('moon-terminator-why')).toHaveCount(0)
    // the feature rows read a sentence, never a raw key
    for (const r of await rows.all()) expect(await r.innerText()).not.toMatch(/moon\.(feature|kind|term)\./)
  })

  test('on the Sun profile it is folded with its reason, and a tap opens it (a profile never locks)', async ({ page }) => {
    await put(page, '/profile', { id: 'sun_ha' })
    await open(page)
    const b2 = page.getByTestId('moon-terminator')
    await expect(b2.getByTestId('moon-terminator-toggle')).toHaveAttribute('aria-expanded', 'false')
    await expect(b2.getByTestId('moon-terminator-why')).toContainText('Opens by itself on the Moon profile')
    await b2.getByTestId('moon-terminator-toggle').click()
    await expect(b2.getByTestId('moon-terminator-line')).toBeVisible()
  })

  test('the route names the features the page describes: the answer has a colongitude and the rows are best first', async ({ page }) => {
    const r = await (await page.request.get('/api/sky/moon?limit=6')).json()
    expect(typeof r.colongitude_deg).toBe('number')
    expect(r.features.length).toBeLessThanOrEqual(6)
    const best = r.features.map((f: { best: boolean }) => f.best)
    expect(best).toEqual([...best].sort((a: boolean, b: boolean) => Number(b) - Number(a)))
  })
})
