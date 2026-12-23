import { expect, Page, Route, test } from '@playwright/test'
import { openTab } from './map-tab'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, cardFor, clearPlans, makeObject, planWithTargets } from './plan-target'

// U7 of docs/project/deep-sky/plan-workspace.md: while a run holds the plan, Plan's list and the target card edit THROUGH THE RUN (`POST /api/run/{id}/edit` with
// `base_revision`, never the plan's PUT), the newest edit has a visible Undo (`POST /api/run/{id}/undo`), the target in hand and the ones before it are locked with the
// box's reason, a stale revision offers the reload, and a phone only reads. The box's run is stubbed (a real run needs a night): the status says which target is in hand, the
// plan list says a run holds the plan, and the two run routes are answered by the test, which applies the change to the real plan so the page sees what the box would have.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const rows = (page: Page) => panel(page, 'framing').getByTestId('plan-row')
const NOW = 1_800_000_000
/** Rows only select; the Inspector tab edits. Selects row `i` of the Plan tab and opens the Inspector on it. */
async function inspect(page: Page, i: number) {
  await openTab(page, 'plan')
  await rows(page).nth(i).getByTestId('plan-pick').click()
  await openTab(page, 'inspector')
  const insp = panel(page, 'framing').getByTestId('seq-inspector')
  await expect(insp).toBeVisible()
  return insp
}
const planTab = (page: Page) => openTab(page, 'plan')
/** Sets the target's not-before time in the Inspector (the rule At a time, then the time). */
async function setStart(insp: ReturnType<Page['getByTestId']>, hhmm: string) {
  const rule = insp.getByTestId('ds-start-rule')
  if ((await rule.inputValue()) !== 'at_time') await rule.selectOption('at_time')
  await insp.getByTestId('ds-start-time').fill(hhmm)
  await insp.getByTestId('ds-start-time').press('Enter')
}

interface Overlay { plan_run?: unknown; run_recovery?: unknown; run_carried_on?: unknown }
const overlay: Overlay = {}
async function patchStatus(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try { const s = JSON.parse(String(m)); for (const k of Object.keys(overlay)) s[k] = (overlay as Record<string, unknown>)[k]; ws.send(JSON.stringify(s)) } catch { ws.send(m) }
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
  // the page above loaded the solar screen and switches by itself some time later: each test loads its own, with its routes already in place
  await page.goto('about:blank')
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
  }
  await expect(a.getByTestId('plan-row-why')).toContainText('Alpha Field')
  await expect(c).not.toHaveAttribute('data-locked', '')
  // the locked targets cannot be edited in the Inspector, with the reason under it; the future one can
  for (const i of [0, 1]) {
    const insp = await inspect(page, i)
    await expect(insp.getByTestId('plan-remove')).toBeDisabled()
    await expect(insp.getByTestId('insp-lock')).toContainText('is running or was begun')
  }
  let insp = await inspect(page, 2)
  // the future target cannot go above the protected ones
  await expect(insp.getByTestId('plan-up')).toBeDisabled()
  await expect(insp.getByTestId('plan-remove')).toBeEnabled()
  const rev = (await activePlan(page)).rev
  await setStart(insp, '23:30')
  await expect.poll(() => calls.edits.length).toBe(1)
  expect(calls.edits[0].base_revision).toBe(rev)
  expect(calls.edits[0].ops).toHaveLength(1)
  expect(calls.edits[0].ops[0].op).toBe('set')
  expect(calls.edits[0].ops[0].path).toBe('targets')
  expect(calls.edits[0].ops[0].value.map((x) => x.id)).toEqual(ids)
  expect(calls.edits[0].ops[0].value[2].start).toEqual({ rule: 'at_time', at_local: '23:30' })
  // the page read the plan the run wrote, and says there is a change to take back
  await expect(insp.getByTestId('ds-start-time')).toHaveValue('23:30')
  expect(calls.puts).toBe(0) // the page never sends the plan's PUT (the test's own writes are not the page's)
  await expect(insp.getByTestId('insp-run-edited')).toContainText('The run has your change.')
  await insp.getByTestId('insp-run-undo').click()
  await expect.poll(() => calls.undos.length).toBe(1)
  expect(calls.undos[0].revision).toBe(rev + 1)
  await expect(insp.getByTestId('insp-run-edited')).toHaveCount(0)
  await planTab(page)
  await expect(rows(page).nth(2).getByTestId('plan-start-text')).toHaveText('Starts at once')
})

test('removing a future target is an edit of the run, and Undo is the run\'s Undo', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan, ids } = await setup(page)
  const calls = await liveRun(page, plan)
  await page.goto('/')
  await page.goto('/#/plan')
  await expect(rows(page)).toHaveCount(3)
  const insp = await inspect(page, 2)
  await insp.getByTestId('plan-remove').click()
  await expect.poll(() => calls.edits.length).toBe(1)
  expect(calls.edits[0].ops[0].value.map((x) => x.id)).toEqual([ids[0], ids[1]])
  await planTab(page)
  await expect(rows(page)).toHaveCount(2)
  await panel(page, 'framing').getByTestId('plan-run-undo').click()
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
  // the stubbed box is still writing the plan when the call is recorded: the test ends only after its answer
  const answered = page.waitForResponse(/\/api\/run\/run-1\/edit$/)
  await page.getByTestId('plan-add-to-plan').click()
  await answered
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
  const insp = await inspect(page, 2)
  await expect(insp.getByTestId('plan-remove')).toBeEnabled()
  await setStart(insp, '23:30')
  // the box has frames of it: the row is locked with the box's reason
  await planTab(page)
  await expect(c).toHaveAttribute('data-locked', '')
  await expect(c.getByTestId('plan-row-why')).toContainText('Gamma Field is running or was begun')
  await expect((await inspect(page, 2)).getByTestId('plan-remove')).toBeDisabled()
})

test('a stale revision stops the edit and offers to read the plan again', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan } = await setup(page)
  await liveRun(page, plan, { editAnswer: () => ({ status: 409, body: { error: 'the plan was changed since you opened it: read it again', revision: 99 } }) })
  await page.goto('/')
  await page.goto('/#/plan')
  const insp = await inspect(page, 2)
  await setStart(insp, '23:30')
  const conflict = panel(page, 'framing').getByTestId('plan-conflict')
  await expect(conflict).toContainText('changed on another device')
  await expect(insp.getByTestId('plan-remove')).toBeDisabled()
  await conflict.getByTestId('plan-reload').click()
  await expect(conflict).toHaveCount(0)
  await expect((await inspect(page, 2)).getByTestId('plan-remove')).toBeEnabled()
})

test('a phone only reads a live run\'s plan: nothing to edit, no Undo, and the reason', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'a phone only')
  const { plan } = await setup(page)
  const calls = await liveRun(page, plan)
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' }).first().click()
  await expect(rows(page)).toHaveCount(3)
  await expect(rows(page).nth(2).locator('input, select')).toHaveCount(0)
  await expect(page.getByTestId('plan-list-why')).toContainText('A phone only reads the plan.')
  await expect(page.getByTestId('plan-run-undo')).toHaveCount(0)
  expect(calls.edits).toHaveLength(0)
})

test('the locks and Undo come from the box\'s status and survive a reload; the edit\'s base revision is the status\'s', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan, ids } = await setup(page)
  // the box says: the first two are locked, the newest edit is revision 4243 (made before this page was opened), the plan is at revision 4243
  overlay.plan_run = { ...(overlay.plan_run as object), revision: 4243, locked_targets: [ids[0], ids[1]], undo_revision: 4243 }
  const calls = await liveRun(page, plan)
  await page.goto('/')
  await page.goto('/#/plan')
  await expect(rows(page)).toHaveCount(3)
  await expect(rows(page).nth(0)).toHaveAttribute('data-locked', '')
  await expect(rows(page).nth(1)).toHaveAttribute('data-locked', '')
  await expect(rows(page).nth(2)).not.toHaveAttribute('data-locked', '')
  await expect(page.getByTestId('plan-run-undo')).toBeVisible()
  await page.reload()
  await expect(rows(page)).toHaveCount(3)
  await expect(page.getByTestId('plan-run-undo')).toBeVisible()
  // an edit names the status's revision, not the page's copy of the plan
  await setStart(await inspect(page, 2), '23:30')
  await expect.poll(() => calls.edits.length).toBe(1)
  expect(calls.edits[0].base_revision).toBe(4243)
  // Undo answers to the status's undo revision
  await page.getByTestId('ds-tab-inspector').click()
  await page.getByTestId('insp-run-undo').click()
  await expect.poll(() => calls.undos.length).toBe(1)
  expect(calls.undos[0].revision).toBe(4243)
  // the stubbed box has put the plan back before the test ends
  await expect.poll(async () => (await activePlan(page)).form.targets[2].start?.rule ?? 'asap').toBe('asap')
})

test('a run that waits for Resume is said in the Plan tab, and the run bar has Resume: it asks first and lists what will move; the carried-on line shows until another run starts', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  const { plan } = await setup(page)
  overlay.plan_run = { ...(overlay.plan_run as object), state: 'waiting', waiting_for: 'resume', message: 'Waiting for you to resume', message_key: 'run.waiting_resume', message_params: {} }
  overlay.run_recovery = { run_id: 'run-1', phase: 'waiting_for_resume', cause: 'power_cut', cause_key: 'run.recovery.cause.power_cut', gap_s: 120, headline: 'Waiting for you: the mount must move.', headline_key: 'run.recovery.waiting', headline_params: {}, checks: [], will_move: ['mount_must_move'], will_move_keys: ['run.recovery.word.mount_must_move'], waiting_for: [], waiting_for_keys: [] }
  overlay.run_carried_on = { run_id: 'run-0', cause: 'service_restart', cause_key: 'run.recovery.cause.service_restart', gap_s: 30, at_unix: NOW, message: 'The box restarted (restart of SkyCtl) and the run carried on by itself: nothing had to move.', message_key: 'run.carried_on', message_params: { cause: 'restart of SkyCtl' } }
  await patchStatus(page)
  const bodies: unknown[] = []
  await page.route(/\/api\/run\/run-1\/resume$/, (route) => {
    const body = route.request().postDataJSON() ?? {}
    bodies.push(body)
    return body.confirm === true ? json(route, 200, { ok: true }) : json(route, 409, { error: 'Something must move', key: 'error.run.confirm', will_move: ['mount_must_move'] })
  })
  await liveRun(page, plan)
  await page.goto('/')
  await page.goto('/#/plan')
  await expect(page.getByTestId('plan-carried-on')).toContainText('carried on by itself')
  await expect(page.getByTestId('run-recovery-headline')).toContainText('the mount must move')
  await page.getByTestId('run-recovery-resume').click()
  await expect(page.getByTestId('run-recovery-will-move')).toContainText('mount')
  expect(bodies).toEqual([{}])
  await page.getByTestId('run-recovery-confirm').click()
  await expect.poll(() => bodies.length).toBe(2)
  expect(bodies[1]).toEqual({ confirm: true })
})
