import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// The Inspector (ds.inspector, docs/project/deep-sky/sequencer.md): the selected step of the tree, its settings (the plan's own fields: a change is one PUT of the plan, or
// one edit of the run while it holds the plan), the on-error policy (not in the plan yet) and the why from the dry run. The run is stubbed the way plan-run-edit does it.
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const NOW = 1_800_000_000
const overlay: { plan_run?: unknown } = {}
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

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'there is no Sequence on a phone')
  for (const k of Object.keys(overlay)) delete (overlay as Record<string, unknown>)[k]
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/filter-wheel/close') // the preset test connects a wheel; the next run of it starts with none
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await stopCapture(page)
  await clearPlans(page)
  await page.evaluate(() => new Promise<void>((ok) => { const r = indexedDB.open('skyctl'); r.onsuccess = () => { const tx = r.result.transaction('device', 'readwrite'); tx.objectStore('device').delete('layouts'); tx.oncomplete = () => { r.result.close(); ok() } } }))
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

async function setup(page: Page) {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
  const cur = await activePlan(page)
  cur.form.end = { ...cur.form.end, then: 'park' }
  cur.form.start = { ...cur.form.start, cool: { target_c: -10 } }
  cur.form.targets.forEach((x: { blocks: unknown; dither?: unknown }, i: number) => {
    x.blocks = [{ enabled: true, filter: 'L', exposure_s: 120, count: 20, gain: null }]
    if (i === 0) x.dither = { every_frames: 3, arcsec: 5, settle_s: 5 }
  })
  await put(page, plan, cur)
  const ids = (await activePlan(page)).form.targets.map((x: { id: string }) => x.id) as string[]
  return { plan, ids }
}
const tree = (page: Page) => panel(page, 'sequence_tree')
const openTree = async (page: Page) => {
  await page.goto('/#/sequence')
  await page.getByTestId('night-mode-steps').click()
  await expect(tree(page)).toBeVisible()
}
/** Chooses a node of the tree by its kind (the n-th of that kind), then shows the Inspector. */
async function choose(page: Page, kind: string, n = 0) {
  await page.getByTestId('night-mode-steps').click()
  await tree(page).locator(`[data-kind="${kind}"]`).nth(n).getByTestId('seq-pick').first().click()
  await expect(panel(page, 'inspector').getByTestId('seq-inspector')).toHaveAttribute('data-kind', kind)
}
const insp = (page: Page) => panel(page, 'inspector')
/** Opens the one Advanced fold (it is closed at first; a fold that is open stays so). */
async function advanced(page: Page) {
  const d = insp(page).getByTestId('insp-advanced')
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
  return d
}

test('with no step chosen the Inspector says to choose one; a step with no settings of its own says so', async ({ page }) => {
  await setup(page)
  await openTree(page)
  await expect(insp(page).getByTestId('insp-choose')).toContainText('Choose a target or a step in the Night')
  await choose(page, 'unpark')
  await expect(insp(page).getByTestId('insp-no-settings')).toBeVisible()
})

test('an exposure step changes its seconds, frames and gain in the plan, and the tree reads them back', async ({ page }) => {
  const { plan } = await setup(page)
  await openTree(page)
  await choose(page, 'expose')
  const writes: string[] = []
  page.on('request', (r) => { if (r.method() === 'PUT' && r.url().includes(`/api/plans/${plan}`)) writes.push(r.url()) })
  const frames = insp(page).getByLabel('Frames 1')
  await expect(frames).toHaveValue('20')
  await frames.fill('36')
  await frames.press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].count).toBe(36)
  expect(writes).toHaveLength(1)
  const seconds = insp(page).getByLabel('Seconds 1')
  await seconds.fill('300')
  await seconds.press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].exposure_s).toBe(300)
  await insp(page).getByLabel('Gain 1').fill('90')
  await insp(page).getByLabel('Gain 1').press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].gain).toBe(90)
  await expect(insp(page).getByTestId('insp-title')).toHaveText('36 × 300 s')
  await page.getByTestId('night-mode-steps').click()
  await expect(tree(page).locator('[data-kind="expose"]').first()).toContainText('36 × 300 s')
  await expect(tree(page).locator('[data-kind="expose"]').first()).toContainText('Gain 90')
})

test('the plan\'s own steps (cool, dither, flip, the end) change the plan\'s settings', async ({ page }) => {
  await setup(page)
  await openTree(page)
  await choose(page, 'cool_camera')
  const cool = insp(page).getByTestId('insp-field-cool').getByRole('textbox')
  await expect(cool).toHaveValue('-10')
  await cool.fill('-15')
  await cool.press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.start.cool.target_c).toBe(-15)
  await choose(page, 'trigger_dither')
  await advanced(page)
  const every = insp(page).getByTestId('insp-field-dither_every').getByRole('textbox')
  await every.fill('5')
  await every.press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].dither.every_frames).toBe(5)
  await choose(page, 'meridian_flip')
  const after = insp(page).getByTestId('insp-field-flip_after').getByRole('textbox')
  await after.fill('12')
  await after.press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.flip.after_min).toBe(12)
  await choose(page, 'park')
  await insp(page).getByTestId('insp-field-then').getByRole('combobox').selectOption('home')
  await expect.poll(async () => (await activePlan(page)).form.end.then).toBe('home')
})

test('the why of a target is the dry run\'s: its status and the lines about it', async ({ page }) => {
  const { ids } = await setup(page)
  // the real check reads the sky at the clock's hour (these targets are below the horizon part of the day and are skipped then): the status the Inspector tells is the check's
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const r = await route.fetch()
    const j = await r.json()
    j.blocking = []
    j.targets = (j.targets ?? []).map((x: object) => ({ ...x, status: 'imaged', reason: null }))
    // the model night's line about the first target's slew and centre (its node is the target's id and `.acquire`)
    j.timeline = [{ t: NOW, t_local: '21:10', kind: 'start', target_id: ids[0], node_id: `${ids[0]}.acquire`, key: 'plan.dry.start_centre', params: { n: '1', target: 'Alpha Field', frames: '20' }, text: '1 Alpha Field: Go to and centre. 20 frames planned.', guess: false }]
    await route.fulfill({ response: r, json: j })
  })
  await openTree(page)
  await choose(page, 'target')
  await expect(insp(page).getByTestId('insp-why-status')).toContainText('This target will be imaged')
  await choose(page, 'slew_center')
  await expect(insp(page).getByTestId('insp-why-lines')).toContainText('Go to and centre')
})

test('a run: the target in hand is locked with the box\'s reason, a later target changes through the run, the plan\'s own settings wait', async ({ page }) => {
  const { plan, ids } = await setup(page)
  overlay.plan_run = runOf(plan, ids[1])
  await patchStatus(page)
  const edits: { base_revision: number; ops: { op: string; path: string; value: { id: string; blocks: { count: number }[] }[] }[] }[] = []
  await page.route(/\/api\/plans$/, async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    body.plans = body.plans.map((p: { id: string }) => (p.id === plan ? { ...p, running_run_id: 'run-1' } : p))
    await route.fulfill({ response: r, json: body })
  })
  await page.route(/\/api\/run\/run-1\/edit$/, async (route) => {
    const body = route.request().postDataJSON()
    edits.push(body)
    const cur = await activePlan(page)
    cur.form.targets = body.ops[0].value
    await put(page, plan, cur)
    json(route, 200, { revision: cur.rev + 1, undo: { revision: cur.rev + 1 } })
  })
  await page.goto('/')
  await openTree(page)
  // the target in hand (second): read only, with the reason
  await choose(page, 'expose', 1)
  await expect(insp(page).getByLabel('Frames 1')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-lock')).toContainText('is running or was begun')
  // the plan's own step: read only with its reason
  await choose(page, 'meridian_flip')
  await expect(insp(page).getByTestId('insp-field-flip_after').getByRole('textbox')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-lock')).toContainText('only the targets that have not begun')
  // a later target: one edit of the run, with the revision, and an Undo
  await page.getByTestId('night-mode-steps').click()
  await tree(page).locator('[data-kind="target"]').nth(2).getByTestId('seq-toggle').first().click()
  await tree(page).locator('[data-kind="target"]').nth(2).locator('[data-kind="expose"]').first().getByTestId('seq-pick').click()
  const frames = insp(page).getByLabel('Frames 1')
  await expect(frames).toBeEnabled()
  await frames.fill('44')
  await frames.press('Enter')
  await expect.poll(() => edits.length).toBe(1)
  expect(edits[0].ops[0].path).toBe('targets')
  expect(edits[0].ops[0].value[2].blocks[0].count).toBe(44)
  await expect(insp(page).getByTestId('insp-run-edited')).toBeVisible()
})

test('a preset fills the table from the wheel\'s filters; one the wheel cannot serve is greyed with the filter it lacks', async ({ page }) => {
  const { plan } = await setup(page)
  await openTree(page)
  await choose(page, 'target')
  const preset = insp(page).getByTestId('insp-preset')
  // no wheel: only the colour camera is open
  await expect(preset.locator('option[value="sho"]')).toBeDisabled()
  await expect(preset.locator('option[value="sho"]')).toContainText('no filter wheel is connected')
  await expect(preset.locator('option[value="colour"]')).toBeEnabled()
  await preset.selectOption('colour')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks.map((b: { filter: string | null }) => b.filter ?? '')).toEqual([''])
  expect((await page.request.post('/api/filter-wheel/open', { data: { driver: 'simulator', id: '0' } })).ok()).toBe(true)
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).filter_wheel?.name, { timeout: 10_000 }).toBeTruthy()
  const names: string[] = (await (await page.request.get('/api/status')).json()).filter_wheel.filters
  const lrgb = ['L', 'R', 'G', 'B'].every((k) => names.some((n) => n.toLowerCase() === k.toLowerCase()))
  if (lrgb) {
    await expect(preset.locator('option[value="lrgb"]')).toBeEnabled()
    await preset.selectOption('lrgb')
    await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks.length).toBe(4)
  } else {
    await expect(preset.locator('option[value="lrgb"]')).toBeDisabled()
  }
  void plan
})

test('the Advanced fold holds the rest, says what is inside, and If it fails is written to the target; All night has the plan\'s default', async ({ page }) => {
  await page.request.post('/api/focuser/close')
  await setup(page)
  await openTree(page)
  await choose(page, 'target')
  await expect(insp(page).getByTestId('insp-advanced')).toHaveCount(1)
  await expect(insp(page).getByTestId('insp-advanced-list')).toContainText('autofocus')
  await advanced(page)
  await insp(page).getByTestId('insp-field-on_error').getByRole('combobox').selectOption('skip_target')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].on_error?.then).toBe('skip_target')
  // autofocus is greyed with its reason without a focuser, and the note says it was never tried on a real one
  await expect(insp(page).getByTestId('insp-field-af_every').getByRole('textbox')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-advanced')).toContainText('No focuser is connected.')
  await expect(insp(page).getByTestId('ds-af-note')).toHaveText('Autofocus during a run has not been tried on a real focuser yet.')
  await choose(page, 'meridian_flip')
  await insp(page).getByTestId('insp-field-default_on_error').getByRole('combobox').selectOption('wait')
  await expect.poll(async () => (await activePlan(page)).form.defaults.on_error.then).toBe('wait')
})
