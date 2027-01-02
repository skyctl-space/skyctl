import { expect, Page, test } from '@playwright/test'
import fs from 'node:fs'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The guide log analysis inside Logs (slice 2 of docs/project/mockups-guide-log-2027-01-02): the three entries, the folded timeline with its bracket, Over time with
// its events and zoom, This stretch with its two switches, the live stretch, and the empty findings. The night is a made-up one (the guide logs' answers are
// played by the test, so the numbers are the same on every run); one test runs a real short guiding on the simulators and opens its log from the Guiding card.
// With SKYCTL_GUIDELOG_SHOTS=<folder> the tests also write the screens at the mockups' compare size (1180 x 820), night and red, and a phone (390 x 844).
// a 24 hour clock, as the mockups draw it (the clock is the browser's; the words stay English)
test.use({ locale: 'en-GB' })
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
  await page.request.post('/api/guide/stop')
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const MIN = 60_000
/** A local moment of the night of 22 December (an hour before 12 is the next morning). */
const at = (h: number, m: number) => new Date(2026, 11, h < 12 ? 23 : 22, h, m)
const sec = (h: number, m: number) => ({ t: Math.round(at(h, m).getTime() / 1000), t_local: `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}` })
const NOW = at(23, 40).getTime()
const G1 = { start: at(19, 2).getTime(), end: at(22, 38).getTime() }
const G2 = { start: at(22, 47).getTime() }
const FILE = '2026-12-22/guide-19-02-11.log'

const ev = (seq: number, h: number, m: number, event: string, lane: string, chapter: string, text: string, needs = false, severity = 'info') => ({
  type: 'event', v: 1, seq, t: at(h, m).toISOString(), event, severity, detail: null, story: { key: `story.test_${seq}`, params: {}, text, lane, chapter, needs_you: needs },
})
const EVENTS = [
  ev(1, 18, 58, 'guiding_calibrated', 'guiding', 'night', 'Guiding calibrated, west of the pier; 0.62″ RMS'),
  ev(2, 20, 41, 'guide_star_lost', 'guiding', 'night', 'Guide star lost for 40 s (cloud?); found again, nothing moved', true, 'warn'),
  ev(3, 21, 5, 'dither_slow', 'guiding', 'night', 'A dither took 70 s to settle (60 s allowed)', true, 'warn'),
  ev(4, 22, 41, 'flip_done', 'mount', 'night', 'Meridian flip; calibration turned over; guiding again at 22:47'),
]
const NIGHT = {
  date: '2026-12-22', window: { start: sec(12, 0), end: sec(11, 0) },
  twilight: Object.fromEntries(['sunset', 'civil', 'nautical', 'astronomical'].map((k) => [k, { state: 'crosses', dusk: k === 'sunset' ? sec(17, 30) : sec(18, 52), dawn: k === 'sunset' ? sec(6, 0) : sec(5, 31) }])),
  dark: [{ start: sec(18, 52), end: sec(5, 31) }], moon: { illuminated: 0.12, phase: 'waxing crescent', waxing: true, up: [] },
}

const stretch = (id: string, start: number, end: number | null, more: Record<string, unknown> = {}) => ({
  id, kind: 'guiding', start_utc: new Date(start).toISOString(), start_ms: start, end_utc: end ? new Date(end).toISOString() : null, end_ms: end, open: end === null,
  frames: 6479, lost: 20, dithers: 12, pier: 'West', pixel_scale_arcsec: 2, rms_px: 0.31, rms_arcsec: 0.62, ok: null, ...more,
})
const STRETCHES = [stretch('g1', G1.start, G1.end), stretch('g2', G2.start, null, { pier: 'East', frames: 1800, lost: 0, dithers: 4, rms_px: 0.29, rms_arcsec: 0.58 })]

/** The guide logs' answers: g1 is closed, g2 is being written (every answer about it has a little more in it). */
async function guideLogs(page: Page) {
  const asked: string[] = []
  let live = 0
  await page.route(/\/api\/guide\/logs$/, (r) => r.fulfill({ json: { logs: [{ file: FILE, bytes: 1_200_000, modified_unix: Math.round(NOW / 1000), too_large: false, stretches: STRETCHES }] } }))
  await page.route(/\/api\/guide\/log\/analysis\?/, (r) => {
    const u = new URL(r.request().url())
    asked.push(u.search)
    const id = u.searchParams.get('stretch')!, s = STRETCHES.find((x) => x.id === id)!
    if (s.open) live++
    const end = s.end_ms ?? NOW + live * 30_000
    const lo = Number(u.searchParams.get('from') ?? s.start_ms), hi = Number(u.searchParams.get('to') ?? end)
    const include = u.searchParams.get('settling') === 'include'
    const n = Math.min(Number(u.searchParams.get('columns') ?? 600), 500)
    const dt = (hi - lo) / n
    const dithers = id === 'g1' ? Array.from({ length: 12 }, (_, i) => G1.start + (10 + i * 17) * MIN) : [G2.start + 20 * MIN, G2.start + 40 * MIN]
    const lostFrom = at(20, 38).getTime(), lostTo = at(20, 41).getTime()
    const columns = []
    for (let i = 0; i < n; i++) {
      const t = lo + i * dt
      if (id === 'g1' && t >= lostFrom && t < lostTo) continue
      const near = dithers.find((d) => t >= d && t < d + 60_000)
      const ra = 0.3 * Math.sin(t / 37_000) + 0.12 * Math.sin(t / 3_100) + (near && t - near < dt + 1 ? 2 : 0)
      const dec = 0.22 * Math.sin(t / 51_000 + 1) + 0.1 * Math.cos(t / 2_700)
      columns.push({ t_ms: Math.round(t), n: 3, ra_min: +(ra - 0.12).toFixed(3), ra_max: +ra.toFixed(3), dec_min: +(dec - 0.1).toFixed(3), dec_max: +dec.toFixed(3), settling: !!near, lost: 0 })
    }
    const events = [
      ...dithers.filter((d) => d >= lo && d <= hi).map((d) => ({ t_ms: d, frame: 1, kind: 'dither', text: 'DITHER by 1.2, -0.8 px', settled: null, dx: 1.2, dy: -0.8 })),
      ...(id === 'g1' && lostFrom >= lo && lostFrom <= hi ? [{ t_ms: lostFrom, frame: 1, kind: 'stars_lost', text: 'Guide stars lost: star faded', settled: null, dx: null, dy: null }] : []),
      ...(id === 'g1' && G1.start + 1000 >= lo ? [{ t_ms: G1.start + 1000, frame: 1, kind: 'calibration_in_force', text: 'Calibration in force, made in this run', settled: null, dx: null, dy: null }] : []),
    ]
    const k = include ? 1.6 : 1
    const nDith = dithers.filter((d) => d >= lo && d <= hi).length
    const rms = { total: +(0.62 * k).toFixed(2), ra: +(0.41 * k).toFixed(2), dec: +(0.47 * k).toFixed(2) }
    const px = (x: typeof rms) => ({ total: x.total / 2, ra: x.ra / 2, dec: x.dec / 2 })
    return r.fulfill({ json: {
      file: FILE, view: 'time', settling: include ? 'include' : 'exclude', stretches: STRETCHES, selection: { stretch: id, from_ms: lo, to_ms: hi }, pixel_scale_arcsec: 2,
      summary: { frames: s.open ? 1800 + live * 15 : Math.round((hi - lo) / 2000), measured: 0, lost: 20, dithers: nDith, settling_frames: include ? 0 : nDith * 30, duration_s: (hi - lo) / 1000, rms_px: px(rms), rms_arcsec: rms, peak: { total_px: 1.1, ra_px: 0.95, dec_px: 1.1, t_ms: lo }, snr_mean: 38 },
      series: { unit: 'px', decimation: { method: 'min_max_per_column', columns: n, frames: Math.round((hi - lo) / 2000), decimated: true }, columns }, events, events_truncated: false,
    } })
  })
  return { asked, lives: () => live }
}
async function night(page: Page) {
  await page.route(/\/api\/events\?/, (r) => {
    const u = new URL(r.request().url())
    return r.fulfill({ json: u.searchParams.get('limit') === '1' ? { head: 4, events: [] } : { head: 4, events: EVENTS } })
  })
  await page.route(/\/api\/sky\/night/, (r) => r.fulfill({ json: NIGHT }))
  await page.clock.setFixedTime(new Date(NOW))
}
const shot = async (page: Page, name: string) => {
  const dir = process.env.SKYCTL_GUIDELOG_SHOTS
  if (!dir) return
  fs.mkdirSync(dir, { recursive: true })
  await page.screenshot({ path: `${dir}/${name}.png` })
}
/** Both themes: the night one as `name`, the red one as `name-red` (the box keeps the theme; the page is read again). */
const shots = async (page: Page, name: string, again: () => Promise<void>) => {
  if (!process.env.SKYCTL_GUIDELOG_SHOTS) return
  await shot(page, name)
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'red' } })
  await page.reload()
  await again()
  await shot(page, `${name}-red`)
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
  await page.reload()
  await again()
}
const screen = (page: Page) => page.getByTestId('logs-screen')
/** Tap a stretch of the Guiding lane and open its analysis. */
const openStretch = async (page: Page, id: string) => {
  await screen(page).locator(`.lg-lane[data-lane="guiding"] [data-stretch="${id}"]`).click()
  await page.getByTestId('ga-open').click()
  await expect(screen(page).getByTestId('ga-plot')).toBeVisible()
}
/** The plot has read the zoomed range (the card says "Shown" at once, the answer comes a moment later). */
const expectZoomed = (page: Page) => expect.poll(async () => {
  const p = screen(page).getByTestId('ga-plot')
  return Number(await p.getAttribute('data-to')) - Number(await p.getAttribute('data-from'))
}).toBeLessThan(60 * MIN)
const dragZoom = async (page: Page) => {
  const box = (await screen(page).getByTestId('ga-plot').boundingBox())!
  await page.mouse.move(box.x + box.width * 0.4, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width * 0.55, box.y + box.height / 2, { steps: 5 })
  await page.mouse.up()
}

test('a tap on a stretch of the Guiding lane opens its pop-over and the analysis, folded timeline and empty findings included @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  const lane = screen(page).locator('.lg-lane[data-lane="guiding"]')
  await expect(lane.getByTestId('logs-stretch')).toHaveCount(2)
  const tap = async () => { await lane.locator('[data-stretch="g1"]').click(); await expect(page.getByTestId('ga-pop')).toBeVisible() }
  await tap()
  const pop = page.getByTestId('ga-pop')
  await expect(pop).toContainText('Guiding 19:02 – 22:38 · west')
  await expect(pop).toContainText('0.62″')
  await expect(pop).toContainText('3 h 36')
  await shots(page, 'entry-1-lane', async () => { await tap() })
  // Escape closes it; a second tap opens it again
  await page.keyboard.press('Escape')
  await expect(pop).toHaveCount(0)
  await tap()
  await pop.getByTestId('ga-open').click()
  // the timeline is folded to its Guiding lane with the stretch as the bracket; the story is gone, the findings say they come later
  await expect(screen(page).getByTestId('ga-folded')).toContainText('Tonight · 22 Dec · guiding')
  await expect(screen(page).getByTestId('ga-bracket')).toBeVisible()
  await expect(screen(page).getByTestId('ga-band')).toHaveCount(2)
  await expect(screen(page).getByTestId('ga-title')).toHaveText('Guiding 19:02 – 22:38')
  await expect(screen(page).getByTestId('ga-rms-total')).toHaveText('0.62″')
  await expect(screen(page).getByTestId('ga-rms-line')).toHaveText('RMS · RA 0.41 · Dec 0.47')
  await expect(screen(page).getByTestId('ga-found-empty')).toContainText('Findings come in a later version')
  await expect(screen(page).getByTestId('ga-live')).toHaveCount(0)
  await expect(screen(page).getByTestId('ga-plot')).toHaveAttribute('data-columns', /\d{3}/)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await shots(page, 'over-time-1', async () => { await openStretch(page, 'g1') })
  // the folded timeline's other band reads the other stretch (west to east: the flip ended the first)
  await screen(page).locator('[data-stretch="g2"]').click()
  await expect(screen(page).getByTestId('ga-title')).toHaveText('Guiding 22:47 – now')
  await expect(screen(page).getByTestId('ga-live')).toHaveCount(1)
  // back to the story
  await screen(page).getByTestId('ga-back').click()
  await expect(screen(page).getByTestId('logs-timeline')).toBeVisible()
  await expect(screen(page).getByTestId('ds-journal')).toBeVisible()
})

test('Over time: the events are marks, a mark says its words, the unit and the settling switches change every number, a drag zooms @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g1')
  const g = screen(page)
  // twelve dithers, one star lost, one calibration: shapes with names, and one of them read
  await expect(g.locator('[data-testid="ga-mark"][data-kind="dither"]')).toHaveCount(12)
  await expect(g.locator('[data-testid="ga-mark"][data-kind="stars_lost"]')).toHaveCount(1)
  await g.locator('[data-kind="stars_lost"]').click()
  await expect(g.getByTestId('ga-readout')).toContainText('20:38 · Guide stars lost: star faded')
  // settling is shaded where the log says it, and is left out of the numbers by default
  await expect(g.getByTestId('ga-settle').first()).toBeAttached()
  await expect(g.getByTestId('ga-settle-note')).toContainText('360 frames of settling left out.')
  await expect(g.getByTestId('ga-dithers')).toHaveText('12 dithers')
  await expect(g.getByTestId('ga-frames')).toContainText('lost')
  // counted: the request says so, and so does the page
  await g.getByRole('switch', { name: 'Leave out settling' }).uncheck()
  await expect(g.getByTestId('ga-settle-note')).toContainText('Settling counted')
  await expect(g.getByTestId('ga-rms-total')).toHaveText('0.99″')
  expect(log.asked.some((q) => q.includes('settling=include'))).toBe(true)
  await g.getByRole('switch', { name: 'Leave out settling' }).check()
  await expect(g.getByTestId('ga-rms-total')).toHaveText('0.62″')
  // the unit: pixels are the log's own, arcseconds the pixels times the scale
  await g.getByRole('radio', { name: 'px', exact: true }).click()
  await expect(g.getByTestId('ga-rms-total')).toHaveText('0.31 px')
  await expect(g.getByTestId('ga-peak')).toHaveText('RA 0.95 px · Dec 1.10 px')
  await expect(g.getByTestId('ga-plot')).toBeVisible()
  await g.getByRole('radio', { name: '″', exact: true }).click()
  await expect(g.getByTestId('ga-peak')).toHaveText('RA 1.90″ · Dec 2.20″')
  // a drag across the plot zooms to that range: the server is asked for it, the card says it shows a part, and the folded timeline shows where
  await dragZoom(page)
  await expect(g.getByTestId('ga-this')).toContainText('Shown')
  await expect(g.getByTestId('ga-shown')).toBeVisible()
  await expect(g.getByTestId('ga-zoom-reset')).toBeVisible()
  await expectZoomed(page)
  expect(log.asked.some((q) => q.includes('from=') && q.includes('to='))).toBe(true)
  await shots(page, 'over-time-2-zoomed', async () => { await openStretch(page, 'g1'); await g.getByRole('switch', { name: 'Leave out settling' }).uncheck(); await dragZoom(page); await expect(g.getByTestId('ga-shown')).toBeVisible(); await expectZoomed(page) })
  await g.getByTestId('ga-zoom-reset').click()
  await expect(g.getByTestId('ga-this')).toContainText('This stretch')
  await expect(g.getByTestId('ga-shown')).toHaveCount(0)
  // the keyboard's way to zoom
  await g.getByTestId('ga-zoom-in').click()
  await expect(g.getByTestId('ga-zoom-reset')).toBeVisible()
  // the raw text and the download are behind the analysis' menu
  await g.getByRole('button', { name: /Guiding over time/ }).click()
  await expect(page.getByTestId('pm-ga-text')).toBeVisible()
  await expect(page.getByTestId('pm-ga-download')).toBeVisible()
})

test('the live stretch is read again while it grows, and not while the page is hidden @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await openStretch(page, 'g2')
  const g = screen(page)
  await expect(g.getByTestId('ga-live').first()).toBeVisible()
  await expect(g.getByTestId('ga-frames')).toContainText(/1,8\d\d/)
  const first = await g.getByTestId('ga-frames').textContent()
  // it is asked again by itself (every few seconds), and the numbers follow
  await expect.poll(() => log.lives(), { timeout: 30_000 }).toBeGreaterThanOrEqual(3)
  await expect.poll(async () => g.getByTestId('ga-frames').textContent()).not.toBe(first)
  await shots(page, 'live-1', async () => { await openStretch(page, 'g2') })
})

test('a Guiding event opens the analysis on its stretch, zoomed to its moment @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  const log = await guideLogs(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await screen(page).getByTestId('ds-journal').getByText('Guide star lost for 40 s').click()
  await shots(page, 'entry-2-event', async () => { await screen(page).getByTestId('ds-journal').getByText('Guide star lost for 40 s').click() })
  await screen(page).getByTestId('logs-analyse').click()
  await expect(screen(page).getByTestId('ga-title')).toHaveText('Guiding 19:02 – 22:38')
  await expect(screen(page).getByTestId('ga-this')).toContainText('Shown')
  expect(log.asked.at(-1)).toContain(`from=${at(20, 36).getTime()}`)
  // a flip line is not Guiding: no button
  await screen(page).getByTestId('ga-back').click()
  await screen(page).getByTestId('ds-journal').getByText('Meridian flip').click()
  await expect(screen(page).getByTestId('logs-analyse')).toHaveCount(0)
})

test('an event where nothing was logged says so instead of opening nothing', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone gets a reduced view in a later slice')
  await night(page)
  await page.route(/\/api\/guide\/logs$/, (r) => r.fulfill({ json: { logs: [] } }))
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  await screen(page).getByTestId('ds-journal').getByText('Guide star lost for 40 s').click()
  await screen(page).getByTestId('logs-analyse').click()
  await expect(screen(page).getByTestId('ga-none')).toContainText('No guiding was logged there.')
  await expect(screen(page).getByTestId('ga-folded')).toHaveCount(0)
})

test('the phone keeps the story as it was: no stretch to tap and no analysis yet', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the desktop layout')
  await night(page)
  await guideLogs(page)
  await page.setViewportSize({ width: 390, height: 844 })
  const open = async () => {
    await page.goto('/')
    await page.getByTestId('ds-nav-more').click()
    await page.getByRole('button', { name: 'Journal', exact: true }).click()
    await expect(page.locator('[data-panel="ds.journal"] .lg-phone')).toBeVisible()
    await expect(page.getByTestId('ds-journal')).toContainText('Guide star lost for 40 s')
  }
  await open()
  await expect(page.getByTestId('logs-stretch')).toHaveCount(0)
  await expect(page.getByTestId('logs-analyse')).toHaveCount(0)
  await shots(page, 'phone-logs', open)
})

test('a real short guiding on the simulators: the Guiding card opens its log as an analysis @one-viewport', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the desktop layout')
  test.setTimeout(300_000)
  await page.setViewportSize({ width: 1440, height: 900 })
  const list = await (await page.request.get('/api/guide-camera/list')).json()
  const sim = list.find((d: { driver: string }) => d.driver === 'simulator-guide')
  await page.request.post('/api/guide-camera/connect', { data: { driver: sim.driver, id: sim.id } })
  const status = async () => (await page.request.get('/api/status')).json()
  await expect.poll(async () => (await status()).guide_camera?.connected).toBe(true)
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 300 + (Date.now() % 600), pixel_um: 3.75, exposure_s: 0.5 } })
  await page.request.post('/api/mount/tracking', { data: { enabled: true } })
  await expect.poll(async () => (await status()).mount.tracking).toBe(true)
  await page.request.post('/api/guide/calibrate')
  await expect.poll(async () => (await status()).guide?.calibration, { timeout: 200_000 }).toBeTruthy()
  await page.request.post('/api/guide/start')
  await expect.poll(async () => (await status()).guide?.state, { timeout: 60_000 }).toBe('guiding')
  // some frames, so the stretch has an RMS
  await expect.poll(async () => (await (await page.request.get('/api/guide/logs')).json()).logs.flatMap((l: { stretches: { kind: string; frames: number }[] }) => l.stretches).filter((s: { kind: string; frames: number }) => s.kind === 'guiding' && s.frames >= 5).length, { timeout: 60_000 }).toBeGreaterThan(0)
  await page.goto('/#/monitor')
  const card = page.locator('[data-panel="ds.guiding"]')
  await card.getByTestId('ds-guide-more').locator('summary').click()
  await card.getByTestId('ds-guide-log').click()
  await expect(page).toHaveURL(/#\/logs/)
  await expect(screen(page).getByTestId('ga-folded')).toBeVisible()
  await expect(screen(page).getByTestId('ga-live').first()).toBeVisible()
  await expect(screen(page).getByTestId('ga-rms-total')).toContainText(/\d\.\d\d/)
  // the stretch is being written: its plot comes once two columns are in, within a couple of reads
  await expect(screen(page).getByTestId('ga-plot')).toBeVisible({ timeout: 30_000 })
  await page.request.post('/api/guide/stop')
})
