import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// U6 of docs/project/deep-sky/plan-workspace.md: the Start choice (Wait for me / Go back to the plan) goes in the POST body, the recovery of a cut run is drawn from
// `status.run_recovery`, Resume asks first (the 409's `will_move`, then `confirm:true` only on the confirmed tap), the grace counts down on the BOX's clock with a Wait,
// and a phone has the headline, Resume and Wait. The box's status and its answers are stubbed (a real cut run needs a power cut); simulators only.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const NOW = 1_800_000_000

interface Overlay { run_recovery?: unknown; clock?: number }
const overlay: Overlay = {}
async function patchStatus(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if ('run_recovery' in overlay) s.run_recovery = overlay.run_recovery
        if (overlay.clock) s.server_time_unix_ms = overlay.clock
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}

const rec = (extra: object = {}) => ({
  run_id: 'run-1', phase: 'waiting_for_resume', cause: 'power_cut', gap_s: 240,
  headline: 'Waiting for you: the mount must move.', headline_key: 'run.recovery.waiting', headline_params: {},
  checks: [
    { name: 'left_motion', state: 'not_applicable' },
    { name: 'mount', state: 'failed', reason: 'at_home' },
    { name: 'cooler', state: 'waiting', reason: 'cooling' },
  ],
  will_move: ['mount_must_move', 'rotator_must_move'], waiting_for: [], cooler: { target_c: -10, temp_c: 4.5 }, ...extra,
})

/** The calls to the run routes: what the page sent. */
function runRoutes(page: Page, resumeAnswers: 'ask' | 'direct' = 'ask') {
  const calls: { path: string; body: unknown }[] = []
  void page.route(/\/api\/run\/run-1\/(resume|wait)$/, async (route) => {
    const path = new URL(route.request().url()).pathname
    const body = route.request().postDataJSON()
    calls.push({ path, body })
    if (path.endsWith('/wait')) return json(route, 200, { ok: true })
    if (resumeAnswers === 'ask' && !(body as { confirm?: boolean })?.confirm) return json(route, 409, { error: 'Resume will move: mount_must_move, rotator_must_move. Say confirm to go on', will_move: ['mount_must_move', 'rotator_must_move'] })
    return json(route, 200, { run_id: 'run-1', how: 'resume' })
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

test('the Start choice: Wait for me is the default and goes in the body; Go back to the plan goes when chosen; cancel sends nothing', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'Start is not on a phone')
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  const cur = await activePlan(page)
  for (const x of cur.form.targets) x.blocks = [{ enabled: true, filter: null, exposure_s: 120, count: 20, gain: null }]
  for (let i = 0; i < 4; i++) {
    const r = await page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })
    if (r.status() !== 429) break
    await new Promise((ok) => setTimeout(ok, 1100))
  }
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(route.request().url())![1]
    const doc = await (await page.request.get(`/api/plans/${id}`)).json()
    await json(route, 200, { plan_id: id, rev: doc.rev, night: '2026-12-21', blocking: [], warnings: [], timeline: [], dark: null, sky_checked: true, sky_note: null, targets: [], totals: { targets: 1, frames: 20, exposure_s: 2400 } })
  })
  const bodies: unknown[] = []
  await page.route(/\/api\/run$/, async (route) => {
    if (route.request().method() !== 'POST') return route.continue()
    bodies.push(route.request().postDataJSON())
    await json(route, 200, { run_id: 'run-1', plan_id: plan, targets: 1, frames: 20 })
  })
  await page.goto('/')
  await page.goto('/#/sequence')
  await expect(page.getByTestId('plan-start')).toBeEnabled()
  await page.getByTestId('plan-start').click()
  const choice = page.getByTestId('plan-start-choice')
  await expect(choice).toContainText('It moves nothing by itself')
  await choice.getByTestId('plan-start-choice-go_back_to_the_plan').check()
  await expect(choice).toContainText('at most 3 times a night')
  await expect(choice).toContainText('at most 120 degrees')
  await expect(choice).toContainText('at least 30 degrees from the Sun')
  // cancelling sends nothing, and the choice is back to Wait for me the next time
  await page.getByTestId('plan-start-cancel').click()
  expect(bodies).toHaveLength(0)
  await page.getByTestId('plan-start').click()
  await expect(page.getByTestId('plan-start-choice-wait_for_me')).toBeChecked()
  await page.getByTestId('plan-start-choice-go_back_to_the_plan').check()
  await page.getByTestId('plan-start-yes').click()
  await expect.poll(() => bodies.length).toBe(1)
  expect(bodies[0]).toEqual({ plan_id: plan, preauth: 'go_back_to_the_plan' })
})

test('the recovery is drawn from status.run_recovery: headline, what the box found, the cooler', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the checks are not on a phone')
  overlay.run_recovery = rec()
  await patchStatus(page)
  await page.goto('/#/sequence')
  await page.getByTestId('runbar-details').click()
  const r = page.getByTestId('run-details').getByTestId('run-recovery')
  await expect(r.getByTestId('run-recovery-headline')).toHaveText('Waiting for you: the mount must move.')
  const checks = r.getByTestId('run-recovery-checks')
  await expect(checks).toContainText('The mount is at home.')
  await expect(checks).toContainText('The camera is cooling to the run\'s target.')
  // a check that does not apply has no row
  await expect(checks.locator('[data-check="left_motion"]')).toHaveCount(0)
  await expect(r.getByTestId('run-recovery-cooler')).toHaveText('Cooler: target -10 degrees, the sensor is at 4.5.')
  await expect(page.getByTestId('ds-recovery-soon')).toHaveCount(0)

  overlay.run_recovery = rec({
    phase: 'waiting_for', headline: 'Waiting for: cooler_settling.', headline_key: 'run.recovery.waiting_for', headline_params: { what: 'cooler_settling' },
    will_move: [], waiting_for: ['cooler_settling'], checks: [{ name: 'cooler', state: 'waiting', reason: 'cooling' }],
  })
  await expect(r.getByTestId('run-recovery-headline')).toHaveText('Waiting for: the sensor to reach its cooler target.')
  await expect(r.getByTestId('run-recovery-waiting')).toContainText('the sensor to reach its cooler target')
  // nothing has to move: no Resume
  await expect(page.getByTestId('run-recovery-resume')).toHaveCount(0)

  overlay.run_recovery = rec({ phase: 'checking', headline: 'The computer restarted (power_cut). Checking before going on.', headline_key: 'run.recovery.checking', headline_params: { cause: 'power_cut' }, checks: [], will_move: [] })
  await expect(r.getByTestId('run-recovery-headline')).toHaveText('The computer restarted (power cut). Checking before going on.')

  overlay.run_recovery = undefined
  await expect(page.getByTestId('run-recovery')).toHaveCount(0)
})

test('Resume asks first: the 409 lists what will move, and only the confirmed tap sends confirm:true', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has its own test')
  overlay.run_recovery = rec()
  await patchStatus(page)
  const calls = runRoutes(page)
  await page.goto('/#/sequence')
  await page.getByTestId('run-recovery-resume').click()
  const ask = page.getByTestId('run-recovery-ask')
  await expect(ask.getByTestId('run-recovery-will-move')).toContainText('The mount goes to the run\'s target again and centres on it.')
  await expect(ask.getByTestId('run-recovery-will-move')).toContainText('The rotator turns to the angle the run set.')
  // the first tap carried no confirmation
  expect(calls).toHaveLength(1)
  expect(calls[0].body).toEqual({})
  // Keep waiting sends nothing more
  await ask.getByTestId('run-recovery-keep').click()
  await expect(ask).toHaveCount(0)
  expect(calls).toHaveLength(1)
  await page.getByTestId('run-recovery-resume').click()
  await expect.poll(() => calls.length).toBe(2)
  await page.getByTestId('run-recovery-confirm').click()
  await expect.poll(() => calls.length).toBe(3)
  expect(calls[2]).toEqual({ path: '/api/run/run-1/resume', body: { confirm: true } })
})

test('the grace counts down on the box clock and Wait calls /wait', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has its own test')
  overlay.clock = (NOW + 60) * 1000
  overlay.run_recovery = rec({ grace_until_unix: NOW + 180 })
  await patchStatus(page)
  const calls = runRoutes(page)
  await page.goto('/#/sequence')
  const g = page.getByTestId('runbar').getByTestId('run-recovery-grace')
  // 120 s are left on the box's clock, whatever this browser's own clock says
  await expect(g).toContainText('(in 2:00)')
  await expect(g).toContainText('unless you say Wait')
  overlay.clock = (NOW + 61) * 1000
  await expect(g).toContainText('(in 1:59)')
  await page.getByTestId('runbar').getByTestId('run-recovery-wait').click()
  await expect.poll(() => calls.length).toBe(1)
  expect(calls[0].path).toBe('/api/run/run-1/wait')
  // the box ends the grace: the countdown goes, Resume stays
  overlay.run_recovery = rec()
  await expect(g).toHaveCount(0)
  await expect(page.getByTestId('runbar').getByTestId('run-recovery-resume')).toBeVisible()
})

test('on a phone: the headline, Resume with its list and Wait; the status bar says it too', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone project only')
  overlay.clock = (NOW + 60) * 1000
  overlay.run_recovery = rec({ grace_until_unix: NOW + 180 })
  await patchStatus(page)
  const calls = runRoutes(page)
  await page.goto('/')
  const r = page.getByTestId('run-recovery')
  await expect(r.getByTestId('run-recovery-headline')).toHaveText('Waiting for you: the mount must move.')
  await expect(r.getByTestId('run-recovery-checks')).toHaveCount(0)
  await expect(page.getByText('Waiting for you: the mount must move.').first()).toBeVisible()
  const box = await page.getByTestId('run-recovery-resume').boundingBox()
  expect(box!.height).toBeGreaterThanOrEqual(44)
  const wait = await r.getByTestId('run-recovery-wait').boundingBox()
  expect(wait!.height).toBeGreaterThanOrEqual(44)
  await page.getByTestId('run-recovery-resume').click()
  await expect(r.getByTestId('run-recovery-will-move')).toContainText('The rotator turns')
  await page.getByTestId('run-recovery-confirm').click()
  await expect.poll(() => calls.length).toBe(2)
  expect(calls[1].body).toEqual({ confirm: true })
})
