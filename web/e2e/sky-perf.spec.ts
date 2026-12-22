import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Sky sheet must not cost more as the status arrives every second (owner report: the whole sheet is sluggish in Safari, even typing). Counts, never times:
// the sheet may render once per status message and no more, the results list renders only when its answer changes, and a status tick leaves it alone.

const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const objects = Array.from({ length: 20 }, (_, i) => ({ id: `dso:NGC ${200 + i}`, name: `NGC ${200 + i}`, names: [`NGC ${200 + i}`], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1 + i / 10, dec_deg: 20, mag: 9, size_arcmin: [3, 2], pa_deg: 0, constellation: 'Andromeda', match: 'designation', copies_catalogue: false }))
const counts = (page: Page) => page.evaluate(() => ({ ...((window as unknown as { __rfRenders: Record<string, number> }).__rfRenders) }))

test.describe('the Sky sheet does not re-render with the status', () => {
  test.setTimeout(90_000)
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await page.addInitScript(() => { (window as unknown as { __rfRenders: Record<string, number> }).__rfRenders = {} })
    await page.route(/\/api\/sky\/objects\?/, (r) => json(r, 200, { q: 'ngc', limit: 20, objects, pack: { state: 'ready' } }))
    // no map in this spec: the sheet and the search are what is counted
    await page.route('**/api/sky/setup', (r) => json(r, 503, { error: 'no data', key: 'error.sky.no_data' }))
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

  test('status ticks render the sheet at most once each and leave the results alone; typing renders the results once per answer', async ({ page }) => {
    let frames = 0
    page.on('websocket', (ws) => ws.on('framereceived', () => { frames++ }))
    await page.goto('/#sky')
    const input = page.getByTestId('sky-search')
    await expect(input).toBeVisible()
    await input.pressSequentially('ngc 2', { delay: 0 })
    await expect(page.getByTestId('sky-result')).toHaveCount(20)
    const settled = await counts(page)
    expect(settled.SkyResults ?? 0).toBeGreaterThanOrEqual(1)
    expect(settled.SkyResults).toBeLessThanOrEqual(2)
    // let a few status messages arrive with the list on screen
    const f0 = frames
    await expect.poll(() => frames - f0, { timeout: 30_000 }).toBeGreaterThanOrEqual(3)
    const after = await counts(page)
    const ticks = frames - f0
    expect(after.SkyResults).toBe(settled.SkyResults)
    expect((after.SkySheet ?? 0) - (settled.SkySheet ?? 0)).toBeLessThanOrEqual(ticks + 1)
  })

  test('ten keystrokes render the sheet at most once each and the results at most twice', async ({ page }) => {
    let frames = 0
    page.on('websocket', (ws) => ws.on('framereceived', () => { frames++ }))
    await page.goto('/#sky')
    const input = page.getByTestId('sky-search')
    await expect(input).toBeVisible()
    // Take the frame count BEFORE each render count: a status frame is counted when it arrives and rendered a moment later, so a frame that lands while
    // the counts are being read may be rendered in the window and must be in `ticks` (reading the frames after the renders left it out)
    const f0 = frames
    const before = await counts(page)
    const typed = 'ngc 2 3 4 5'
    await input.pressSequentially(typed, { delay: 0 })
    await expect(page.getByTestId('sky-result')).toHaveCount(20)
    const after = await counts(page)
    const ticks = frames - f0
    expect((after.SkyResults ?? 0)).toBeLessThanOrEqual(2)
    // Counted, not a fixed slack: one render per keystroke, one per status message that arrived while typing, and the renders the typing itself causes
    // that are not a keystroke or a tick: the search going to "loading" (1), its answer (1), and the sheet measuring what the results cover (at least 1, the
    // layout changes when the list opens). Measured at 14 to 15 renders for 11 keystrokes with 1 to 3 messages, so a render per keystroke more (11) would show.
    const STRUCTURAL = 4
    expect((after.SkySheet ?? 0) - (before.SkySheet ?? 0)).toBeLessThanOrEqual(typed.length + ticks + STRUCTURAL)
  })
})
