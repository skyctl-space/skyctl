import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { listView } from './equipment-list'

// The polar alignment screen (PA-4): the check list with its reasons, Start with its confirmation and Stop motion, the run's states, the live numbers and
// the cross-hair on the picture, the failure sentences, and a whole run on the simulators (desktop only: it takes the real time of two slow turns).
// Screens that need a state the simulators cannot be put in (a failure, a far target) read a status that is rewritten on its way to the page.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })

const VIEWS = { desktop: { width: 1280, height: 800 }, ipad: { width: 820, height: 1180 }, landscape: { width: 844, height: 390 }, phone: { width: 390, height: 844 } }

type Patch = (s: Record<string, any>) => void
/** Rewrites every status on its way to the page (the server's own status is not touched). */
async function rewrite(page: Page, patch: Patch) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}
const err = (alt: number, az: number) => ({ axis_alt_deg: 0, axis_az_deg: 0, total_arcmin: Math.hypot(alt, az), move_alt_arcmin: alt, move_az_arcmin: az })
const run = (over: Record<string, any> = {}) => ({
  state: 'adjusting', mode: 'box', n: null, point: null, try: null, points_total: 3, settings: { direction: 'east', step_deg: 30, counterweight_down: false },
  points: [1, 2, 3].map((n) => ({ n, solved: true, stars: 30 + n, solve_s: 2, exposure_s: 2, mid_unix: 1.8e9, try: 1, rotation_deg: 0 })), turn: null, turned_deg: 60,
  measurement: { error: err(-30, -20), fit_rms_arcmin: 0.2, circle_radius_deg: 30, turn_deg: 60, points: 3 },
  live: { error: err(-4.2, 1.1), bullseye: { x_arcmin: 1.1, y_arcmin: -4.2, total_arcmin: 4.3, ring_arcmin: 5 }, words: { alt: 'lower', az: 'east' }, at_unix: Date.now() / 1000, frame_mid_unix: 0, pending_jump: false, skipped: 0, updates: 'on' },
  overlay: null, previous_total_arcmin: 36, started_unix: 1.8e9, reason: null, ...over,
})

test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await post(page, '/polar/finish'); await post(page, '/polar/finish')
  await put(page, '/box', { mode: 'deepsky' })
})
test.afterEach(async ({ page }, info) => {
  await post(page, '/mount/stop'); await post(page, '/polar/finish'); await post(page, '/polar/finish')
  await put(page, '/debug/sim-polar', { enabled: false })
  await stopCapture(page)
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/camera/control', { id: 'exposure_us', value: 2000 })
  await put(page, '/camera/manual-exposure', { enabled: false })
  await put(page, '/box', { mode: 'solar' })
  void info
})

const open = async (page: Page) => { await page.getByTestId('ds-nav-equipment').click(); await page.getByTestId('eq-row-polar').click() }

for (const [name, vp] of [['desktop', VIEWS.desktop], ['ipad', VIEWS.ipad]] as const) {
  test(`${name}: the check list gives a reason for every refusal, Start is greyed with it, and nothing is clipped`, async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'the polar screen is not on a phone')
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await rewrite(page, (s) => { s.mount = null })
    await page.setViewportSize(vp)
    await page.goto('/')
    await open(page)
    await expect(page.getByTestId('polar-chk-mount')).toHaveAttribute('data-ok', 'no')
    await expect(page.getByTestId('polar-chk-mount')).toContainText('Connect the mount first')
    await expect(page.getByTestId('polar-start-go')).toBeDisabled()
    await expect(page.locator('#why-polar')).toContainText('Connect the mount first')
    // choosing "I turn it" drops the mount line: the camera is ready by itself (no live video in deep sky)
    await page.getByRole('button', { name: 'I turn it' }).click()
    await expect(page.getByTestId('polar-chk-mount')).toHaveAttribute('data-ok', 'yes')
    await expect(page.getByTestId('polar-chk-still')).toHaveAttribute('data-ok', 'yes')
    const box = await page.getByTestId('polar-start-go').boundingBox()
    expect(box!.x + box!.width).toBeLessThanOrEqual(vp.width + 0.5)
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(vp.width)
  })

  test(`${name}: the live screen has two big numbers with arrows and words, the green zone, Stop motion at 44 px and no clipping`, async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'the polar screen is not on a phone')
    await rewrite(page, (s) => { s.polar = run() })
    await page.setViewportSize(vp)
    await page.goto('/')
    await open(page)
    await expect(page.getByTestId('polar-alt-value')).toContainText('4.2′')
    await expect(page.getByTestId('polar-alt-value')).toContainText('↓')
    await expect(page.getByTestId('polar-alt-word')).toContainText('Lower the axis by 4.2′')
    await expect(page.getByTestId('polar-az-value')).toContainText('1.1′')
    await expect(page.getByTestId('polar-az-value')).toContainText('→')
    await expect(page.getByTestId('polar-az-word')).toContainText('toward the east')
    await expect(page.getByTestId('polar-total')).toContainText('Error in all: 4.3′')
    await expect(page.getByTestId('polar-live')).toHaveAttribute('data-good', 'no')
    await expect(page.getByTestId('polar-before')).toContainText('36.0′')
    const stop = page.getByTestId('polar-stop')
    await stop.scrollIntoViewIfNeeded()
    await expect(stop).toBeVisible()
    expect((await stop.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    for (const id of ['polar-alt', 'polar-az']) { const b = (await page.getByTestId(id).boundingBox())!; expect(b.x).toBeGreaterThanOrEqual(0); expect(b.x + b.width).toBeLessThanOrEqual(vp.width + 0.5) }
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(vp.width)
  })
}

// PA-5: what the box remembers (GET /api/polar/saved is replaced by a fixture: the server's own answer is pinned by its golden and the whole-run scenario)
for (const [name, vp] of [['desktop', VIEWS.desktop], ['ipad', VIEWS.ipad]] as const) {
  test(`${name}: the start screen says when the last alignment was and how good, lists four before it, and puts the last direction and turn back`, async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'the polar screen is not on a phone')
    const now = Math.floor(Date.now() / 1000)
    const r = (ago_s: number, total: number, kind = 'measured') => ({ at_unix: now - ago_s, at_utc: new Date((now - ago_s) * 1000).toISOString(), alt_arcmin: -1, az_arcmin: 2, total_arcmin: total, previous_total_arcmin: null, kind })
    const results = [r(3 * 86400 + 600, 2.04), r(5 * 86400, 7.5), r(6 * 86400, 31.2, 'live'), r(9 * 86400, 12), r(10 * 86400, 40), r(11 * 86400, 60)]
    await page.route('**/api/polar/saved', (route) => route.fulfill({ json: { setup: null, settings: { direction: 'east', step_deg: 45 }, last: results[0], results } }))
    await page.setViewportSize(vp)
    await page.goto('/')
    await open(page)
    await expect(page.getByTestId('polar-last')).toHaveText('Last alignment: 2.0′ off the pole, 3 days ago.')
    await expect(page.getByTestId('polar-last-note')).toContainText('says nothing about a mount that has been moved since')
    // the list shows the four before the last one, not the sixth
    await expect(page.getByTestId('polar-history').locator('li')).toHaveCount(4)
    await expect(page.getByTestId('polar-history').locator('li').nth(1)).toContainText('last live value (not measured again)')
    await expect(page.getByTestId('polar-dir-east')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('input[value="45"]')).toBeVisible()
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(vp.width)
    // a person's own choice is never overwritten by a late answer
    await page.getByTestId('polar-dir-west').click()
    await expect(page.getByTestId('polar-dir-west')).toHaveAttribute('aria-pressed', 'true')
  })
}

test('with nothing saved the start screen shows no last alignment', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the polar screen is not on a phone')
  await page.route('**/api/polar/saved', (route) => route.fulfill({ json: { setup: null, settings: null, last: null, results: [] } }))
  await page.goto('/')
  await open(page)
  await expect(page.getByTestId('polar-start')).toBeVisible()
  await expect(page.getByTestId('polar-saved')).toHaveCount(0)
})

test('the green zone: within 3 arcminutes the total says aligned', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the polar screen is not on a phone')
  await rewrite(page, (s) => { s.polar = run({ live: { ...run().live, error: err(-1, 0.5), bullseye: { x_arcmin: 0.5, y_arcmin: -1, total_arcmin: 1.1, ring_arcmin: 2 } } }) })
  await page.goto('/')
  await open(page)
  await expect(page.getByTestId('polar-live')).toHaveAttribute('data-good', 'yes')
  await expect(page.getByTestId('polar-total')).toContainText('Aligned')
})

for (const [name, vp] of [['portrait', VIEWS.phone], ['landscape', VIEWS.landscape]] as const) {
  test(`a phone (${name}) shows one status line with the two numbers, and Stop motion at 44 px`, async ({ page }) => {
    await rewrite(page, (s) => { s.polar = run() })
    await page.setViewportSize(vp)
    await page.goto('/')
    const line = page.getByTestId('polar-line')
    await expect(line).toContainText('Lower the axis by 4.2′')
    await expect(line).toContainText('toward the east')
    const stop = page.getByTestId('ds-stop-motion')
    await expect(stop).toBeVisible()
    expect((await stop.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(vp.width)
  })
}

const FAILS = ['polar.turn.dec_moved', 'polar.turn.wrong_way', 'polar.turn.no_motion', 'polar.turn.limit', 'polar.turn.time_cap', 'polar.turn.link_lost', 'polar.turn.stop_unconfirmed', 'polar.run.busy', 'polar.solve.no_solve']
test('every failure is a sentence with what to do, and the buttons the server allows', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the polar screen is not on a phone')
  let key = FAILS[0]
  await rewrite(page, (s) => { s.polar = run({ state: 'failed', live: null, measurement: null, points: [], turned_deg: 12, point: 1, reason: { key, params: { degrees: '1', seconds: '5', planned: '30', value: '3', error: 'x' }, text: `The server's sentence for ${key}.` } }) })
  await page.goto('/')
  await open(page)
  const seen = new Set<string>()
  for (const k of FAILS) {
    key = k
    await page.reload()
    await open(page)
    await expect(page.getByTestId('polar-reason')).toHaveAttribute('data-key', k)
    await expect(page.getByTestId('polar-reason')).toContainText(`The server's sentence for ${k}.`)
    const next = await page.getByTestId('polar-do-next').innerText()
    expect(next.length).toBeGreaterThan(20)
    seen.add(next)
    await expect(page.getByTestId('polar-continue')).toHaveText('Try again')
    await expect(page.getByTestId('polar-return')).toBeVisible()
    await expect(page.getByTestId('polar-finish')).toBeVisible()
    await expect(page.getByTestId('polar-stop')).toBeVisible()
  }
  expect(seen.size).toBe(FAILS.length) // each key says its own thing to do
})

test('the cross-hair is drawn on the live picture, and a far target says so in a chip', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the picture and its cross-hair are not on a phone')
  let inside = true
  await rewrite(page, (s) => {
    // the overlay belongs to one picture (`exposure_n`): the page dims it and says "waits for the solve" once the camera has delivered a newer one, and the
    // simulator's camera never stops. The picture count is held still so the test sees the overlay of ITS picture, as a run does between two solves.
    if (s.camera) s.camera.frames = 1000
    const w = s.camera?.width ?? 1000, h = s.camera?.height ?? 800
    s.polar = run({ overlay: inside
      ? { frame_seq: 5, exposure_n: 5, width: w, height: h, star_px: [w * 0.3, h * 0.4], target_px: [w * 0.5, h * 0.6], inside: true, distance_arcmin: 12, angle_deg: 40, paused: null }
      : { frame_seq: 5, exposure_n: 6, width: w, height: h, star_px: [w * 0.3, h * 0.4], target_px: [w * 3, h * -2], inside: false, distance_arcmin: 220, angle_deg: 312, paused: null } })
  })
  await page.goto('/')
  await page.getByTestId('ds-nav-monitor').click()
  await expect(page.getByTestId('polar-xhair')).toBeVisible()
  await expect(page.getByTestId('polar-xhair-star')).toBeVisible()
  await expect(page.getByTestId('polar-xhair-target')).toBeVisible()
  inside = false
  await page.reload()
  await page.getByTestId('ds-nav-monitor').click()
  await expect(page.getByTestId('polar-xhair-arrow')).toBeVisible()
  await expect(page.getByTestId('polar-xhair-chip')).toContainText('outside the picture')
  await expect(page.getByTestId('polar-xhair-chip')).toContainText('3.7°')
})

test('a cross-hair that is paused says why in a chip, never silently', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the picture is not on a phone')
  await rewrite(page, (s) => { s.polar = run({ overlay: { frame_seq: 0, exposure_n: 1, width: 0, height: 0, star_px: null, target_px: null, inside: false, distance_arcmin: null, angle_deg: null, paused: { key: 'polar.overlay.no_star', params: {}, text: 'No star the cross-hair could be drawn on: the picture shows too few or too narrow stars.' } } }) })
  await page.goto('/')
  await page.getByTestId('ds-nav-monitor').click()
  await expect(page.getByTestId('polar-xhair-chip')).toContainText('No star')
  await expect(page.getByTestId('polar-xhair')).toHaveCount(0)
})

test('Return and Measure again ask first; a hand run waits for "I turned it"', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the polar screen is not on a phone')
  await rewrite(page, (s) => { s.polar = run() })
  const posts: string[] = []
  await page.route('**/api/polar/**', (r) => { if (r.request().method() === 'GET') return r.fallback() // the list's badge reads the saved results; only what is sent counts
    posts.push(`${r.request().url().split('/api')[1]} ${r.request().postData() ?? ''}`); return r.fulfill({ status: 200, json: {} }) })
  await page.goto('/')
  await open(page)
  await page.getByTestId('polar-return').click()
  await expect(page.getByTestId('polar-confirm')).toContainText('turn the mount back 60°')
  expect(posts).toEqual([])
  await page.getByRole('button', { name: 'Cancel' }).click()
  await page.getByTestId('polar-again').click()
  await page.getByTestId('polar-confirm-go').click()
  await expect.poll(() => posts).toEqual(['/polar/measure-again {"confirm":true}'])
  await page.getByTestId('polar-updates').click()
  await expect.poll(() => posts.at(-1)).toBe('/polar/updates {"on":false}')
})

test('a whole run on the simulators: check, confirm, three pictures, the live numbers follow the screws', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a run takes the real time of two slow turns: one viewport is enough')
  test.setTimeout(240_000)
  // a night site: local solar time 23 h, so the Sun is far below the horizon
  const lon = ((((23 - (new Date().getUTCHours() + new Date().getUTCMinutes() / 60)) * 15 + 180) % 360) + 360) % 360 - 180
  expect((await put(page, '/site', { latitude: 40, longitude: lon })).ok()).toBe(true)
  await put(page, '/camera/control', { id: 'sim_scene', value: 4 })
  await put(page, '/camera/control', { id: 'exposure_us', value: 100000 })
  await put(page, '/camera/manual-exposure', { enabled: true })
  await post(page, '/camera/expose')
  await expect.poll(async () => (await status(page)).camera.picture_ready).toBe(true)
  // the mount 15 degrees of hour angle east of the meridian, at declination -20 (the meridian rule: the turn goes east, away from it)
  const jd = Date.now() / 86400000 + 2440587.5
  const lst = (((280.46061837 + 360.98564736629 * (jd - 2451545.0) + lon) % 360) + 360) % 360
  const ra = ((((lst + 15) % 360) + 360) % 360) / 15
  const g = await post(page, '/mount/goto', { coords: { ra_hours: ra, dec_deg: -20, epoch: 'j2000' }, name: 'polar test', confirm: true, allow_unsynced_clock: true })
  expect(g.ok(), await g.text()).toBe(true)
  await expect.poll(async () => { const m = (await status(page)).mount; return !!m && !m.slewing && !(await status(page)).goto }, { timeout: 60_000 }).toBe(true)
  await put(page, '/mount/tracking', { enabled: true })
  expect((await put(page, '/debug/sim-polar', { enabled: true, alt_error_arcmin: 30, az_error_arcmin: 20, solve_noise_arcsec: 0 })).ok()).toBe(true)
  await page.goto('/')
  await open(page)
  await page.getByLabel('Turn between pictures (degrees)').fill('8')
  await page.getByLabel('Turn between pictures (degrees)').press('Enter')
  await expect(page.getByTestId('polar-chk-arc')).toHaveAttribute('data-ok', 'yes', { timeout: 15_000 })
  await expect(page.getByTestId('polar-start-go')).toBeEnabled()
  await page.getByTestId('polar-start-go').click()
  // the confirmation says what turns, and Stop motion is on it
  await expect(page.getByTestId('polar-start-confirm')).toContainText('turn slowly about its right-ascension axis')
  await expect(page.getByTestId('polar-start-confirm').getByTestId('polar-stop')).toBeVisible()
  await page.getByTestId('polar-start-confirm-go').click()
  await expect(page.getByTestId('polar-run')).toBeVisible()
  await expect(page.getByTestId('polar-stop')).toBeVisible()
  await expect(page.getByTestId('polar-run')).toHaveAttribute('data-state', 'adjusting', { timeout: 180_000 })
  // the measurement found the injected error: 30 down and 20 west
  const val = async (id: string) => Number(await page.getByTestId(id).getAttribute('data-arcmin'))
  await expect.poll(() => val('polar-alt-value'), { timeout: 60_000 }).toBeGreaterThan(25)
  expect(await val('polar-alt-value')).toBeLessThan(35)
  await expect(page.getByTestId('polar-alt-word')).toContainText('Lower the axis')
  await expect(page.getByTestId('polar-az-word')).toContainText('toward the west')
  const before = Number(await page.getByTestId('polar-live').locator('[data-testid=polar-total]').innerText().then((x) => x.match(/[\d.]+/)![0]))
  // the person turns the screws: the simulated ones move the axis onto the pole, and the numbers shrink
  expect((await put(page, '/debug/sim-polar', { enabled: true, alt_error_arcmin: 30, az_error_arcmin: 20, solve_noise_arcsec: 0, screw_alt_arcmin: -30, screw_az_arcmin: -20 })).ok()).toBe(true)
  await expect.poll(async () => Number((await page.getByTestId('polar-total').innerText()).match(/[\d.]+/)![0]), { timeout: 90_000 }).toBeLessThan(Math.min(before, 5))
  await page.getByTestId('polar-finish').click()
  await expect(page.getByTestId('polar-run')).toHaveAttribute('data-state', 'done')
  await page.getByTestId('polar-finish').click()
  await expect(page.getByTestId('polar-start')).toBeVisible()
})
