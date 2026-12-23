import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// The Inspector edits the chosen target of the box's plan (U3 of docs/project/deep-sky/plan-workspace.md, K5b): the blocks with gain, the start and
// end rules, autofocus every N in the Advanced fold, and the greyed states. A target is chosen in the Night. Runs on the deep-sky server against the simulators.
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const planPut = (page: Page) => page.waitForRequest((r) => r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url()))
/** A write of the plan in a test's setup: the box keeps 10 plan writes a second (the setup just wrote a few), so a 429 is asked again after a second, as the page does. */
async function putPlan(page: Page, plan: string, data: object, rev: number) {
  for (let i = 0; i < 4; i++) {
    const r = await page.request.put(`/api/plans/${plan}`, { data, headers: { 'If-Match': `"${rev}"` } })
    if (r.status() !== 429) return r.status()
    await new Promise((ok) => setTimeout(ok, 1100))
  }
  return 429
}
/** The plan's targets get one block each (a target made with the routes has none; *Use as target* copies the plan's defaults). */
async function giveBlocks(page: Page, plan: string, blocks: object[] = [{ enabled: true, filter: null, exposure_s: 120, count: 20, gain: null }]) {
  const cur = await activePlan(page)
  for (const x of cur.form.targets) x.blocks = structuredClone(blocks)
  expect(await putPlan(page, plan, { name: cur.name, form: cur.form }, cur.rev)).toBe(200)
}
/** The Sequence with the n-th target chosen in the Night: its Inspector. */
const form = async (page: Page, n = 0) => {
  await page.goto('/'); await page.goto('/#/sequence')
  await page.getByTestId('night-target-pick').nth(n).click()
  const f = panel(page, 'inspector')
  await expect(f.getByTestId('insp-target')).toBeVisible()
  return f
}
/** Opens the one Advanced fold. */
const advanced = async (f: ReturnType<typeof panel>) => {
  const d = f.getByTestId('insp-advanced')
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
}

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Inspector is not on a phone')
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
  await page.request.post('/api/focuser/close')
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('the Night chooses the target and the Inspector shows that target; an edit is one PUT with If-Match and the device setting is not written', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await giveBlocks(page, plan)
  // give the second target its own blocks
  const cur = await activePlan(page)
  cur.form.targets[1].blocks = [{ enabled: true, filter: null, exposure_s: 60, count: 7, gain: 90 }]
  expect(await putPlan(page, plan, { name: cur.name, form: cur.form }, cur.rev)).toBe(200)
  await page.goto('/')
  let f = await form(page)
  await expect(f.getByTestId('insp-title')).toContainText('Alpha Field')
  await expect(page.getByTestId('night-target')).toHaveCount(2)
  f = await form(page, 1)
  await expect(f.getByTestId('insp-title')).toContainText('Beta Field')
  await expect(f.getByLabel('Frames', { exact: true })).toHaveValue('7')
  await expect(f.getByLabel('Seconds', { exact: true })).toHaveValue('60')
  await expect(f.getByLabel('Gain', { exact: true })).toHaveValue('90')

  const rev = (await activePlan(page)).rev
  const put = planPut(page)
  await f.getByLabel('Frames', { exact: true }).fill('9')
  await f.getByLabel('Frames', { exact: true }).press('Enter')
  const req = await put
  expect(req.headers()['if-match']).toBe(`"${rev}"`)
  const body = req.postDataJSON()
  expect(body.form.targets[1].blocks[0].count).toBe(9)
  expect(body.form.targets[0].blocks[0].count).not.toBe(9)
  expect(body.tree).toBeUndefined()
  await expect.poll(async () => (await activePlan(page)).form.targets[1].blocks[0].count).toBe(9)
  // the old device setting is not written
  const old = await page.evaluate(() => new Promise<unknown>((ok) => { const r = indexedDB.open('skyctl', 1); r.onsuccess = () => { const g = r.result.transaction('device').objectStore('device').get('capture-plan'); g.onsuccess = () => ok(g.result ?? null); g.onerror = () => ok(null) }; r.onerror = () => ok(null) }))
  expect(old).toBeNull()
  // a second page sees the change
  const other = await page.context().newPage()
  await other.goto('/#/sequence')
  await other.getByTestId('night-target-pick').nth(1).click()
  await expect(other.getByLabel('Frames', { exact: true })).toHaveValue('9')
})

test('blocks: add, per-step gain, turn off; start and end rules; autofocus every N is off by default and says it was never tried', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  const f = await form(page)
  await expect(f.getByTestId('ds-no-blocks')).toContainText('no blocks yet')
  await giveBlocks(page, plan)
  await form(page)
  await expect(f.getByTestId('ds-step')).toHaveCount(1)
  let put = planPut(page)
  await f.getByTestId('ds-add-step').click()
  expect((await put).postDataJSON().form.targets[0].blocks).toHaveLength(2)
  await expect(f.getByTestId('ds-step')).toHaveCount(2)
  put = planPut(page)
  await f.getByTestId('ds-step').nth(1).click()
  await f.getByLabel('Gain', { exact: true }).fill('120')
  await f.getByLabel('Gain', { exact: true }).press('Enter')
  expect((await put).postDataJSON().form.targets[0].blocks[1].gain).toBe(120)
  put = planPut(page)
  await advanced(f)
  await f.getByTestId('insp-field-block_on').getByRole('switch').click()
  expect((await put).postDataJSON().form.targets[0].blocks[1].enabled).toBe(false)

  // the start time is typed, not picked
  await f.getByTestId('insp-start').selectOption('at_time')
  put = planPut(page)
  await f.getByTestId('insp-start_time').fill('23:30')
  await f.getByTestId('insp-start_time').press('Enter')
  expect((await put).postDataJSON().form.targets[0].start).toEqual({ rule: 'at_time', at_local: '23:30' })
  // the saved plan has come back (its check names the time) before the next edit, or the field is made again under the typing
  await expect(page.getByText(/Alpha Field.*11:30 PM/).first()).toBeVisible()
  await f.getByTestId('insp-start_time').fill('25:99')
  await f.getByTestId('insp-start_time').press('Enter')
  await expect(f.getByRole('alert').filter({ hasText: 'HH:MM' })).toBeVisible()
  put = planPut(page)
  await f.getByTestId('insp-end').selectOption('low')
  expect((await put).postDataJSON().form.targets[0].end.below_alt_deg).toBe(30)

  // autofocus at the start: off by default, greyed with its reason without a focuser, the note always (the Advanced fold)
  await advanced(f)
  expect((await activePlan(page)).form.targets[0].autofocus.at_start).toBe(false)
  await expect(f.getByRole('switch', { name: 'Autofocus at the start' })).toBeDisabled()
  await expect(f.getByTestId('insp-advanced')).toContainText('No focuser is connected.')
  await expect(f.getByTestId('ds-af-note')).toHaveText('Autofocus during a run has not been tried on a real focuser yet.')
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  await expect(f.getByRole('switch', { name: 'Autofocus at the start' })).toBeEnabled({ timeout: 30_000 })
})

test('the goal across nights: hours in the selected filter\'s box, blank is no goal, and Review\'s "no goal set" leads to the field', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan, ['Ha', 'OIII'].map((filter) => ({ enabled: true, filter, exposure_s: 120, count: 20, gain: null })))
  await page.setViewportSize({ width: 1180, height: 820 })
  const f = await form(page)
  const goal = f.getByLabel('Goal across nights (h)')
  await expect(goal).toHaveValue('')
  let put = planPut(page)
  await goal.fill('10,5')
  await goal.press('Enter')
  expect((await put).postDataJSON().form.targets[0].goal_h).toEqual({ Ha: 10.5 })
  await expect(page.getByTestId('night-row-goal').first()).toHaveText('goal 10.5 h')
  await expect(f.getByTestId('insp-goal-box')).toContainText('0 s kept so far')
  await expect(f.getByTestId('insp-goal-box')).toContainText('tonight adds 40 min')
  put = planPut(page)
  await goal.fill('')
  await goal.press('Enter')
  expect((await put).postDataJSON().form.targets[0].goal_h).toBeUndefined()

  // Review shows a night (the box's frames are given by the test); its "no goal set" opens Night on this target's goal
  const target = (await activePlan(page)).form.targets[0]
  const started = new Date(Date.now() - 3600_000).toISOString()
  await page.route(`**/api/plans/${plan}/progress`, (r) => r.fulfill({ json: { plan_id: plan, targets: [{ id: target.id, object_id: target.object.id, name: 'Alpha Field', goal_h: {}, nights: [{ run_id: 'run_goal', started, kept_s: { Ha: 5400 } }] }] } }))
  await page.route('**/api/run/*/frames', (r) => (r.request().url().includes('run_goal') ? r.fulfill({ json: { run_id: 'run_goal', targets: [], frames: [], pending: 0 } }) : r.fulfill({ status: 404, json: { error: 'no such run' } })))
  await page.goto('/#/review')
  await page.reload() // a fresh page reads the progress the test gives
  await page.getByTestId('ds-review-no-goal').click()
  await expect(page).toHaveURL(/#\/sequence$/)
  await expect(panel(page, 'inspector').getByLabel('Goal across nights (h)')).toBeFocused()
  await expect(panel(page, 'inspector').getByTestId('insp-goal-box')).toContainText('1 h 30 min kept so far')
})

test('a change on another device is not written over: the Inspector says so and reads the plan again', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  const f = await form(page)
  const cur = await activePlan(page)
  expect(await putPlan(page, plan, { name: 'Changed elsewhere', form: cur.form }, cur.rev)).toBe(200)
  await f.getByLabel('Frames', { exact: true }).fill('5')
  await f.getByLabel('Frames', { exact: true }).press('Enter')
  await expect(f.getByTestId('plan-conflict')).toContainText('changed on another device')
  expect((await activePlan(page)).form.targets[0].blocks[0].count).not.toBe(5)
  await expect(f.getByLabel('Frames', { exact: true })).toBeDisabled()
  await f.getByTestId('plan-reload').click()
  await expect(f.getByTestId('plan-conflict')).toHaveCount(0)
  await expect(f.getByLabel('Frames', { exact: true })).toBeEnabled()
  await expect(page.getByTestId('plan-picker')).toContainText('Changed elsewhere')
})

test('a target edited in the tree is read only (a live run\'s own locks are in plan-run-edit.deepsky.spec.ts)', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await giveBlocks(page, plan)
  const f = await form(page)
  // a target that was edited in the tree (the server keeps the mark) is read only, with the words
  await page.route(new RegExp(`/api/plans/${plan}$`), async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch()
    const body = await r.json()
    body.form.targets[1].detached = true
    await route.fulfill({ response: r, json: body })
  })
  await page.reload()
  await page.getByTestId('night-target-pick').nth(1).click()
  await expect(f.getByTestId('insp-lock')).toContainText('Edited in the tree')
  await expect(f.getByLabel('Frames', { exact: true })).toBeDisabled()
})

test('a value the box refuses is said in words from its key, and the Inspector keeps what the box has', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  const f = await form(page)
  await page.route(/\/api\/plans\/[0-9a-f-]{36}$/, async (route) => {
    if (route.request().method() !== 'PUT') return route.continue()
    await route.fulfill({ status: 400, contentType: 'application/json', body: JSON.stringify({ error: 'a value in the plan is not allowed: form.targets[0].blocks[0].exposure_s', key: 'error.plan.bad_value', params: { field: 'form.targets[0].blocks[0].exposure_s' } }) })
  })
  await f.getByLabel('Seconds', { exact: true }).fill('90')
  await f.getByLabel('Seconds', { exact: true }).press('Enter')
  await expect(f.getByRole('alert')).toContainText('exposure_s')
  expect((await activePlan(page)).form.targets[0].blocks[0].exposure_s).not.toBe(90)
})
