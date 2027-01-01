import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// Plan's toolbar, Tonight and Month (L8a): the night the plan is for is chosen from a calendar of nights, and Tonight puts it back. The month is the box's own
// `GET /api/sky/month` (the sky's maths, no sky pack needed), so it runs for real on the simulators with a fictitious place.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
// the month is worked out by the box; the test build of the server is not optimised
const READ = 20_000
const pop = (page: Page) => page.getByTestId('plan-night-pop')
const days = (page: Page) => pop(page).getByTestId('mo-day')
const planPut = (page: Page) => page.waitForRequest((r) => r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url()))

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Plan screen is not on a phone in this screen')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await stopCapture(page)
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const open = async (page: Page) => {
  await page.goto('/')
  await page.goto('/#/plan')
  await page.getByTestId('plan-night').click()
  await expect(pop(page)).toBeVisible()
}
const openRead = async (page: Page) => { await open(page); await expect(days(page).first()).toBeVisible({ timeout: READ }) }

test('the route answers a month with a night a day, the Moon in its phases and no plan; a bad month is refused with its key', async ({ page }) => {
  const r = await (await page.request.get('/api/sky/month?month=2026-12')).json()
  expect(r.month).toBe('2026-12')
  expect(r.nights).toHaveLength(31)
  expect(r.targets).toEqual([])
  expect(r.tonight).toMatch(/^\d{4}-\d{2}-\d{2}$/)
  const lit = r.nights.map((n: { moon_illuminated: number }) => n.moon_illuminated)
  expect(Math.min(...lit)).toBeLessThan(0.1)
  expect(Math.max(...lit)).toBeGreaterThan(0.9)
  const bad = await page.request.get('/api/sky/month?month=2026-13')
  expect(bad.status()).toBe(400)
  expect((await bad.json()).key).toBe('error.sky.bad_month')
  expect((await page.request.get('/api/sky/month?plan=5c1f7a52-0e9d-4a6b-9a4d-5b0b6f1c2e01')).status()).toBe(404)
})

test('without a plan the calendar is there, its nights are read only with the reason, and it can go to the next and the previous month', async ({ page }) => {
  await openRead(page)
  const p = pop(page)
  await expect(p.getByTestId('mo')).toBeVisible()
  const n = await days(page).count()
  expect(n).toBeGreaterThanOrEqual(28)
  expect(n).toBeLessThanOrEqual(31)
  await expect(days(page).first()).toBeDisabled()
  await expect(p.getByTestId('mo-why')).toContainText('There is no plan yet')
  await expect(p.getByTestId('mo-no-plan')).toBeVisible()
  const month = await p.getByTestId('mo').getAttribute('data-month')
  await p.getByTestId('mo-next').click()
  await expect(p.getByTestId('mo')).not.toHaveAttribute('data-month', month!)
  await expect(days(page).first()).toBeVisible({ timeout: READ })
  await p.getByTestId('mo-prev').click()
  await expect(p.getByTestId('mo')).toHaveAttribute('data-month', month!)
})

test('the best nights of the plan\'s targets are marked, three at most each, and a night chosen is the plan\'s night; Tonight puts it back', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await openRead(page)
  const p = pop(page)
  await expect(p.getByTestId('mo-target')).toHaveCount(2)
  for (const row of await p.getByTestId('mo-target').all()) {
    const dates = await row.locator('time').count()
    expect(dates).toBeLessThanOrEqual(3)
    if (dates === 0) await expect(row).toContainText('Never up enough this month')
  }
  // a night that is a best night of a target carries its mark and says so
  const marked = p.locator('[data-testid=mo-day][data-best]')
  if ((await marked.count()) > 0) await expect(marked.first()).toHaveAttribute('aria-label', /one of the best nights of \d+ targets?/)
  // choose the last night of the month that is still to come
  const open_ = p.locator('[data-testid=mo-day]:not([disabled])')
  const last = open_.last()
  const date = (await last.getAttribute('data-date'))!
  const put = planPut(page)
  await last.click()
  const body = (await put).postDataJSON()
  expect(body.night).toBe(date)
  await expect(pop(page)).toHaveCount(0)
  await expect(page.getByTestId('plan-night')).toContainText(`Night: ${date}`)
  expect((await activePlan(page)).night).toBe(date)
  // Tonight is now available and puts the plan back on the next night that has not ended
  const tonight = page.getByTestId('tool-tonight')
  await expect(tonight).toBeEnabled()
  await expect(tonight).toHaveAttribute('aria-pressed', 'false')
  const put2 = planPut(page)
  await tonight.click()
  expect((await put2).postDataJSON().night).toBeNull()
  await expect(page.getByTestId('plan-night')).toContainText('Night: Tonight')
  // pressed, and not greyed: a greyed button says why, and there is nothing to say
  await expect(tonight).toHaveAttribute('aria-pressed', 'true')
  expect((await activePlan(page)).night ?? null).toBeNull()
  // the chosen night is the one the calendar marks
  await page.getByTestId('plan-night').click()
  await expect(days(page).first()).toBeVisible({ timeout: READ })
  await expect(pop(page).locator('[data-testid=mo-day][aria-pressed=true]')).toHaveAttribute('data-tonight', '')
})

test('nights that are over are not offered, and a night of a plan that a run holds is refused with the reason', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field'])
  await openRead(page)
  const past = pop(page).locator('[data-testid=mo-day][disabled]')
  const tonight = (await pop(page).locator('[data-testid=mo-day][data-tonight]').getAttribute('data-date'))!
  for (const d of await past.all()) expect((await d.getAttribute('data-date'))! < tonight).toBe(true)
  // the night that just ended stays one tap away (Tonight rolls on once no dark is left; the ended night is still reachable)
  const ended = new Date(Date.parse(`${tonight}T00:00:00Z`) - 86400000).toISOString().slice(0, 10)
  const endedDay = pop(page).locator(`[data-testid=mo-day][data-date="${ended}"]`)
  if ((await endedDay.count()) > 0) await expect(endedDay).toBeEnabled()
  // the box says a run holds the plan: the calendar and Tonight say why they are still
  await page.keyboard.press('Escape')
  await page.route(/\/api\/plans$/, async (route) => {
    const r = await route.fetch()
    const j = await r.json()
    j.plans = j.plans.map((x: object) => ({ ...x, running_run_id: 'run-1' }))
    await json(route, 200, j)
  })
  await page.reload()
  await page.getByTestId('plan-night').click()
  await expect(pop(page).getByTestId('mo-why')).toContainText('A run of this plan is going')
  await expect(days(page).last()).toBeDisabled()
  await expect(page.getByTestId('tool-tonight')).toBeDisabled()
})

test('no place and a failed read are said, and Read again asks once more', async ({ page }) => {
  // what the box answers is the test's to say, not the count of reads (the page may read once more at any time)
  let answer: 'no_site' | 'refused' | 'real' = 'no_site'
  await page.route(/\/api\/sky\/month/, async (route) => {
    if (answer === 'no_site') return json(route, 200, { site: null, reason_key: 'error.sky.no_site', nights: [], targets: [] })
    if (answer === 'refused') return json(route, 503, { error: 'a recording is running: this is worked out when it ends', key: 'error.sky.waits_for_recording', params: {} })
    return route.continue()
  })
  await open(page)
  await expect(pop(page).getByTestId('mo-no-site')).toContainText('Set the computer\'s place')
  await expect(pop(page).getByTestId('mo-next')).toBeDisabled()
  await page.keyboard.press('Escape')
  answer = 'refused'
  await page.getByTestId('plan-night').click()
  await expect(pop(page).getByTestId('mo-failed')).toContainText('a recording is running')
  answer = 'real'
  await pop(page).getByTestId('mo-again').click()
  await expect(days(page).first()).toBeVisible({ timeout: READ })
})

test('Coming up sits beside the month: eight rows, a dot on the days that have one, and a tap makes that the plan\'s night', async ({ page }) => {
  const NOW = Math.floor(Date.now() / 1000)
  const soon = NOW + 5 * 86400 + 3 * 3600 // an evening, so its night is the date it falls on
  const events = [{ kind: 'moon_phase', t: soon, t_local: '21:00', body: 'moon', phase: 'full', alt_deg: 30 }]
  await page.route('**/api/sky/events**', (r) => json(r, 200, { days: 56, from: NOW, site: { lat_deg: 40, lon_deg: -105 }, events }))
  await planWithTargets(page, ['Alpha Field'])
  await openRead(page)
  const row = pop(page).getByTestId('coming-row')
  await expect(row).toHaveCount(1)
  await expect(row).toContainText('Full Moon')
  const night = (await row.getAttribute('data-night'))!
  // the calendar marks it when it is on the month shown
  const cell = pop(page).locator(`[data-testid=mo-day][data-date="${night}"]`)
  if ((await cell.count()) > 0) await expect(cell).toHaveAttribute('data-event', '')
  const put = planPut(page)
  await row.click()
  expect((await put).postDataJSON().night).toBe(night)
})
