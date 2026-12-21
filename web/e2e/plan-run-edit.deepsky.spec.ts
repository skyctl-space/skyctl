import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, cardFor, clearPlans, makeObject, planWithTargets } from './plan-target'

// U7 of docs/project/deep-sky/plan-workspace.md: while a run holds the plan, Plan's list and the target card edit THROUGH THE RUN (`POST /api/run/{id}/edit` with
// `base_revision`, never the plan's PUT), the newest edit has a visible Undo (`POST /api/run/{id}/undo`), the target in hand and the ones before it are locked with the
// box's reason, a stale revision offers the reload, and a phone only reads. The box's run is stubbed (a real run needs a night): the status says which target is in hand, the
// plan list says a run holds the plan, and the two run routes are answered by the test, which applies the change to the real plan so the page sees what the box would have.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const rows = (page: Page) => panel(page, 'plan_targets').getByTestId('plan-row')
const NOW = 1_800_000_000

interface Overlay { plan_run?: unknown }
const overlay: Overlay = {}
async function patchStatus(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try { const s = JSON.parse(String(m)); if ('plan_run' in overlay) s.plan_run = overlay.plan_run; ws.send(JSON.stringify(s)) } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}
const runOf = (planId: string, inHand: string) => ({
  run_id: 'run-1', plan_id: planId, plan_name: 'Orion night', state: 'imaging', target_index: 2, targets_total: 3, target_id: inHand, target_name: 'Beta Field',
  message: 'Taking the frames of Beta Field', message_key: 'run.imaging', message_params: { target: 'Beta Field' }, started_unix: NOW - 600, ended_unix: null,
})

async function put(page: Page, plan: string, cur: { name: string; form: unknown; rev: number }) {
  for (let i = 0; i < 4; i++) {
    const r = await page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })
    if (r.status() !== 429) { expect(r.status()).toBe(200); return }
    await new Promise((ok) => setTimeout(ok, 1100))
  }
  throw new Error('the box kept saying 429')
}

interface Calls { edits: { base_revision: number; ops: { op: string; path: string; value: { id: string; start?: { rule: string; at_local: string | null } }[] }[] }[]; undos: { revision: number }[]; puts: number }
/** The run, as far as the page can tell: the two routes (the test applies the change to the real plan) and the plan list that says a run holds it. */
async function liveRun(page: Page, plan: string, opts: { editAnswer?: (n: number) => { status: number; body: unknown } | null } = {}): Promise<Calls> {
  const calls: Calls = { edits: [], undos: [], puts: 0 }
  let before: { name: string; form: unknown; rev: number } | null = null
  page.on('request', (r) => { if (r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url())) calls.puts++ })
  await page.route(/\/api\/plans$/, async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    body.plans = body.plans.map((p: { id: string }) => (p.id === plan ? { ...p, running_run_id: 'run-1' } : p))
    await route.fulfill({ response: r, json: body })
  })
  await page.route(/\/api\/run\/run-1\/edit$/, async (route) => {
    const body = route.request().postDataJSON()
    calls.edits.push(body)
    const no = opts.editAnswer?.(calls.edits.length)
    if (no) return json(route, no.status, no.body)
    const cur = await activePlan(page)
    before = { name: cur.name, form: structuredClone(cur.form), rev: cur.rev }
    cur.form.targets = body.ops[0].value
    await put(page, plan, cur)
    json(route, 200, { revision: cur.rev + 1, undo: { revision: cur.rev + 1 } })
  })
  await page.route(/\/api\/run\/run-1\/undo$/, async (route) => {
    calls.undos.push(route.request().postDataJSON())
    const cur = await activePlan(page)
    if (before) await put(page, plan, { ...cur, form: before.form })
    json(route, 200, { revision: cur.rev + 1, undone: cur.rev })
  })
  return calls
}

test.beforeEach(async ({ page }) => {
  for (const k of Object.keys(overlay)) delete (overlay as Record<string, unknown>)[k]
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await stopCapture(page)
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

/** Three targets with frames, the second in hand. */
async function setup(page: Page) {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
  const cur = await activePlan(page)
  for (const x of cur.form.targets) x.blocks = [{ enabled: true, filter: null, exposure_s: 120, count: 20, gain: null }]
  await put(page, plan, cur)
  const ids = (await activePlan(page)).form.targets.map((x: { id: string }) => x.id) as string[]
  overlay.plan_run = runOf(plan, ids[1])
  await patchStatus(page)
  return { plan, ids }
}

test('an edit of a future target goes through the run with the revision, never the plan\'s PUT; the one in hand and the one before it are locked with the reason; Undo takes back the newest edit', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan, ids } = await setup(page)
  const calls = await liveRun(page, plan)
  await page.goto('/')
  await page.goto('/#/plan')
  await expect(rows(page)).toHaveCount(3)
  const [a, b, c] = [rows(page).nth(0), rows(page).nth(1), rows(page).nth(2)]
  await expect(b.getByTestId('plan-imaging')).toHaveText('Imaging')
  await expect(a.getByTestId('plan-imaging')).toHaveCount(0)
  for (const x of [a, b]) {
    await expect(x).toHaveAttribute('data-locked', '')
    await expect(x.getByTestId('plan-row-why')).toContainText('is running or was begun: it cannot be changed, moved or removed')
    await expect(x.getByTestId('plan-start')).toBeDisabled()
  }
  await expect(a.getByTestId('plan-row-why')).toContainText('Alpha Field')
  await expect(c).not.toHaveAttribute('data-locked', '')
  await expect(c.getByTestId('plan-start')).toBeEnabled()
  // the future target cannot go above the protected ones
  await c.getByTestId('plan-row-menu').click()
  await expect(page.getByTestId('plan-up')).toBeDisabled()
  await expect(page.getByTestId('plan-remove')).toBeEnabled()
  await page.keyboard.press('Escape')
  const rev = (await activePlan(page)).rev
  await c.getByTestId('plan-start').fill('23:30')
  await c.getByTestId('plan-start').press('Enter')
  await expect.poll(() => calls.edits.length).toBe(1)
  expect(calls.edits[0].base_revision).toBe(rev)
  expect(calls.edits[0].ops).toHaveLength(1)
  expect(calls.edits[0].ops[0].op).toBe('set')
  expect(calls.edits[0].ops[0].path).toBe('targets')
  expect(calls.edits[0].ops[0].value.map((x) => x.id)).toEqual(ids)
  expect(calls.edits[0].ops[0].value[2].start).toEqual({ rule: 'at_time', at_local: '23:30' })
  // the page read the plan the run wrote, and says there is a change to take back
  await expect(c.getByTestId('plan-start')).toHaveValue('23:30')
  expect(calls.puts).toBe(0) // the page never sends the plan's PUT (the test's own writes are not the page's)
  const undo = panel(page, 'plan_targets').getByTestId('plan-run-undo')
  await expect(panel(page, 'plan_targets').getByTestId('plan-run-edited')).toContainText('The run has your change.')
  await undo.click()
  await expect.poll(() => calls.undos.length).toBe(1)
  expect(calls.undos[0].revision).toBe(rev + 1)
  await expect(panel(page, 'plan_targets').getByTestId('plan-run-edited')).toHaveCount(0)
  await expect(c.getByTestId('plan-start')).toHaveValue('')
})

test('removing a future target is an edit of the run, and Undo is the run\'s Undo', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan, ids } = await setup(page)
  const calls = await liveRun(page, plan)
  await page.goto('/')
  await page.goto('/#/plan')
  await expect(rows(page)).toHaveCount(3)
  await rows(page).nth(2).getByTestId('plan-row-menu').click()
  await page.getByTestId('plan-remove').click()
  await expect.poll(() => calls.edits.length).toBe(1)
  expect(calls.edits[0].ops[0].value.map((x) => x.id)).toEqual([ids[0], ids[1]])
  await expect(rows(page)).toHaveCount(2)
  await panel(page, 'plan_targets').getByTestId('plan-run-undo').click()
  await expect(rows(page)).toHaveCount(3)
  expect(calls.undos).toHaveLength(1)
})

test('a target card adds a target through the run (Add to plan)', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan, ids } = await setup(page)
  const calls = await liveRun(page, plan)
  const extra = await makeObject(page, 'Delta Field', 200, 10)
  await cardFor(page, extra, 'Delta Field')
  await page.goto('/#/plan')
  await page.evaluate((id) => { location.hash = `#sky/${encodeURIComponent(id)}` }, extra)
  await expect(page.getByTestId('plan-add-to-plan')).toBeVisible()
  await page.getByTestId('plan-add-to-plan').click()
  await expect.poll(() => calls.edits.length).toBe(1)
  const v = calls.edits[0].ops[0].value
  expect(v.slice(0, 3).map((x) => x.id)).toEqual(ids)
  expect(v).toHaveLength(4)
  expect(calls.puts).toBe(0)
})

test('a refusal of the box (the target has frames) locks the row with the box\'s words', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan } = await setup(page)
  await liveRun(page, plan, { editAnswer: () => ({ status: 409, body: { error: 'Gamma Field is running or was begun: it cannot be changed, moved or removed', key: 'error.run.edit_running_step', params: { target: 'Gamma Field' } } }) })
  await page.goto('/')
  await page.goto('/#/plan')
  const c = rows(page).nth(2)
  await expect(c.getByTestId('plan-start')).toBeEnabled()
  await c.getByTestId('plan-start').fill('23:30')
  await c.getByTestId('plan-start').press('Enter')
  // the box has frames of it: the row is locked with the box's reason
  await expect(c).toHaveAttribute('data-locked', '')
  await expect(c.getByTestId('plan-row-why')).toContainText('Gamma Field is running or was begun')
  await expect(c.getByTestId('plan-start')).toBeDisabled()
})

test('a stale revision stops the edit and offers to read the plan again', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan } = await setup(page)
  await liveRun(page, plan, { editAnswer: () => ({ status: 409, body: { error: 'the plan was changed since you opened it: read it again', revision: 99 } }) })
  await page.goto('/')
  await page.goto('/#/plan')
  const c = rows(page).nth(2)
  await c.getByTestId('plan-start').fill('23:30')
  await c.getByTestId('plan-start').press('Enter')
  const conflict = panel(page, 'plan_targets').getByTestId('plan-conflict')
  await expect(conflict).toContainText('changed on another device')
  await expect(c.getByTestId('plan-start')).toBeDisabled()
  await conflict.getByTestId('plan-reload').click()
  await expect(conflict).toHaveCount(0)
  await expect(c.getByTestId('plan-start')).toBeEnabled()
})

test('a phone only reads a live run\'s plan: nothing to edit, no Undo, and the reason', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'a phone only')
  const { plan } = await setup(page)
  const calls = await liveRun(page, plan)
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByTestId('phone-more').getByRole('button', { name: 'Plan', exact: true }).click()
  await expect(rows(page)).toHaveCount(3)
  await expect(rows(page).nth(2).getByTestId('plan-start')).toBeDisabled()
  await expect(page.getByTestId('plan-list-why')).toContainText('A phone only reads the plan.')
  await expect(page.getByTestId('plan-run-undo')).toHaveCount(0)
  expect(calls.edits).toHaveLength(0)
})
