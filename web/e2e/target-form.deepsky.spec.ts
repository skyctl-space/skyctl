import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// The Target form edits the selected target of the box's plan (U3 of docs/project/deep-sky/plan-workspace.md): the chooser, the blocks with gain, the start and
// end rules, autofocus every N, the plan's settings, and the greyed states. Runs on the deep-sky server against the simulators.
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
const form = async (page: Page) => { await page.goto('/'); await page.goto('/#/sequence'); const f = panel(page, 'target_form'); await expect(f.getByTestId('ds-target-chooser')).toBeVisible(); return f }

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Target form is not on a phone')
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

test('the chooser switches the target and the form shows that target; an edit is one PUT with If-Match and the device setting is not written', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await giveBlocks(page, plan)
  // give the second target its own blocks
  const cur = await activePlan(page)
  cur.form.targets[1].blocks = [{ enabled: true, filter: null, exposure_s: 60, count: 7, gain: 90 }]
  expect(await putPlan(page, plan, { name: cur.name, form: cur.form }, cur.rev)).toBe(200)
  await page.goto('/')
  const f = await form(page)
  await expect(f.getByTestId('ds-current-target')).toContainText('Target: Alpha Field')
  await expect(f.getByTestId('ds-target-chooser').locator('option')).toHaveText(['1. Alpha Field, at once', '2. Beta Field, at once'])
  await f.getByTestId('ds-target-chooser').selectOption({ index: 1 })
  await expect(f.getByTestId('ds-current-target')).toContainText('Target: Beta Field')
  await expect(f.getByLabel('Frames 1')).toHaveValue('7')
  await expect(f.getByLabel('Seconds 1')).toHaveValue('60')
  await expect(f.getByLabel('Gain 1')).toHaveValue('90')

  const rev = (await activePlan(page)).rev
  const put = planPut(page)
  await f.getByLabel('Frames 1').fill('9')
  await f.getByLabel('Frames 1').press('Enter')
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
  await other.getByTestId('ds-target-chooser').selectOption({ index: 1 })
  await expect(other.getByLabel('Frames 1')).toHaveValue('9')
})

test('blocks: add, per-step gain, turn off; start and end rules; autofocus every N is off by default and says it was never tried', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  const f = await form(page)
  await expect(f.getByTestId('ds-no-blocks')).toContainText('no blocks yet')
  await giveBlocks(page, plan)
  await page.reload()
  await expect(f.getByTestId('ds-step')).toHaveCount(1)
  let put = planPut(page)
  await f.getByTestId('ds-add-step').click()
  expect((await put).postDataJSON().form.targets[0].blocks).toHaveLength(2)
  await expect(f.getByTestId('ds-step')).toHaveCount(2)
  put = planPut(page)
  await f.getByLabel('Gain 2').fill('120')
  await f.getByLabel('Gain 2').press('Enter')
  expect((await put).postDataJSON().form.targets[0].blocks[1].gain).toBe(120)
  put = planPut(page)
  await f.getByRole('switch', { name: 'Block 2 on' }).click()
  expect((await put).postDataJSON().form.targets[0].blocks[1].enabled).toBe(false)

  // the start time is typed, not picked
  await f.getByTestId('ds-start-rule').selectOption('at_time')
  put = planPut(page)
  await f.getByTestId('ds-start-time').fill('23:30')
  await f.getByTestId('ds-start-time').press('Enter')
  expect((await put).postDataJSON().form.targets[0].start).toEqual({ rule: 'at_time', at_local: '23:30' })
  await expect(f.getByTestId('ds-target-chooser').locator('option').first()).toHaveText('1. Alpha Field, 23:30')
  await f.getByTestId('ds-start-time').fill('25:99')
  await f.getByTestId('ds-start-time').press('Enter')
  await expect(f.getByRole('alert').filter({ hasText: 'HH:MM' })).toBeVisible()
  put = planPut(page)
  await f.getByRole('switch', { name: 'End when the target is low' }).click()
  expect((await put).postDataJSON().form.targets[0].end.below_alt_deg).toBe(30)

  // autofocus: off by default, greyed with its reason without a focuser, the note always
  const a = (await activePlan(page)).form.targets[0].autofocus
  expect(a.at_start).toBe(false)
  expect(a.every_frames ?? null).toBeNull()
  await expect(f.getByRole('switch', { name: 'Autofocus every N frames' })).not.toBeChecked()
  await expect(f.getByRole('switch', { name: 'Autofocus every N frames' })).toBeDisabled()
  await expect(f.getByTestId('ds-target-moves')).toContainText('No focuser is connected.')
  await expect(f.getByTestId('ds-af-note')).toHaveText('Autofocus during a run has not been tried on a real focuser yet.')
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  const every = f.getByRole('switch', { name: 'Autofocus every N frames' })
  await expect(every).toBeEnabled({ timeout: 30_000 })
  put = planPut(page)
  await every.click()
  expect((await put).postDataJSON().form.targets[0].autofocus.every_frames).toBe(20)
  put = planPut(page)
  await f.getByLabel('Autofocus after every (frames)').fill('12')
  await f.getByLabel('Autofocus after every (frames)').press('Enter')
  expect((await put).postDataJSON().form.targets[0].autofocus.every_frames).toBe(12)
  // the plan's own settings
  put = planPut(page)
  await f.getByRole('radio', { name: 'Home' }).click()
  await put
  await expect.poll(async () => (await activePlan(page)).form.end.then).toBe('home')
})

test('a change on another device is not written over: the form says so and reads the plan again', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  const f = await form(page)
  const cur = await activePlan(page)
  expect(await putPlan(page, plan, { name: 'Changed elsewhere', form: cur.form }, cur.rev)).toBe(200)
  await f.getByLabel('Frames 1').fill('5')
  await f.getByLabel('Frames 1').press('Enter')
  await expect(f.getByTestId('plan-conflict')).toContainText('changed on another device')
  expect((await activePlan(page)).form.targets[0].blocks[0].count).not.toBe(5)
  await expect(f.getByLabel('Frames 1')).toBeDisabled()
  await f.getByTestId('plan-reload').click()
  await expect(f.getByTestId('plan-conflict')).toHaveCount(0)
  await expect(f.getByLabel('Frames 1')).toBeEnabled()
  await expect(f.getByTestId('ds-current-target')).toContainText('plan Changed elsewhere')
})

test('while a run of the plan is active the form is greyed with the reason, and a target edited in the tree is read only', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await giveBlocks(page, plan)
  let running = true
  await page.route(/\/api\/plans$/, async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    if (running) body.plans = body.plans.map((p: { id: string }) => (p.id === plan ? { ...p, running_run_id: 'run-1' } : p))
    await route.fulfill({ response: r, json: body })
  })
  const f = await form(page)
  await expect(f.getByLabel('Frames 1')).toBeDisabled()
  await expect(f.getByTestId('ds-form-lock')).toContainText('A run of this plan is going. Change it through the run.')
  await expect(f.getByTestId('ds-add-step')).toBeDisabled()
  running = false
  // a target that was edited in the tree (the server keeps the mark) is read only, with the words
  await page.route(new RegExp(`/api/plans/${plan}$`), async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch()
    const body = await r.json()
    body.form.targets[1].detached = true
    await route.fulfill({ response: r, json: body })
  })
  await page.reload()
  await f.getByTestId('ds-target-chooser').selectOption({ index: 1 })
  await expect(f.getByTestId('ds-detached')).toContainText('Edited in the tree')
  await expect(f.getByLabel('Frames 1')).toBeDisabled()
})

test('a value the box refuses is said in words from its key, and the form keeps what the box has', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  const f = await form(page)
  await page.route(/\/api\/plans\/[0-9a-f-]{36}$/, async (route) => {
    if (route.request().method() !== 'PUT') return route.continue()
    await route.fulfill({ status: 400, contentType: 'application/json', body: JSON.stringify({ error: 'a value in the plan is not allowed: form.targets[0].blocks[0].exposure_s', key: 'error.plan.bad_value', params: { field: 'form.targets[0].blocks[0].exposure_s' } }) })
  })
  await f.getByLabel('Seconds 1').fill('90')
  await f.getByLabel('Seconds 1').press('Enter')
  await expect(f.getByRole('alert')).toContainText('exposure_s')
  expect((await activePlan(page)).form.targets[0].blocks[0].exposure_s).not.toBe(90)
})
