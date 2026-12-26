import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// Start from a plan and the run's state (U5 of docs/project/deep-sky/plan-workspace.md): Start asks first and sends `POST /api/run` with the plan's id, it is greyed
// with its reason, the run's state is drawn from `status.plan_run`, Stop never waits, and the plan is locked while it runs. Runs on the deep-sky server against the
// simulators. `POST /api/run` is answered by the test (a real run needs a night and would move the simulated mount); the box's own refusals are stubbed with their keys.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const NOW = 1_800_000_000

/** What the test makes the box say; read at every status message (a plain object the test changes). */
interface Overlay { plan_run?: unknown; parked?: boolean; recording?: boolean; no_camera?: boolean; no_mount?: boolean; clock?: number }
const overlay: Overlay = {}
async function patchStatus(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if ('plan_run' in overlay) s.plan_run = overlay.plan_run
        if (overlay.parked && s.mount) s.mount.park = 'parked'
        if (overlay.recording) s.capture = { ...s.capture, state: 'recording' }
        if (overlay.no_camera) s.camera = null
        if (overlay.no_mount) s.mount = null
        if (overlay.clock) s.server_time_unix_ms = overlay.clock
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}

const run = (state: string, extra: object = {}) => ({
  run_id: 'run-1', plan_id: 'p', plan_name: 'Orion night', state, target_index: 2, targets_total: 3, target_id: 't2', target_name: 'Beta Field',
  message: 'Taking the frames of Beta Field', message_key: 'run.imaging', message_params: { target: 'Beta Field' }, started_unix: NOW - 600, ended_unix: null, ...extra,
})

/** The box keeps 10 plan writes a second: a setup that writes fast asks again after a second, as the page does. */
async function put(page: Page, plan: string, cur: { name: string; form: unknown; rev: number }) {
  for (let i = 0; i < 4; i++) {
    const r = await page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })
    if (r.status() !== 429) { expect(r.status()).toBe(200); return }
    await new Promise((ok) => setTimeout(ok, 1100))
  }
  throw new Error('the box kept saying 429')
}
async function giveBlocks(page: Page, plan: string) {
  const cur = await activePlan(page)
  for (const x of cur.form.targets) x.blocks = [{ enabled: true, filter: null, exposure_s: 120, count: 20, gain: null }]
  await put(page, plan, cur)
}

/** The check as the box answers it (clean, or with a blocking error). */
async function stubCheck(page: Page, blocking: unknown[] = []) {
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(route.request().url())![1]
    const plan = await (await page.request.get(`/api/plans/${id}`)).json()
    await json(route, 200, { plan_id: id, rev: plan.rev, night: '2026-12-21', blocking, warnings: [], timeline: [], dark: null, sky_checked: true, sky_note: null, targets: [], totals: { targets: 2, frames: 40, exposure_s: 4800 } })
  })
}
/** The plan list as the box has it while a run holds the plan (the lock). */
async function stubLock(page: Page, plan: string, held: () => boolean) {
  await page.route(/\/api\/plans$/, async (route) => {
    const r = await route.fetch()
    const body = await r.json()
    if (held()) body.plans = body.plans.map((p: { id: string }) => (p.id === plan ? { ...p, running_run_id: 'run-1' } : p))
    await route.fulfill({ response: r, json: body })
  })
}
const runPosts = (page: Page) => {
  const bodies: unknown[] = []
  void page.route(/\/api\/run$/, async (route) => {
    if (route.request().method() !== 'POST') return route.continue()
    bodies.push(route.request().postDataJSON())
    await json(route, 200, { run_id: 'run-1', plan_id: 'p', targets: 2, frames: 40 })
  })
  return bodies
}
/** The status bar leads with its worst message (a USB trouble an earlier spec of the shared server left leads over the run's): open the list and read all of it. */
async function barSays(page: Page, text: string) {
  const bar = page.locator('.sbar')
  await expect(async () => {
    if (!(await bar.locator('.sbar-pop').isVisible())) await bar.locator('.sbar-btn').click()
    await expect(bar.locator('.sbar-pop')).toContainText(text, { timeout: 1000 })
  }).toPass({ timeout: 10_000 })
  if (await bar.locator('.sbar-pop').isVisible()) await bar.locator('.sbar-btn').click()
}
const sequence = async (page: Page) => {
  await page.goto('/')
  await page.goto('/#/sequence')
  await expect(page.getByTestId('plan-start')).toBeVisible()
}

test.beforeEach(async ({ page }, info) => {
  for (const k of Object.keys(overlay)) delete (overlay as Record<string, unknown>)[k]
  test.skip(info.project.name.includes('phone') && !/phone/i.test(info.title), 'Start is not on a phone: see the phone test')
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

test('Start asks first and says what it will do; cancel sends nothing, confirm sends the plan id', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await giveBlocks(page, plan)
  await stubCheck(page)
  const bodies = runPosts(page)
  await sequence(page)
  await expect(page.getByTestId('plan-start')).toBeEnabled()
  await page.getByTestId('plan-start').click()
  const ask = page.getByTestId('plan-start-ask')
  await expect(ask).toContainText('Start the night?')
  await expect(ask).toContainText('Orion night · 2 targets')
  await expect(ask).toContainText('40 frames')
  await expect(ask).toContainText('The mount goes to each target')
  // the plan has no cooler target: it says so, it does not stay silent
  await expect(ask).toContainText('The camera is not cooled')
  await expect(ask.getByTestId('plan-start-choice')).toContainText('If the night is interrupted and nobody answers')
  // the box moves nothing by itself unless the person chose it: Wait for me is selected every time
  await expect(ask.getByTestId('plan-start-choice-wait_for_me')).toBeChecked()
  await expect(ask.getByTestId('plan-start-choice-go_back_to_the_plan')).not.toBeChecked()
  await ask.getByTestId('plan-start-cancel').click()
  await expect(ask).toHaveCount(0)
  expect(bodies).toHaveLength(0)
  await page.getByTestId('plan-start').click()
  await page.getByTestId('plan-start-yes').click()
  await expect.poll(() => bodies.length).toBe(1)
  expect(bodies[0]).toEqual({ plan_id: plan, preauth: 'wait_for_me' })
  await expect(ask).toHaveCount(0)
})

test('a plan with a cooler target and a park says both in the question', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  const cur = await activePlan(page)
  cur.form.start = { ...(cur.form.start ?? {}), cool: { target_c: -10 } }
  cur.form.end = { ...(cur.form.end ?? {}), then: 'park', cooler_off: true }
  await put(page, plan, cur)
  await stubCheck(page)
  await sequence(page)
  await page.getByTestId('plan-start').click()
  const ask = page.getByTestId('plan-start-ask')
  await expect(ask).toContainText('1 target')
  await expect(ask).toContainText('20 frames')
  await expect(ask).toContainText('It cools the camera to -10 degrees')
  await expect(ask).toContainText('At the end it parks the mount.')
  await expect(ask).toContainText('It then switches the cooler off.')
})

test('the box refuses: its text is shown with the question still open, and nothing is hidden', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  await stubCheck(page)
  await page.route(/\/api\/run$/, (route) => json(route, 409, { error: 'the mount is parked: unpark it first, a run never unparks it by itself', key: 'error.run.mount_parked', params: {} }))
  await sequence(page)
  await page.getByTestId('plan-start').click()
  await page.getByTestId('plan-start-yes').click()
  await expect(page.getByTestId('plan-start-ask').getByRole('alert')).toContainText('the mount is parked: unpark it first')
  await expect(page.getByTestId('plan-start-yes')).toBeEnabled()
})

test('Start is allowed without a mount connected (the owner decided 2026-12-21): no grey reason, and the box is asked', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await giveBlocks(page, plan)
  await stubCheck(page)
  overlay.no_mount = true
  await patchStatus(page)
  const bodies = runPosts(page)
  await sequence(page)
  await expect(page.getByTestId('plan-start')).toBeEnabled()
  await expect(page.getByTestId('plan-start-why')).toHaveCount(0)
  await page.getByTestId('plan-start').click()
  await page.getByTestId('plan-start-yes').click()
  await expect.poll(() => bodies.length).toBe(1)
  expect(bodies[0]).toEqual({ plan_id: plan, preauth: 'wait_for_me' })
})

test.describe('greyed with its reason', () => {
  test.beforeEach(async ({ page }) => {
    const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
    await giveBlocks(page, plan)
  })
  const reason = async (page: Page, text: string) => {
    await expect(page.getByTestId('plan-start')).toBeDisabled()
    await expect(page.getByTestId('plan-start-why')).toContainText(text)
    await expect(page.getByTestId('plan-start')).toHaveAttribute('aria-describedby', 'plan-start-why')
  }
  test('blocking errors of the dry run', async ({ page }) => {
    await stubCheck(page, [{ blocking: true, target_id: null, key: 'plan.check.no_targets', params: {}, text: 'The plan has no target.' }])
    await patchStatus(page)
    await page.goto('/'); await page.goto('/#/sequence')
    await reason(page, '1 problem blocks Start: open the warnings above.')
  })
  test('a parked mount: the sheet asks to unpark it, sends unpark, and Start is greyed with the reason when that is off', async ({ page }) => {
    await stubCheck(page); overlay.parked = true; await patchStatus(page)
    const bodies = runPosts(page)
    await page.goto('/'); await page.goto('/#/sequence')
    await page.getByTestId('plan-start').click()
    const ask = page.getByTestId('plan-start-ask')
    const unpark = ask.getByRole('switch', { name: 'The mount is parked: unpark it before the first Go to' })
    await expect(unpark).toBeChecked()
    await unpark.click()
    await expect(page.getByTestId('plan-start-yes')).toBeDisabled()
    await expect(ask).toContainText('switch Unpark on')
    await unpark.click()
    await page.getByTestId('plan-start-yes').click()
    await expect.poll(() => bodies.length).toBe(1)
    expect(bodies[0]).toMatchObject({ unpark: true })
  })
  test('a recording is running', async ({ page }) => {
    await stubCheck(page); overlay.recording = true; await patchStatus(page)
    await page.goto('/'); await page.goto('/#/sequence')
    // the run bar is Running: Start is not offered while something runs, and the box's reason is not lost (Pause, Stop motion are there)
    await expect(page.getByTestId('runbar')).toHaveAttribute('data-state', 'running')
    await expect(page.getByTestId('plan-start')).toHaveCount(0)
    await expect(page.getByTestId('ds-stop-motion')).toBeEnabled()
  })
  test('no camera is connected', async ({ page }) => {
    await stubCheck(page); overlay.no_camera = true; await patchStatus(page)
    await page.goto('/'); await page.goto('/#/sequence')
    await reason(page, 'No camera is connected')
  })
  test('a run is already going', async ({ page }) => {
    await stubCheck(page); overlay.plan_run = run('imaging'); await patchStatus(page)
    await page.goto('/'); await page.goto('/#/sequence')
    await expect(page.getByTestId('runbar')).toHaveAttribute('data-state', 'running')
    await expect(page.getByTestId('plan-start')).toHaveCount(0)
    await expect(page.getByTestId('ds-stop-motion')).toBeEnabled()
  })
  test('the plan is held by a run the page does not know', async ({ page }) => {
    await stubCheck(page)
    const { plan } = { plan: (await activePlan(page)).id as string }
    await stubLock(page, plan, () => true)
    await page.goto('/'); await page.goto('/#/sequence')
    await reason(page, 'This plan is being run by the computer.')
  })
  test('no target with frames', async ({ page }) => {
    await stubCheck(page)
    const cur = await activePlan(page)
    for (const x of cur.form.targets) x.blocks = []
    await put(page, cur.id, cur)
    await page.goto('/'); await page.goto('/#/sequence')
    await reason(page, 'The plan has no enabled target with frames to take.')
  })
})

test('the hand run is the Monitor\'s Take N frames, and the plan has its own Start', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  await stubCheck(page)
  await sequence(page)
  await expect(page.getByTestId('plan-start')).toHaveText('Start the night')
  await page.getByTestId('ds-nav-monitor').click()
  await expect(panel(page, 'live_view').getByTestId('ds-save-frames')).toHaveText('Take 10 frames')
})

test('the run bar and its Details draw each phase of status.plan_run, the next change on the box clock, and Stop is never greyed', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
  await giveBlocks(page, plan)
  await stubCheck(page)
  overlay.clock = NOW * 1000
  overlay.plan_run = run('waiting', { target_index: 2, message: 'Waiting for the start time of Beta Field', message_key: 'run.waiting_start_time', message_params: { target: 'Beta Field' }, waiting_for: 'start_time', waiting_until_unix: NOW + 18 * 60 + 30 })
  await patchStatus(page)
  const stops: string[] = []
  await page.route(/\/api\/night\/plan\/stop$/, async (route) => { stops.push(route.request().method()); await json(route, 200, {}) })
  await page.goto('/'); await page.goto('/#/sequence')
  const bar = page.getByTestId('runbar')
  await expect(bar.getByTestId('ds-foot-text')).toHaveText('Beta Field waits for its start time')
  await expect(bar.getByTestId('runbar-waits')).toContainText('in 18 minutes')
  await bar.getByTestId('runbar-details').click()
  const p = bar.getByTestId('run-details')
  const state = p.getByTestId('plan-run')
  await expect(state).toHaveAttribute('data-state', 'waiting')
  await expect(p.getByTestId('plan-run-headline')).toHaveText('Waiting for the start time of Beta Field')
  await expect(p.getByTestId('plan-run-target')).toHaveText('Target 2 of 3: Beta Field')
  await expect(p.getByTestId('plan-run-next')).toContainText('in 18 minutes')
  // the other phases, by the box's own words (its key, in the page's language)
  const phases: [string, string, string, Record<string, string>][] = [
    ['slewing', 'Going to Beta Field', 'run.slewing', { target: 'Beta Field' }],
    ['centring', 'Centring on Beta Field', 'run.centring', { target: 'Beta Field' }],
    ['focusing', 'Focusing on stars for Beta Field', 'run.focusing', { target: 'Beta Field' }],
    ['imaging', 'Taking the frames of Beta Field', 'run.imaging', { target: 'Beta Field' }],
    ['finishing', 'The plan is over: closing the night', 'run.finishing', {}],
  ]
  for (const [st, text, key, params] of phases) {
    overlay.plan_run = run(st, { message: text, message_key: key, message_params: params })
    await expect(state).toHaveAttribute('data-state', st)
    await expect(bar.getByTestId('ds-foot-text')).toHaveText(text)
    await expect(p.getByTestId('plan-run-next')).toHaveCount(0)
  }
  // Stop is the abort button: enabled during a run, immediate, and it stops the plan
  await page.getByTestId('runbar-more').click()
  await expect(page.getByTestId('ds-abort')).toBeEnabled()
  await page.getByTestId('ds-abort').click()
  await expect.poll(() => stops.length).toBeGreaterThan(0)
  // the run ends: the state goes, Start is back to its own reasons
  overlay.plan_run = run('stopped', { ended_unix: NOW })
  await expect(p.getByTestId('plan-run')).toHaveCount(0)
})

test('a failed run says so in words', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  await stubCheck(page)
  overlay.plan_run = run('failed', { message: 'The run lost track of its target and stopped', message_key: 'run.lost_track', message_params: {}, ended_unix: NOW })
  await patchStatus(page)
  await sequence(page)
  await expect(page.getByTestId('runbar-ended')).toHaveText('The run lost track of its target and stopped')
})

test('the target in hand is locked in the Inspector while a run goes, and freed when it ends', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await giveBlocks(page, plan)
  await stubCheck(page)
  let held = false
  await stubLock(page, plan, () => held)
  overlay.plan_run = undefined
  await patchStatus(page)
  await page.goto('/'); await page.goto('/#/sequence')
  await page.getByTestId('night-target-pick').first().click()
  const f = panel(page, 'inspector')
  await expect(f.getByLabel('Frames', { exact: true })).toBeEnabled()
  // the box starts the run: the status says so and the plan list holds the plan
  held = true
  overlay.plan_run = run('imaging')
  // the target in hand and the one before it are locked with the box's reason (the rest is edited through the run: plan-run-edit.deepsky.spec.ts)
  await expect(f.getByTestId('insp-lock')).toContainText('is running or was begun')
  await expect(f.getByLabel('Frames', { exact: true })).toBeDisabled()
  // the toolbar's chip and the status bar say it on every screen
  await expect(page.getByTestId('plan-run-chip')).toHaveText('Run: 2 of 3, Beta Field')
  await barSays(page, 'Orion night: target 2 of 3.')
  // it ends
  held = false
  overlay.plan_run = run('done', { ended_unix: NOW })
  await expect(page.getByTestId('plan-run-chip')).toHaveCount(0)
  await page.goto('/#/sequence')
  await expect(f.getByLabel('Frames', { exact: true })).toBeEnabled()
})

test('on a phone: status only, no Start, but the status bar says a run goes', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone project only')
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  await giveBlocks(page, plan)
  overlay.plan_run = run('imaging')
  await patchStatus(page)
  await page.goto('/')
  await barSays(page, 'Orion night: target 2 of 3. Taking the frames of Beta Field')
  await expect(page.getByTestId('plan-start')).toHaveCount(0)
})
