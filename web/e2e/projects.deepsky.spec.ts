import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { again, activePlan, clearPlans, planWithTargets } from './plan-target'

// Projects (ds.projects, L8a): the plan's targets over the coming nights: the goal of each, its three best nights among the next thirty, and one suggested night for
// the whole plan that *Use this night* writes as the plan's night. The box's own `GET /api/sky/month` answers it, so it runs for real on the simulators with a
// fictitious place. Nothing here starts a run or moves the mount.
const READ = 20_000 // the box works the months out; the test build of the server is not optimised
const panel = (page: Page) => page.locator('[data-panel="ds.projects"]')
const planPut = (page: Page) => page.waitForRequest((r) => r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url()))

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'Projects is not shown on a phone')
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

/** Projects is a card of the column: the column is opened with its button where the width rule hides it; the card is open in it. */
const openProjects = async (page: Page) => {
  if (await panel(page).count() === 0) await page.getByTestId('ws-column').click()
  await expect(panel(page)).toBeVisible()
  // the card is open in the column (the only card of the Plan column, cohesion K3: no chevron on an open card); a folded one is opened
  const fold = panel(page).locator('button.pf-collapse')
  if ((await fold.count()) && (await fold.getAttribute('aria-expanded')) === 'false') await fold.click()
  await expect(panel(page)).not.toHaveClass(/strip/)
  return panel(page)
}

const open = async (page: Page) => {
  await page.goto('/')
  await page.goto('/#/plan')
  return openProjects(page)
}

test('without a plan the panel says so, and the card of the column opens', async ({ page }) => {
  const p = await open(page)
  await expect(p.getByTestId('pj-no-plan')).toBeVisible()
})

test('each target has its goal and its best nights, one night is suggested for the whole plan, and Use this night writes it as the plan\'s night', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  // 20 frames of 120 s in one round: forty minutes a target
  const doc = await (await page.request.get(`/api/plans/${plan}`)).json()
  const { rev, ...body } = doc
  for (const x of body.form.targets) x.blocks = [{ id: '', enabled: true, filter: 'L', exposure_s: 120, count: 20 }]
  // a night that is none of the next thirty, so the suggestion is not the plan's night already
  body.night = '2099-01-01'
  expect((await again(() => page.request.put(`/api/plans/${plan}`, { data: body, headers: { 'If-Match': `"${rev}"` } }))).status()).toBe(200)
  const p = await open(page)
  await expect(p.getByTestId('pj-target')).toHaveCount(2, { timeout: READ })
  await expect(p.getByTestId('pj-goal').first()).toHaveText('0 h 40 min planned')
  for (const row of await p.getByTestId('pj-target').all()) expect(await row.locator('time').count()).toBeLessThanOrEqual(3)
  await expect(p.getByTestId('pj-only-suggests')).toContainText('never starts a run or moves the mount')
  await expect(p.getByTestId('pj-progress-later')).toContainText('not kept yet')
  const suggest = p.getByTestId('pj-suggest')
  await expect(suggest).toBeVisible()
  const date = (await suggest.getAttribute('data-date'))!
  expect(date).toMatch(/^\d{4}-\d{2}-\d{2}$/)
  // the suggestion is the best night of the same numbers the Month view has: no night of the month is better for the plan as a whole
  const month = await (await page.request.get(`/api/sky/month?plan=${(await activePlan(page)).id}`)).json()
  const total = (i: number) => month.targets.reduce((s: number, x: { usable: number[] }) => s + x.usable[i], 0)
  const at = month.nights.findIndex((n: { date: string }) => n.date === date)
  if (at >= 0) for (let i = 0; i < month.nights.length; i++) if (month.nights[i].date >= month.tonight) expect(total(i)).toBeLessThanOrEqual(total(at) + 0.011)
  const put = planPut(page)
  await p.getByTestId('pj-use').click()
  expect((await put).postDataJSON().night).toBe(date)
  await expect(page.getByTestId('plan-night')).toContainText(`Night: ${date}`)
  await expect(p.getByTestId('pj-use')).toBeDisabled()
  expect((await activePlan(page)).night).toBe(date)
})

test('a plan with no target that is on says so; a read that fails says so and Read again asks once more', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  const doc = await (await page.request.get(`/api/plans/${plan}`)).json()
  const { rev, ...body } = doc
  body.form.targets[0].enabled = false
  expect((await again(() => page.request.put(`/api/plans/${plan}`, { data: body, headers: { 'If-Match': `"${rev}"` } }))).status()).toBe(200)
  const p = await open(page)
  await expect(p.getByTestId('pj-no-targets')).toBeVisible()
  body.form.targets[0].enabled = true
  const now = await (await page.request.get(`/api/plans/${plan}`)).json()
  expect((await again(() => page.request.put(`/api/plans/${plan}`, { data: { ...body, rev: undefined }, headers: { 'If-Match': `"${now.rev}"` } }))).status()).toBe(200)
  // refused until the test says so: the page from before the reload reads too, and a count of reads would be its to use up
  let refuse = true
  await page.route(/\/api\/sky\/month/, async (route) => {
    if (refuse) return route.fulfill({ status: 503, contentType: 'application/json', body: JSON.stringify({ error: 'a recording is running: this is worked out when it ends', key: 'error.sky.waits_for_recording', params: {} }) })
    return route.continue()
  })
  await page.reload()
  await openProjects(page)
  await expect(panel(page).getByTestId('pj-failed')).toContainText('a recording is running', { timeout: READ })
  refuse = false
  await panel(page).getByTestId('pj-again').click()
  await expect(panel(page).getByTestId('pj-target')).toHaveCount(1, { timeout: READ })
})
