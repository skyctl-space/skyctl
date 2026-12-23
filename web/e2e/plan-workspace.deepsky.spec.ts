import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { activePlan, cardFor, clearPlans, planWithTargets } from './plan-target'
import { needArtifact, serveArtifact } from './skyview'

// The Plan workspace (U2 of docs/project/deep-sky/plan-workspace.md): ds.plan_targets (the numbered list, reorder, remove, not-before times), the plan picker,
// ds.target_card, the numbered targets and the path on the map, the If-Match conflict and the greyed states. Runs on the deep-sky server against the simulators.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
/** A tab of the map panel's rail or sheet (Target, Plan, Inspector). */
const tab = async (page: Page, id: 'target' | 'plan' | 'inspector') => {
  // a sheet at its peek has no tabs: the handle lifts it
  const sheet = page.getByTestId('ds-sheet')
  if ((await sheet.count()) && (await sheet.getAttribute('data-h')) === 'peek') await page.getByTestId('ds-sheet-handle').click()
  await page.getByTestId(`ds-tab-${id}`).click(); await expect(page.getByTestId(`ds-tab-${id}`)).toHaveAttribute('aria-selected', 'true') }
const rows = (page: Page) => panel(page, 'framing').getByTestId('plan-row')
/** Rows and cards only select: a target is edited in the Inspector tab. Selects row `i` of the Plan tab and opens the Inspector on it. */
const inspect = async (page: Page, i: number) => {
  await tab(page, 'plan')
  await rows(page).nth(i).getByTestId('plan-pick').click()
  await tab(page, 'inspector')
  const insp = panel(page, 'framing').getByTestId('seq-inspector')
  await expect(insp).toBeVisible()
  return insp
}
const names = async (page: Page) => (await rows(page).getByTestId('plan-pick').allInnerTexts()).map((x) => x.replace(/^\d+\s*/, '').replace(/\s*Off$/, '').trim())
const planPut = (page: Page) => page.waitForRequest((r) => r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url()))
const NOW = Math.floor(Date.now() / 1000)
const when = (hhmm: string, t: number) => ({ t, t_utc: '', t_local: hhmm })
const issue = (target_id: string | null, key: string, params: Record<string, string>, text: string, blocking = false) => ({ blocking, target_id, key, params, text })

/** The check as the box answers it with the sky: a window for every target, and the issues the test gives. */
async function stubCheck(page: Page, issues: (targets: { id: string }[]) => { blocking: unknown[]; warnings: unknown[] } = () => ({ blocking: [], warnings: [] })) {
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(route.request().url())![1]
    const plan = await (await page.request.get(`/api/plans/${id}`)).json()
    const ts: { id: string }[] = plan.form.targets
    const found = issues(ts)
    await json(route, 200, {
      plan_id: id, rev: plan.rev, night: '2026-12-21', blocking: found.blocking, warnings: found.warnings, timeline: [], dark: null, sky_checked: true, sky_note: null,
      targets: ts.map((x, i) => ({ id: x.id, number: i + 1, status: 'imaged', reason: 'done', start: when(`2${i}:00`, NOW - 7200 + i * 3600), end: when(`2${i}:40`, NOW - 7200 + i * 3600 + 2400), frames_done: 20, frames_total: 20 })),
      totals: { targets: ts.length, frames: 20 * ts.length, exposure_s: 2400 * ts.length },
    })
  })
}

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

test('the list is the plan in order, numbered; a row only selects, the Inspector moves a target and writes the whole form with If-Match; Remove asks nothing and Undo puts it back', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
  await stubCheck(page)
  await page.goto('/#/plan')
  await expect(rows(page)).toHaveCount(3)
  expect(await names(page)).toEqual(['Alpha Field', 'Beta Field', 'Gamma Field'])
  await expect(rows(page).first().getByTestId('target-disc')).toHaveText('1')
  await expect(rows(page).nth(1).getByTestId('plan-window')).toHaveText('09:00 PM to 09:40 PM')
  const rev = (await activePlan(page)).rev

  // the row has no menu and no field: it only selects
  await expect(page.getByTestId('plan-row-menu')).toHaveCount(0)
  await expect(rows(page).first().locator('input, select')).toHaveCount(0)
  // Move up on the second target, in the Inspector: one PUT of the whole form with the revision that was read
  let insp = await inspect(page, 1)
  const put = planPut(page)
  await insp.getByTestId('plan-up').click()
  const req = await put
  expect(req.headers()['if-match']).toBe(`"${rev}"`)
  expect(req.postDataJSON().form.targets.map((x: { object: { name: string } }) => x.object.name)).toEqual(['Beta Field', 'Alpha Field', 'Gamma Field'])
  await tab(page, 'plan')
  await expect.poll(() => names(page)).toEqual(['Beta Field', 'Alpha Field', 'Gamma Field'])
  expect((await activePlan(page)).form.targets.map((x: { object: { name: string } }) => x.object.name)).toEqual(['Beta Field', 'Alpha Field', 'Gamma Field'])
  // the first target cannot go further up, the last cannot go down
  insp = await inspect(page, 0)
  await expect(insp.getByTestId('plan-up')).toBeDisabled()
  insp = await inspect(page, 2)
  await expect(insp.getByTestId('plan-down')).toBeDisabled()

  // Turn off: the row stays, struck through and marked Off
  insp = await inspect(page, 1)
  await insp.getByRole('switch', { name: 'Image this target tonight' }).click()
  await expect.poll(async () => (await activePlan(page)).form.targets[1].enabled).toBe(false)
  await tab(page, 'plan')
  await expect(rows(page).nth(1)).toHaveAttribute('data-off', '')

  // Remove: gone at once, with Undo for 10 seconds
  insp = await inspect(page, 0)
  await insp.getByTestId('plan-remove').click()
  await expect(panel(page, 'framing').getByTestId('plan-removed')).toContainText('Beta Field was removed from Orion night.')
  await panel(page, 'framing').getByTestId('plan-undo-remove').click()
  await tab(page, 'plan')
  await expect(rows(page)).toHaveCount(3)
  expect(await names(page)).toEqual(['Beta Field', 'Alpha Field', 'Gamma Field'])
  expect((await activePlan(page)).id).toBe(plan)
})

test('a start time is set in the Inspector: it is written as at_time, an empty field puts it back to at once, and a bad time is refused where it is typed; the row shows it', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.goto('/#/plan')
  await expect(rows(page).nth(1).getByTestId('plan-start-text')).toHaveText('Starts at once')
  let insp = await inspect(page, 1)
  await insp.getByTestId('ds-start-rule').selectOption('at_time')
  const field = insp.getByTestId('ds-start-time')
  // nothing is sent for a bad time
  const sent: string[] = []
  page.on('request', (r) => { if (r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url())) sent.push(r.url()) })
  await field.fill('25:99')
  await field.blur()
  await expect(insp).toContainText('A time is written HH:MM')
  expect(sent).toEqual([])
  // a good time
  const put = planPut(page)
  await field.fill('2330')
  await field.blur()
  const body = (await put).postDataJSON()
  expect(body.form.targets[1].start).toEqual({ rule: 'at_time', at_local: '23:30' })
  await expect(field).toHaveValue('23:30')
  expect((await activePlan(page)).form.targets[1].start).toEqual({ rule: 'at_time', at_local: '23:30' })
  await tab(page, 'plan')
  await expect(rows(page).nth(1).getByTestId('plan-start-text')).toHaveText('Not before 23:30')
  await expect(page.getByTestId('plan-starts-note')).toContainText('Start times need the new run (coming soon)')
  // an earlier time on the next target: the list says they go down, and Sort by start time puts them in order
  insp = await inspect(page, 0)
  await insp.getByTestId('ds-start-rule').selectOption('at_time')
  await insp.getByTestId('ds-start-time').fill('23:50'); await insp.getByTestId('ds-start-time').blur()
  await expect.poll(async () => (await activePlan(page)).form.targets[0].start?.at_local).toBe('23:50')
  await tab(page, 'plan')
  await expect(page.getByTestId('plan-order-note')).toBeVisible()
  insp = await inspect(page, 0)
  await insp.getByTestId('plan-sort').click()
  await tab(page, 'plan')
  await expect.poll(() => names(page)).toEqual(['Beta Field', 'Alpha Field'])
  await expect(page.getByTestId('plan-order-note')).toHaveCount(0)
  // an empty field: at once again
  insp = await inspect(page, 1)
  await insp.getByTestId('ds-start-time').fill(''); await insp.getByTestId('ds-start-time').blur()
  await expect.poll(async () => (await activePlan(page)).form.targets[1].start).toEqual({ rule: 'asap', at_local: null })
})

test('a change on another device is not written over: the page says so and offers to read the plan again', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.goto('/#/plan')
  await expect(rows(page)).toHaveCount(2)
  const insp = await inspect(page, 0)
  // the other device renames the plan and drops Beta; this page has not heard of it yet (it would read the plan again by itself a moment later: the test holds that back)
  const cur = await activePlan(page)
  const planUrl = new RegExp(`/api/plans/${plan}$`)
  await page.route(planUrl, (route) => (route.request().method() === 'GET' ? route.fulfill({ json: cur }) : route.continue()))
  const other = await page.request.put(`/api/plans/${plan}`, { data: { name: 'Changed elsewhere', form: { ...cur.form, targets: cur.form.targets.slice(0, 1) } }, headers: { 'If-Match': `"${cur.rev}"` } })
  expect(other.status()).toBe(200)
  const put = planPut(page)
  await insp.getByTestId('plan-down').click()
  expect((await put).headers()['if-match']).toBe(`"${cur.rev}"`)
  await expect(panel(page, 'framing').getByTestId('plan-conflict')).toContainText('changed on another device')
  // nothing of ours was kept, and the rows are greyed until it is read again
  expect((await activePlan(page)).name).toBe('Changed elsewhere')
  await expect(insp.getByTestId('plan-down')).toBeDisabled()
  await page.unroute(planUrl)
  await page.getByTestId('plan-reload').click()
  await tab(page, 'plan')
  await expect(page.getByTestId('plan-conflict')).toHaveCount(0)
  await expect(rows(page)).toHaveCount(1)
  await expect(page.getByTestId('plan-name')).toHaveText('Plan: Changed elsewhere')
  await expect((await inspect(page, 0)).getByTestId('plan-down')).toBeDisabled()  // the only target: nothing below it
  await expect(page.getByTestId('plan-card-note')).toBeEnabled()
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
  await expect(page.getByTestId('plan-empty')).toBeVisible()

  // switch back
  await picker.click()
  await expect(page.getByTestId('plan-switch')).toHaveCount(2)
  const sw = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/plans/active'))
  await page.locator(`[data-testid="plan-switch"][data-plan="${plan}"]`).click()
  expect((await sw).postDataJSON()).toEqual({ id: plan })
  await expect(picker).toHaveText(/Plan: Orion night/)
  await expect(rows(page)).toHaveCount(2)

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
  await expect(rows(page)).toHaveCount(2)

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

test('the target card shows the plan\'s place, the altitude curve and the check\'s words and edits nothing; the note and the angle are the Inspector\'s, with If-Match', async ({ page }) => {
  const { ids } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await cardFor(page, ids[1], 'Beta Field')
  await stubCheck(page, (ts) => ({
    blocking: [],
    warnings: ts.length < 2 ? [] : [issue(ts[1].id, 'plan.check.short_window.dawn', { target: 'Beta Field', minutes: '40', frames: '12', total: '20' }, 'Beta Field gets 40 minutes before dawn: 12 of 20 frames.')],
  }))
  await page.goto('/#/plan')
  await tab(page, 'target')
  await expect(panel(page, 'framing').getByTestId('plan-card-empty')).toBeVisible()
  await tab(page, 'plan')
  await rows(page).nth(1).getByTestId('plan-pick').click()
  await tab(page, 'target')
  const card = panel(page, 'framing')
  await expect(card.getByTestId('plan-card')).toHaveAttribute('data-in-plan', '')
  await expect(card.getByTestId('plan-card-position')).toHaveText('Target 2 of 2 in Orion night')
  await expect(card.getByTestId('plan-curve')).toBeVisible()
  await expect(card.getByTestId('plan-curve-band')).toBeVisible()
  await expect(card.getByTestId('plan-curve-now')).toBeAttached()
  await expect(card.getByTestId('plan-card-window')).toHaveText('09:00 PM to 09:40 PM')
  // the check's own message, from its key and parameters, in the card and as a count in the list
  await expect(card.getByTestId('plan-card-issues')).toContainText('Beta Field gets 40 minutes before dawn: 12 of 20 frames.')
  await tab(page, 'plan')
  await expect(rows(page).nth(1).getByTestId('plan-issue-count')).toHaveText('1 warning')
  await expect(rows(page).first().getByTestId('plan-issue-count')).toHaveCount(0)

  // the card has no field: its Edit button opens the Inspector, where the note and the sky angle are one PUT each, with the revision read
  await tab(page, 'target')
  await expect(card.getByTestId('plan-card-note')).toHaveCount(0)
  await expect(card.getByTestId('plan-card-remove')).toHaveCount(0)
  await card.getByTestId('plan-card-edit').click()
  await expect(page.getByTestId('ds-tab-inspector')).toHaveAttribute('aria-selected', 'true')
  const rev = (await activePlan(page)).rev
  let put = planPut(page)
  await card.getByTestId('plan-card-note').fill('Needs the roof clear')
  await card.getByTestId('plan-card-note').blur()
  let req = await put
  expect(req.headers()['if-match']).toBe(`"${rev}"`)
  expect(req.postDataJSON().form.targets[1].note).toBe('Needs the roof clear')
  put = planPut(page)
  await card.getByTestId('plan-angle-more').click()
  req = await put
  expect(req.postDataJSON().form.targets[1].framing.angle_deg).toBe(1)
  await expect(card.getByTestId('plan-card-angle')).toHaveValue('1')
  put = planPut(page)
  await card.getByTestId('plan-card-angle').fill('92.5')
  await card.getByTestId('plan-card-angle').blur()
  expect((await put).postDataJSON().form.targets[1].framing.angle_deg).toBe(92.5)

  // Edit in Sequence makes it the selected target of the Night
  await tab(page, 'target')
  await card.getByTestId('plan-edit-seq').click()
  await expect(page.getByTestId('night-target').filter({ hasText: 'Beta Field' })).toHaveAttribute('data-selected', '')
  await page.getByTestId('ds-nav-plan').click()
  await tab(page, 'target')
  await expect(card.getByTestId('plan-card-position')).toHaveText('Target 2 of 2 in Orion night')
  // Remove from plan, in the Inspector
  await card.getByTestId('plan-card-edit').click()
  await card.getByTestId('plan-remove').click()
  // nothing is selected now: the sheet goes back to its peek, whose line is the Plan tab's first line (the plan's name)
  // (with the column hidden by the width rule the rail docks and shows the Target tab's empty line instead of a sheet)
  if ((await page.getByTestId('ds-panelbox').getAttribute('data-rail')) === 'sheet') await expect(page.getByTestId('ds-sheet-handle')).toContainText('Orion night')
  else { await tab(page, 'target'); await expect(page.getByTestId('plan-card-empty')).toBeVisible() }
  await tab(page, 'plan')
  await expect(rows(page)).toHaveCount(1)
  await expect.poll(async () => (await activePlan(page)).form.targets.length).toBe(1)
})

test('the check\'s message is shown in the page\'s language from its key', async ({ page }) => {
  const { ids } = await planWithTargets(page, ['Alpha Field'])
  await cardFor(page, ids[0], 'Alpha Field')
  await stubCheck(page, (ts) => ({
    blocking: ts.length < 1 ? [] : [issue(ts[0].id, 'plan.check.never_up', { target: 'Alpha Field', alt: '30', date: '2026-12-21' }, 'Alpha Field never rises above 30 degrees in the night of 2026-12-21.', true)],
    warnings: [],
  }))
  await page.evaluate(() => localStorage.setItem('rf-lang', 'fr'))
  await page.goto('/#/plan')
  await page.reload()
  await rows(page).first().getByTestId('plan-pick').click()
  await tab(page, 'target')
  const text = await panel(page, 'framing').getByTestId('plan-card-issues').innerText()
  expect(text).not.toContain('never rises')
  expect(text).toContain('Alpha Field')
  await page.evaluate(() => localStorage.removeItem('rf-lang'))
})

test('an object that is not in the plan gets Use as target and Add to plan on the card, and adding it numbers it last', async ({ page }) => {
  const { ids } = await planWithTargets(page, ['Alpha Field'])
  const extra = await (async () => {
    const rev = (await (await page.request.get('/api/sky/user-objects')).json()).rev
    const r = await page.request.post('/api/sky/user-objects', { data: { name: 'Delta Field', ra_deg: 200, dec_deg: 10, epoch: 'j2000', kind: 'galaxy' }, headers: { 'If-Match': `"${rev}"` } })
    return (await r.json()).object.id as string
  })()
  void ids
  await cardFor(page, extra, 'Delta Field')
  await page.goto('/#/plan')
  await page.evaluate((id) => { location.hash = `#sky/${encodeURIComponent(id)}` }, extra)
  await expect(page.getByTestId('plan-add-to-plan')).toBeVisible()
  await page.getByTestId('plan-add-to-plan').click()
  await expect(page.getByTestId('plan-ack')).toContainText('Delta Field was added to Orion night')
  await page.goto('/#/plan')
  await tab(page, 'plan')
  await expect.poll(() => names(page)).toEqual(['Alpha Field', 'Delta Field'])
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
  await expect(rows(page)).toHaveCount(2)
  await page.getByTestId('plan-picker').click()
  await expect(page.getByTestId('plan-delete')).toBeDisabled()
  await expect(page.getByTestId('plan-rename')).toBeDisabled()
})

test('a recording does not stop plan edits; the check says its sky part waits', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field'])
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    await route.fulfill({ response: r, json: { ...body, sky_checked: false, sky_note: { key: 'plan.check.sky_waits_for_recording', params: {}, text: 'The times and the sky checks are worked out again when the recording ends.' } } })
  })
  await page.goto('/#/plan')
  await expect(page.getByTestId('plan-sky-note')).toContainText('worked out again when the recording ends')
  await expect((await inspect(page, 0)).getByTestId('plan-card-note')).toBeEnabled()
})

test('a phone reads the plan: the list is in More, with its reason, and nothing can be changed', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'a phone only')
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' }).first().click()
  await expect(rows(page)).toHaveCount(2)
  await expect(page.getByTestId('plan-phone-note')).toContainText('Plans are edited on a tablet or a computer.')
  await expect(page.getByTestId('plan-list-why')).toContainText('A phone only reads the plan.')
  await expect(page.getByTestId('plan-row-menu')).toHaveCount(0)
  await expect(rows(page).first().locator('input, select')).toHaveCount(0)
  // the Inspector tab is there, and everything in it is greyed with the reason
  await tab(page, 'plan')
  await rows(page).first().getByTestId('plan-pick').click()
  await tab(page, 'inspector')
  await expect(page.getByTestId('seq-inspector').getByTestId('plan-remove')).toBeDisabled()
  await expect(page.getByTestId('insp-lock')).toContainText('A phone only reads the plan.')
  await expect(page.getByTestId('plan-add-search')).toHaveCount(0)
})

test.describe('with the sky drawn', () => {
  test.setTimeout(120_000)
  test.beforeEach(async ({ page }, info) => { test.skip(info.project.name.includes('phone'), 'a phone shows the map under More'); needArtifact(); await serveArtifact(page) })

  test('the plan\'s targets are drawn on the map in plan order, and the order follows a move; a tap on a plan target selects its row and the card', async ({ page }) => {
    const { ids } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
    await cardFor(page, ids[1], 'Beta Field')
    await page.goto('/#/plan')
    const map = panel(page, 'framing').getByTestId('sky-map')
    await expect(map).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await expect(map).toHaveAttribute('data-list', ids.join(' '))
    await expect(panel(page, 'framing').getByTestId('ds-map-plan')).toHaveAttribute('data-view', 'plan')
    // Move the third target to the top: the map is told the new order
    await (await inspect(page, 2)).getByTestId('plan-up').click()
    await (await inspect(page, 1)).getByTestId('plan-up').click()
    await tab(page, 'plan')
    await expect(map).toHaveAttribute('data-list', [ids[2], ids[0], ids[1]].join(' '))
    // a tap on a plan target (the map's own suggestion) selects its row and opens the card
    await page.locator('sky-view').evaluate((e, host_id) => e.dispatchEvent(new CustomEvent('sky-tap', { detail: { host_id } })), ids[1])
    // the tap opens the Target tab; the row is selected too, and shows on the Plan tab
    await expect(panel(page, 'framing').getByTestId('plan-card-position')).toHaveText('Target 3 of 3 in Orion night')
    await tab(page, 'plan')
    await expect(rows(page).nth(2)).toHaveAttribute('aria-current', 'true')
    // nothing was sent to the mount
  })
})
