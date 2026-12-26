import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { again, activePlan, clearPlans, planWithTargets } from './plan-target'

// The Dry run (U4 of docs/project/deep-sky/plan-workspace.md): the Check pop-over of the toolbar chip (Plan and Sequence), from GET /api/plans/{id}/check. Runs on the deep-sky
// server against the simulators; the check is stubbed where a test needs a known night (the model night needs the sky, and its times move with the clock).
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const when = (hhmm: string, t = 1_800_000_000) => ({ t, t_utc: '', t_local: hhmm })
const line = (hhmm: string, kind: string, key: string, params: Record<string, string>, text: string, guess = false, target_id: string | null = null) => ({ ...when(hhmm), kind, target_id, node_id: null, key, params, text, guess })
const issue = (target_id: string | null, key: string, params: Record<string, string>, text: string, blocking = false) => ({ blocking, target_id, key, params, text })
const planPut = (page: Page) => page.waitForRequest((r) => r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url()))
const checkGet = (page: Page) => page.waitForRequest((r) => r.method() === 'GET' && /\/api\/plans\/[0-9a-f-]{36}\/check/.test(r.url()))

interface Answer { blocking?: unknown[]; warnings?: unknown[]; timeline?: unknown[]; sky_checked?: boolean; sky_note?: unknown; dark?: unknown }
/** Stubs the check with `answer(n)`, n counting the reads; every read is recorded in `reads`. */
async function stubCheck(page: Page, answer: (n: number) => Answer = () => ({})) {
  const reads: string[] = []
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(route.request().url())![1]
    reads.push(route.request().url())
    const plan = await (await page.request.get(`/api/plans/${id}`)).json()
    const a = answer(reads.length)
    await json(route, 200, {
      plan_id: id, rev: plan.rev, night: '2026-12-21', blocking: [], warnings: [], timeline: [], dark: null, sky_checked: true, sky_note: null,
      targets: [], totals: { targets: 2, imaged: 2, skipped: 0, short: 0, frames_planned: 40, frames_done: 38, exposure_s: 17_520 },
      estimates: { guess: true, centre_s: 180, autofocus_s: 240, flip_s: 300 }, ...a,
    })
  })
  return reads
}
const night = [
  line('21:10', 'cool', 'plan.dry.cool', { target_c: '-10' }, 'Cool the camera to -10 degrees (from Start).'),
  line('21:10', 'start', 'plan.dry.start_centre', { n: '1', target: 'Alpha Field', frames: '20' }, '1 Alpha Field: Go to and centre. 20 frames planned.', true),
  line('22:40', 'end', 'plan.dry.ends_next', { n: '1', target: 'Alpha Field', next: 'Beta Field', done: '18', total: '20' }, '1 Alpha Field ends: Beta Field starts. 18 of 20 frames done.'),
  line('05:10', 'finish', 'plan.dry.end_park', {}, 'End of the plan: the mount parks.'),
]

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Dry run tab is not on a phone')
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

const open = async (page: Page) => {
  await page.goto('/')
  await page.goto('/#/sequence')
  await page.getByTestId('dry-chip').click()
  const p = page.getByTestId('dry-chip-pop')
  await expect(p.getByTestId('dry-run').or(p.getByTestId('dry-none'))).toBeVisible()
  return p
}

test('the tab shows the model night in words, one line a step; a line that rests on an estimate is marked as a guess; the foot says what the estimates are', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await stubCheck(page, () => ({ timeline: night, dark: { start: when('18:42'), end: when('06:05') } }))
  const p = await open(page)
  await expect(p.getByTestId('dry-night')).toHaveText('Night of 2026-12-21. Dark from 06:42 PM to 06:05 AM.') // the browser's own 12 or 24 hour habit (serverTime); the English test locale is 12 hour)
  await expect(p.getByTestId('dry-line')).toHaveCount(4)
  await expect(p.getByTestId('dry-line').nth(0)).toContainText('09:10 PMCool the camera to -10 degrees (from Start).')
  await expect(p.getByTestId('dry-line').nth(2)).toContainText('1 Alpha Field ends: Beta Field starts. 18 of 20 frames done.')
  // only the line that rests on an estimate carries the mark
  await expect(p.getByTestId('dry-guess')).toHaveCount(1)
  await expect(p.getByTestId('dry-line').nth(1).getByTestId('dry-guess')).toHaveText('estimate')
  await expect(p.getByTestId('dry-totals')).toHaveText('2 targets, 38 frames, 4 h 52 min of exposure.')
  await expect(p.getByTestId('dry-estimates')).toContainText('Go to and centre 3 min, autofocus 4 min, flip 5 min')
  await expect(p.getByTestId('dry-clean')).toBeVisible()
})

test('a blocking error and a warning are told apart and written in the box\'s words; the tab says Start is refused', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await stubCheck(page, () => ({
    blocking: [issue(null, 'plan.check.no_dark', { date: '2026-12-21', deg: '12' }, 'There is no time left on the night of 2026-12-21 when the Sun is below 12 degrees.', true)],
    warnings: [issue(null, 'plan.check.short_window.dawn', { target: 'Alpha Field', minutes: '25', frames: '10', total: '20' }, 'Alpha Field gets 25 minutes before dawn: 10 of 20 frames.')],
    timeline: night,
  }))
  const p = await open(page)
  await expect(p.getByTestId('dry-run')).toHaveAttribute('data-blocking', '')
  await expect(p.getByTestId('dry-blocking')).toContainText('Start is refused until these are fixed')
  await expect(p.getByTestId('dry-blocking-list')).toContainText('There is no time left on the night of 2026-12-21')
  await expect(p.getByTestId('dry-blocking-list').locator('li')).toHaveAttribute('data-blocking', '')
  await expect(p.getByTestId('dry-warnings')).toContainText('1 warning')
  await expect(p.getByTestId('dry-warnings-list')).toContainText('Alpha Field gets 25 minutes before dawn')
  await expect(p.getByTestId('dry-warnings-list').locator('li')).not.toHaveAttribute('data-blocking', '')
  await expect(p.getByTestId('dry-clean')).toHaveCount(0)
})

test('the sky\'s part says when it waits: for the box\'s place, or for the recording; no times are made up', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field'])
  let note: unknown = { key: 'plan.check.sky_no_site', params: {}, text: 'Set the computer\'s place (Settings, Site) to check the times, the Moon and the Sun.' }
  await stubCheck(page, () => ({ sky_checked: false, sky_note: note, estimates: undefined }))
  const p = await open(page)
  await expect(p.getByTestId('dry-run')).toHaveAttribute('data-check', 'structure')
  await expect(p.getByTestId('dry-sky-note')).toContainText('Set the computer\'s place (Settings, Site)')
  await expect(p.getByTestId('dry-line')).toHaveCount(0)
  await expect(p.getByTestId('dry-empty')).toHaveCount(0)
  await expect(p.getByTestId('dry-clean')).toHaveCount(0)
  note = { key: 'plan.check.sky_waits_for_recording', params: {}, text: 'The times and the sky checks are worked out again when the recording ends.' }
  const read = checkGet(page)
  await p.getByTestId('dry-refresh').click()
  await read
  await expect(p.getByTestId('dry-sky-note')).toContainText('worked out again when the recording ends')
})

test('Work out again asks for the check, and so does an edit of the plan, with nothing else written', async ({ page }) => {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  const cur = await activePlan(page)
  for (const x of cur.form.targets) x.blocks = [{ enabled: true, filter: null, exposure_s: 120, count: 20, gain: null }]
  expect((await again(() => page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } }))).status()).toBe(200)
  // the answer changes when the test says so, not with the count of reads: the page may read the check more than once when it opens
  let frames = 1
  const reads = await stubCheck(page, () => ({ timeline: [line('21:10', 'start', 'plan.dry.start_plain', { n: '1', target: 'Alpha Field', frames: String(frames) }, `1 Alpha Field: Go to. ${frames} frames planned.`)] }))
  const p = await open(page)
  await expect(p.getByTestId('dry-line')).toContainText('1 Alpha Field: Go to. 1 frames planned.')
  const before = reads.length
  frames = 2
  const asked = checkGet(page)
  await p.getByTestId('dry-refresh').click()
  await asked
  await expect(p.getByTestId('dry-line')).toContainText('2 frames planned.')
  expect(reads.length).toBeGreaterThan(before)
  // an edit through the Inspector is one PUT, and the plan's check is read again for the new revision
  await page.getByTestId('night-target-pick').first().click()
  const f = panel(page, 'inspector')
  await expect(f.getByLabel('Frames', { exact: true })).toHaveValue('20')
  const put = planPut(page)
  const edited = reads.length
  const read = checkGet(page)
  await f.getByLabel('Frames', { exact: true }).fill('9')
  await f.getByLabel('Frames', { exact: true }).press('Enter')
  await put
  await read
  await page.getByTestId('dry-chip').click()
  await expect.poll(() => reads.length).toBeGreaterThan(edited)
})

test('the chip in Plan\'s toolbar counts what needs a look and opens the same dry run', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await stubCheck(page, () => ({
    blocking: [issue(null, 'plan.check.no_targets', {}, 'The plan has no target.', true)],
    warnings: [issue(null, 'plan.check.idle_gap', { minutes: '10', target: 'Beta Field' }, 'The mount waits 10 minutes before Beta Field.')],
    timeline: night,
  }))
  await page.goto('/')
  await page.goto('/#/plan')
  const chip = page.getByTestId('dry-chip')
  await expect(chip).toBeVisible()
  await expect(page.getByTestId('dry-chip-count')).toHaveText('1 blocking, 1 warning')
  await expect(page.getByTestId('dry-chip-count')).toHaveAttribute('data-blocking', '')
  await expect(chip).toHaveAttribute('aria-label', 'Dry run, 2 things to look at')
  // as tall as the plan picker beside it (the shell's own target size for the pointer)
  expect((await chip.boundingBox())!.height).toBeGreaterThanOrEqual((await page.getByTestId('plan-picker').boundingBox())!.height - 1)
  await chip.click()
  const pop = page.getByTestId('dry-chip-pop')
  await expect(pop.getByTestId('dry-line')).toHaveCount(4)
  await expect(pop.getByTestId('dry-blocking-list')).toContainText('The plan has no target.')
  await expect(pop.getByTestId('dry-warnings-list')).toContainText('The mount waits 10 minutes before Beta Field.')
  expect(await pop.evaluate((e) => e.getBoundingClientRect().right <= window.innerWidth)).toBe(true)
  await page.keyboard.press('Escape')
  await expect(pop).toHaveCount(0)
})

test('with no plan the tab and the chip say so and read nothing', async ({ page }) => {
  const reads = await stubCheck(page)
  const p = await open(page)
  await expect(p.getByTestId('dry-none')).toContainText('There is no plan to try.')
  expect(reads.length).toBe(0)
})

test('on the real box the dry run reads the plan\'s own check and shows words, never keys: its lines, or the reason it has none (the night depends on the clock, so no time is asserted)', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field'])
  const p = await open(page)
  await expect(p.getByTestId('dry-night')).toContainText('Night of')
  // one of several may show at once (a blocking line and a timeline line): the locator is one element, so strict mode holds
  await expect(p.getByTestId('dry-line').first().or(p.getByTestId('dry-empty').first()).or(p.getByTestId('dry-sky-note').first()).or(p.getByTestId('dry-blocking').first()).first()).toBeVisible()
  expect(await p.innerText()).not.toMatch(/plan\.(dry|check)\./)
})
