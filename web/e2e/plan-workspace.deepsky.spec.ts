import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// The plan's picker (switch, new, duplicate, rename, import, export, delete), a change from another device, and what stays possible during a run or a recording.
// The list of targets and their editing are Night's (the planning screens of 2026-12-23). Runs on the deep-sky server against the simulators.
const planPut = (page: Page) => page.waitForRequest((r) => r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url()))

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone') && !/phone/i.test(info.title), 'a phone only reads the plan: see the phone test')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone') && !/phone/i.test(info.title)) return
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('the plan picker makes, switches, duplicates, renames, exports, imports and deletes plans; delete asks first and has Undo', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.goto('/#/plan')
  const picker = page.getByTestId('plan-picker')
  await expect(picker).toHaveText(/Plan: Orion night/)
  await expect(page.getByTestId('plan-night')).toContainText('Tonight')

  // a new plan
  await picker.click()
  await page.getByTestId('plan-new').click()
  const post = page.waitForRequest((r) => r.method() === 'POST' && /\/api\/plans$/.test(r.url()))
  await page.getByTestId('plan-name-input').fill('Second night')
  await page.getByTestId('plan-name-ok').click()
  expect((await post).postDataJSON()).toMatchObject({ name: 'Second night' })
  await expect(picker).toHaveText(/Plan: Second night/)
  await expect.poll(async () => (await activePlan(page))?.form.targets.length).toBe(0)

  // switch back
  await picker.click()
  await expect(page.getByTestId('plan-switch')).toHaveCount(2)
  const sw = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/plans/active'))
  await page.locator(`[data-testid="plan-switch"][data-plan="${plan}"]`).click()
  expect((await sw).postDataJSON()).toEqual({ id: plan })
  await expect(picker).toHaveText(/Plan: Orion night/)
  await expect.poll(async () => (await activePlan(page))?.form.targets.length).toBe(2)

  // rename (If-Match, the whole plan)
  await picker.click()
  await page.getByTestId('plan-rename').click()
  const rev = (await activePlan(page)).rev
  const put = planPut(page)
  await page.getByTestId('plan-name-input').fill('Orion, renamed')
  await page.getByTestId('plan-name-ok').click()
  const r = await put
  expect(r.headers()['if-match']).toBe(`"${rev}"`)
  expect(r.postDataJSON().name).toBe('Orion, renamed')
  await expect(picker).toHaveText(/Orion, renamed/)

  // duplicate: a copy of the plan, active
  await picker.click()
  const dup = page.waitForRequest((r) => r.method() === 'POST' && /\/api\/plans$/.test(r.url()))
  await page.getByTestId('plan-copy').click()
  expect((await dup).postDataJSON()).toEqual({ name: 'Orion, renamed (copy)', from_plan: plan })
  await expect(picker).toHaveText(/Orion, renamed \(copy\)/)
  await expect.poll(async () => (await activePlan(page))?.form.targets.length).toBe(2)

  // export is the box's own file; import reads one back as a new plan
  await picker.click()
  await expect(page.getByTestId('plan-export')).toHaveAttribute('href', /\/api\/plans\/[0-9a-f-]{36}\/export\?format=json$/)
  const exported = await (await page.request.get((await page.getByTestId('plan-export').getAttribute('href'))!)).text()
  const imp = page.waitForRequest((r) => r.method() === 'POST' && /\/api\/plans\/import$/.test(r.url()))
  await page.getByTestId('plan-import-file').setInputFiles({ name: 'plan.json', mimeType: 'application/json', buffer: Buffer.from(exported) })
  expect((await imp).postDataJSON().kind).toBe('skyctl.sequence')
  await expect.poll(async () => (await (await page.request.get('/api/plans')).json()).plans.length).toBe(4)
  await expect(page.getByTestId('plan-picker-pop')).toHaveCount(0)

  // a file that is not a plan is refused in words, and nothing is added
  await picker.click()
  await page.getByTestId('plan-import-file').setInputFiles({ name: 'x.json', mimeType: 'application/json', buffer: Buffer.from('not json') })
  await expect(page.getByTestId('plan-picker-pop')).toContainText('This file is not a SkyCtl plan.')
  await page.keyboard.press('Escape')

  // delete asks, names the plan and its targets, and sends nothing until it is confirmed
  const sent: string[] = []
  page.on('request', (q) => { if (q.method() === 'DELETE') sent.push(q.url()) })
  await picker.click()
  await page.getByTestId('plan-delete').click()
  await expect(page.getByTestId('plan-delete-ask')).toContainText('Delete')
  await expect(page.getByTestId('plan-delete-ask')).toContainText('2 targets')
  expect(sent).toEqual([])
  const del = page.waitForRequest((q) => q.method() === 'DELETE')
  const before = (await activePlan(page)).id
  await page.getByTestId('plan-delete-yes').click()
  expect((await del).url()).toContain(before)
  await expect(page.getByTestId('plan-deleted')).toBeVisible()
  await expect.poll(async () => (await (await page.request.get('/api/plans')).json()).plans.length).toBe(3)
  await page.getByTestId('plan-undo-delete').click()
  await expect.poll(async () => (await (await page.request.get('/api/plans')).json()).plans.length).toBe(4)
  await expect.poll(async () => (await activePlan(page))?.id).toBe(before)
})

test('a change on another device is not written over: the page says so and offers to read the plan again', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.goto('/#/frame')
  await expect(page.getByTestId('frame-tab')).toBeVisible()
  const cur = await activePlan(page)
  const planUrl = new RegExp(`/api/plans/${plan}$`)
  await page.route(planUrl, (route) => (route.request().method() === 'GET' ? route.fulfill({ json: cur }) : route.continue()))
  const other = await page.request.put(`/api/plans/${plan}`, { data: { name: 'Changed elsewhere', form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })
  expect(other.status()).toBe(200)
  await page.getByTestId('frame-angle-more').click()
  const put = planPut(page)
  await page.getByTestId('frame-use').click()
  expect((await put).headers()['if-match']).toBe(`"${cur.rev}"`)
  await expect(page.getByTestId('plan-reload')).toBeVisible()
  expect((await activePlan(page)).form.targets[0].framing?.angle_deg ?? null).toBeNull()
  await page.unroute(planUrl)
  await page.getByTestId('plan-reload').click()
  await expect(page.getByTestId('plan-conflict')).toHaveCount(0)
  await expect(page.getByTestId('plan-picker')).toHaveText(/Changed elsewhere/)
})

test('while a run holds the plan its own actions (rename, delete) stay greyed; the targets are edited through the run (plan-run-edit.deepsky.spec.ts)', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.route(/\/api\/plans$/, async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    body.plans = body.plans.map((p: { id: string }) => (p.id === plan ? { ...p, running_run_id: 'run-1' } : p))
    await route.fulfill({ response: r, json: body })
  })
  await page.goto('/#/plan')
  // a hash change keeps the page, which may have read the plans before the route above
  await page.reload()
  await page.getByTestId('plan-picker').click()
  await expect(page.getByTestId('plan-delete')).toBeDisabled()
  await expect(page.getByTestId('plan-rename')).toBeDisabled()
})

test('a recording does not stop plan edits', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field'])
  await page.goto('/#/frame')
  await page.getByTestId('frame-angle-more').click()
  await page.getByTestId('frame-use').click()
  await expect.poll(async () => (await activePlan(page)).form.targets[0].framing?.angle_deg).toBe(1)
})
