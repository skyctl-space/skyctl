import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { again, clearPlans, makeObject } from './plan-target'

// A real run on the simulators, through the routes the page itself uses (plans made with POST /api/plans, then Start = POST /api/run): what Night says is what the run does
// (a target waits for its lowest altitude, one that never gets there is skipped and said), the counts move while a block is taken, and an exposure the camera cannot take
// is refused instead of being shortened. Nothing is stubbed. The place is chosen so that it is midnight there now.
const jd = () => Date.now() / 86400000 + 2440587.5
const lonAtMidnight = () => { const h = (Date.now() / 1000 % 86400) / 3600; const x = ((24 - h) % 24) * 15; return Math.round((x <= 180 ? x : x - 360) * 100) / 100 }
/** Local sidereal time in degrees. */
const lst = (lon: number) => ((280.46061837 + 360.98564736629 * (jd() - 2451545) + lon) % 360 + 360) % 360

const status = async (page: Page) => (await page.request.get('/api/status')).json()
const events = async (page: Page) => JSON.stringify(await (await page.request.get('/api/debug/events')).json())

async function setup(page: Page): Promise<number> {
  await resetSimulators(page)
  const post = (path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await post('/camera/close')
  expect((await post('/camera/open', { driver: 'simulator', id: 'sim_cooled' })).ok()).toBe(true)
  await page.request.put('/api/profile', { data: { id: 'deep_sky' } })
  const lon = lonAtMidnight()
  expect((await page.request.put('/api/site', { data: { latitude: 50, longitude: lon } })).ok()).toBe(true)
  await clearPlans(page)
  return lon
}

interface Want { name: string; ra: number; dec: number; exposure?: number; count?: number }
/** A plan made the way the page makes it: an empty plan, *Add to the night* for each object (the box gives it the plan's defaults, the lowest altitude too), then the edit of its frames. */
async function makePlan(page: Page, wants: Want[]): Promise<string> {
  const form = { start: { when_sun_below_deg: 0 }, end: { when_sun_above_deg: 0, then: 'tracking_off', cooler_off: false } }
  const made = await again(() => page.request.post('/api/plans', { data: { name: 'Run night', form } }))
  expect(made.status()).toBe(201)
  const plan = (await made.json()).id as string
  const rev = async () => (await (await page.request.get(`/api/plans/${plan}`)).json()).rev
  for (const w of wants) {
    const id = await makeObject(page, w.name, w.ra, w.dec)
    const r = await again(async () => page.request.post(`/api/plans/${plan}/targets`, { data: { object_id: id, mode: 'add' }, headers: { 'If-Match': `"${await rev()}"` } }))
    expect(r.ok()).toBe(true)
  }
  const doc = await (await page.request.get(`/api/plans/${plan}`)).json()
  doc.form.targets.forEach((t: Record<string, unknown>, i: number) => {
    t.centre_on_start = false
    t.blocks = [{ filter: null, exposure_s: wants[i].exposure ?? 1, count: wants[i].count ?? 4, enabled: true }]
  })
  const { rev: at, tree: _tree, ...body } = doc
  const put = await again(() => page.request.put(`/api/plans/${plan}`, { data: body, headers: { 'If-Match': `"${at}"` } }))
  expect(put.ok()).toBe(true)
  await again(() => page.request.put('/api/plans/active', { data: { id: plan } }))
  return plan
}

const start = (page: Page, plan: string) => page.request.post('/api/run', { data: { plan_id: plan, preauth: 'wait_for_me' } })

test.describe('a real run', () => {
  test.skip(({ isMobile }) => isMobile, 'the server does the same from any screen')
  test.describe.configure({ timeout: 120_000 })
  test.afterEach(async ({ page }) => {
    await page.request.post('/api/night/plan/stop', { data: {} })
    await expect.poll(async () => (await status(page)).filter_plan?.phase ?? 'none', { timeout: 30_000 }).not.toBe('running')
    // an ended run stays on the box: the next spec must find it ready
    await page.request.post('/api/debug/sim-reset', { data: {} })
    await clearPlans(page)
    await page.request.put('/api/box', { data: { mode: 'solar' } })
  })

  test('counts move while a block is being taken', async ({ page }) => {
    await setup(page)
    const plan = await makePlan(page, [{ name: 'Near the pole', ra: 45, dec: 78, count: 30 }])
    expect((await start(page, plan)).status()).toBe(200)
    await expect.poll(async () => {
      const s = await status(page)
      const journal = (s.plan_run?.frames ?? []).reduce((n: number, f: { done: number }) => n + f.done, 0)
      return s.plan_run?.state === 'imaging' && s.filter_plan.frames_done >= 3 && s.filter_plan.frames_done < 30 && journal >= 3 && s.capture.state !== 'idle'
    }, { timeout: 40_000, intervals: [200] }).toBe(true)
  })

  test('a target waits, with the mount not tracking, until it is above its lowest altitude', async ({ page }) => {
    const lon = await setup(page)
    // six hours east of the meridian at declination 20: about 15 degrees high now and rising
    const plan = await makePlan(page, [{ name: 'Still low', ra: (lst(lon) + 90) % 360, dec: 20 }])
    expect((await start(page, plan)).status()).toBe(200)
    await expect.poll(async () => { const s = await status(page); return [s.plan_run?.state, s.plan_run?.waiting_for, s.mount?.tracking] }, { timeout: 20_000 }).toEqual(['waiting', 'target_up', false])
    expect((await status(page)).filter_plan.frames_done).toBe(0)
  })

  test('a target that never gets high enough is skipped and said, and the run does not call it done', async ({ page }) => {
    const lon = await setup(page)
    const plan = await makePlan(page, [{ name: 'Near the pole', ra: 45, dec: 78, count: 2 }, { name: 'Never up', ra: lst(lon), dec: -60 }])
    expect((await start(page, plan)).status()).toBe(200)
    await expect.poll(async () => (await status(page)).plan_run?.state, { timeout: 60_000 }).toBe('done')
    const run = (await status(page)).plan_run
    expect(run.message).toContain('Never up')
    expect(run.message).toMatch(/skipped/i)
    expect(await events(page)).not.toContain('The run is done: 2 targets')
  })

  test('Start cools a cooled camera, and the Start sheet switches it off', async ({ page }) => {
    await setup(page)
    const cooler = async () => (await status(page)).camera.cooler
    const off = () => page.request.put('/api/camera/cooler', { data: { on: false } })
    await off()
    const plan = await makePlan(page, [{ name: 'Near the pole', ra: 45, dec: 78, count: 3 }])
    await page.goto('/#/sequence')
    await page.getByTestId('plan-start').first().click()
    const sheet = page.getByTestId('plan-start-ask')
    await expect(sheet).toContainText('It cools the camera to')
    await sheet.getByRole('switch', { name: /Cool the camera to/ }).click()
    await expect(sheet.getByTestId('plan-start-warm')).toBeVisible()
    await page.getByTestId('plan-start-yes').click()
    await expect.poll(async () => (await status(page)).plan_run?.state, { timeout: 40_000 }).toBe('done')
    expect((await cooler()).on).toBe(false)
    // the plan is let go a moment after the run says it is over
    await expect.poll(async () => (await start(page, plan)).status(), { timeout: 20_000 }).toBe(200)
    await expect.poll(async () => (await cooler()).on, { timeout: 20_000 }).toBe(true)
    await expect.poll(async () => (await status(page)).plan_run?.state, { timeout: 40_000 }).toBe('done')
    await off()
  })

  test('an exposure longer than the camera takes is refused at Check and at Start', async ({ page }) => {
    await setup(page)
    const plan = await makePlan(page, [{ name: 'Near the pole', ra: 45, dec: 78, exposure: 15 }])
    await expect.poll(async () => {
      const check = await (await page.request.get(`/api/plans/${plan}/check`)).json()
      return JSON.stringify(check.blocking ?? [])
    }).toContain('plan.check.exposure_too_long')
    const r = await start(page, plan)
    expect(r.status()).toBe(400)
    expect((await r.json()).error).toContain('15 s')
  })
})

test('the phone lists the notices that are waiting under Alerts', async ({ page, isMobile }) => {
  test.skip(!isMobile, 'a wide screen has them in the status bar')
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        s.notices = [{ id: 7, level: 'warning', at: new Date().toISOString(), text: 'Turn the mount over by hand.', acked: false }]
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
  await page.goto('/')
  await page.getByRole('button', { name: 'Alerts' }).click()
  await expect(page.getByTestId('alerts-list')).toContainText('Turn the mount over by hand.')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})
