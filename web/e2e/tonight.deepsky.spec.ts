import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { clearPlans, planWithTargets } from './plan-target'

// The Tonight timeline (ds.tonight of docs/project/deep-sky/panels.md, L8a): the night on one axis. The sky's part is the box's own `GET /api/sky/night` (it needs
// no sky pack, so it runs for real on the simulators with a fictitious place); the targets and the flip are the plan's check, stubbed where a test needs known times.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
// times follow the browser's 12 or 24 hour habit (timeofday.ts), so a test accepts both
const at = (t: number, hhmm: string) => ({ t, t_utc: '', t_local: hhmm })

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Tonight tab is not on a phone in this screen')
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

// the full panel (the lanes, the times and the rows) is in the kit; the Night's strip is the short one (see the last test)
const open = async (page: Page) => {
  await page.goto('/')
  await page.goto('/#kit/panel/ds.tonight')
  return page.locator('[data-panel="ds.tonight"]')
}

/** The plan's check with two targets placed on a known night: the first ends at the second's start, the flip is in the first. */
async function stubCheck(page: Page, extra: Record<string, unknown> = {}) {
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(route.request().url())![1]
    const plan = await (await page.request.get(`/api/plans/${id}`)).json()
    const [a, b] = plan.form.targets.map((x: { id: string }) => x.id)
    // inside the box's own night, so the bars have a place on the axis
    const base = (await (await page.request.get('/api/sky/night')).json()).dark[0].start.t + 3600
    await json(route, 200, {
      plan_id: id, rev: plan.rev, night: '2026-12-21', blocking: [], warnings: [], dark: null, sky_checked: true, sky_note: null,
      targets: [
        { id: a, number: 1, status: 'imaged', reason: 'next_start', start: at(base, '21:10'), end: at(base + 5400, '22:40'), frames_done: 18, frames_total: 20 },
        { id: b, number: 2, status: 'imaged', reason: 'dawn', start: at(base + 5400, '22:40'), end: at(base + 9000, '23:40'), frames_done: 10, frames_total: 10 },
      ],
      timeline: [{ ...at(base + 3000, '21:50'), kind: 'flip', target_id: a, node_id: null, key: 'plan.dry.flip', params: { n: '1', target: 'Alpha Field' }, text: '1 Alpha Field: the meridian flip.', guess: true }],
      totals: { targets: 2, imaged: 2, skipped: 0, short: 0, frames_planned: 30, frames_done: 28, exposure_s: 9000 },
      estimates: { guess: true, centre_s: 180, autofocus_s: 240, flip_s: 300 }, ...extra,
    })
  })
}

test('without a plan the sky\'s part is there: the night, the twilights, the dark and the Moon, and the panel says there is no plan', async ({ page }) => {
  const p = await open(page)
  await expect(p.getByTestId('tn-axis')).toBeVisible()
  await expect(p.getByTestId('tn-night')).toContainText(/^Night of \d{4}-\d{2}-\d{2}$/)
  await expect(p.getByTestId('tn-sunset')).toBeVisible()
  await expect(p.getByTestId('tn-dark-start')).toBeVisible()
  await expect(p.getByTestId('tn-dark-end')).toBeVisible()
  await expect(p.getByTestId('tn-sunrise')).toBeVisible()
  await expect(p.getByTestId('tn-dark')).toHaveCount(1)
  await expect(p.getByTestId('tn-moon-line')).toContainText(/^Moon \d+ % lit/)
  await expect(p.getByTestId('tn-no-plan')).toBeVisible()
  await expect(p.getByTestId('tn-lane')).toHaveCount(0)
  // the rows are in time order: sunset first, sunrise last of the sun's four
  const times = await p.locator('[data-testid=tn-sky-rows] li').evaluateAll((li) => li.map((x) => x.getAttribute('data-testid')))
  expect(times.indexOf('tn-sunset')).toBeLessThan(times.indexOf('tn-dark-start'))
  expect(times.indexOf('tn-dark-start')).toBeLessThan(times.indexOf('tn-dark-end'))
  expect(times.indexOf('tn-dark-end')).toBeLessThan(times.indexOf('tn-sunrise'))
})

test('the box\'s own night is the one the page shows (the route answers, with no sky pack)', async ({ page }) => {
  const r = await (await page.request.get('/api/sky/night')).json()
  expect(r.dark.length).toBe(1)
  expect(r.twilight.sunset.dusk.t).toBeLessThan(r.dark[0].start.t)
  expect(r.dark[0].end.t).toBeLessThan(r.twilight.sunset.dawn.t)
  expect(r.moon.illuminated).toBeGreaterThanOrEqual(0)
  const bad = await page.request.get('/api/sky/night?date=2026-02-31')
  expect(bad.status()).toBe(400)
})

test('the plan\'s targets are bars on the night and rows under it, the flip is a mark in its target\'s lane, and a row selects the target', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await stubCheck(page)
  const p = await open(page)
  await expect(p.getByTestId('tn-lane')).toHaveCount(2)
  await expect(p.getByTestId('tn-flip')).toHaveCount(1)
  await expect(p.getByTestId('tn-lane').nth(0).getByTestId('tn-flip')).toHaveCount(1)
  const rows = p.getByTestId('tn-target')
  await expect(rows).toHaveCount(2)
  await expect(rows.nth(0)).toContainText('Alpha Field')
  await expect(rows.nth(0)).toContainText(/(21:10|09:10\sPM) to (22:40|10:40\sPM)/)
  await expect(rows.nth(1)).toContainText(/(22:40|10:40\sPM) to (23:40|11:40\sPM)/)
  await expect(p.getByTestId('tn-flip-line')).toContainText(/21:50|09:50\sPM/)
  await expect(p.getByTestId('tn-flip-line')).toContainText('1 Alpha Field: the meridian flip.')
  await rows.nth(1).getByRole('button').click()
  await expect(rows.nth(1).getByRole('button')).toHaveAttribute('aria-current', 'true')
  await expect(rows.nth(0).getByRole('button')).not.toHaveAttribute('aria-current', 'true')
  await expect(p.getByTestId('tn-lane').nth(1).getByRole('button')).toHaveAttribute('aria-current', 'true')
  // a bar is as tall as a finger
  const box = await p.getByTestId('tn-lane').nth(0).getByRole('button').boundingBox()
  expect(box!.height).toBeGreaterThanOrEqual(36)
})

test('a target the dry run does not place says why, and an off target is struck through and has no bar', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const id = /plans\/([0-9a-f-]{36})\/check/.exec(route.request().url())![1]
    const plan = await (await page.request.get(`/api/plans/${id}`)).json()
    const [a, b] = plan.form.targets.map((x: { id: string }) => x.id)
    await json(route, 200, {
      plan_id: id, rev: plan.rev, night: '2026-12-21', blocking: [], warnings: [], dark: null, sky_checked: true, sky_note: null, timeline: [],
      targets: [
        { id: a, number: 1, status: 'skipped', reason: 'moon', start: null, end: null, frames_done: 0, frames_total: 20 },
        { id: b, number: 2, status: 'off', reason: null, start: null, end: null, frames_done: 0, frames_total: 0 },
      ],
      totals: { targets: 2 }, estimates: { guess: true, centre_s: 180, autofocus_s: 240, flip_s: 300 },
    })
  })
  const p = await open(page)
  await expect(p.getByTestId('tn-target').nth(0)).toContainText('Skipped: too near the Moon')
  await expect(p.getByTestId('tn-target').nth(1)).toContainText('Off')
  await expect(p.getByTestId('tn-lane')).toHaveCount(0)
})

test('while the check waits (no place, a recording) the sky\'s part stays and the targets say why they wait', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field'])
  await stubCheck(page, { sky_checked: false, targets: [], timeline: [], sky_note: { key: 'plan.check.sky_waits_for_recording', params: {}, text: 'A recording is running: the times are worked out when it ends.' } })
  const p = await open(page)
  await expect(p.getByTestId('tn-axis')).toBeVisible()
  await expect(p.getByTestId('tn-no-check')).toContainText('A recording is running')
})

test('no place: the panel says where to set it; a failed read says so and Read again tries once more', async ({ page }) => {
  // by state, not by count: the top bar's night clock reads the same route
  let step: 'nosite' | 'refused' | 'real' = 'nosite'
  await page.route(/\/api\/sky\/night/, async (route) => {
    if (step === 'nosite') return json(route, 200, { site: null, reason_key: 'error.sky.no_site', dark: [] })
    if (step === 'refused') return json(route, 503, { error: 'a recording is running: this is worked out when it ends', key: 'error.sky.waits_for_recording', params: {} })
    return route.continue()
  })
  const p = await open(page)
  await expect(p.getByTestId('tn-no-site')).toContainText('Set the box\'s place')
  // a second read (a recording starts) is refused with the box's words, and the button asks again
  step = 'refused'
  await page.goto('/#kit/panel/ds.tonight')
  await page.reload()
  await expect(p.getByTestId('tn-failed')).toContainText('a recording is running')
  step = 'real'
  await p.getByTestId('tn-again').click()
  await expect(p.getByTestId('tn-axis')).toBeVisible()
})

test('the Plan tab starts with the night strip: the night, the compact timeline with every target on ONE lane, and no Tonight, Month or Projects in the toolbar', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await stubCheck(page)
  await page.goto('/')
  await page.goto('/#/plan')
  const strip = page.getByTestId('plan-night-strip')
  await expect(strip).toBeVisible()
  await expect(strip.getByTestId('plan-night')).toContainText('Night: Tonight')
  await expect(strip.getByTestId('tool-tonight')).toBeVisible()
  await expect(strip.getByTestId('tn-lane-one')).toBeVisible()
  await expect(strip.getByTestId('tn-lane-one').getByRole('button')).toHaveCount(2)
  await expect(strip.getByTestId('tn-flip')).toHaveCount(1)
  await expect(strip.getByTestId('tn-target')).toHaveCount(0) // the rows are the Plan tab's own list
  await expect(page.getByTestId('tool-month')).toHaveCount(0)
  await expect(page.getByTestId('tool-projects')).toHaveCount(0)
  await expect(page.locator('[data-panel="ds.tonight"]')).toHaveCount(0) // not twice: the column does not draw it
})

test('the Night\'s strip is one lane and a closed fold, so the target cards open the screen', async ({ page }) => {
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await stubCheck(page)
  await page.goto('/#/sequence')
  const strip = page.getByTestId('night-strip')
  await expect(strip.getByTestId('tn-lane-one')).toBeVisible()
  await expect(strip.getByTestId('tn-lane')).toHaveCount(0)
  await expect(strip.getByTestId('tn-target')).toHaveCount(0)
  await expect(strip.getByTestId('tn-moon-line')).toBeVisible()
  // the times in words are one closed line
  await expect(strip.getByTestId('tn-sky-rows')).toBeHidden()
  await strip.getByTestId('tn-fold').locator('summary').click()
  await expect(strip.getByTestId('tn-sunset')).toBeVisible()
  await strip.getByTestId('tn-fold').locator('summary').click()
  // the first target card is on screen without scrolling, on any size
  for (const vp of [{ width: 1180, height: 820 }, { width: 820, height: 1180 }]) {
    await page.setViewportSize(vp)
    const card = page.getByTestId('night-target').first()
    await expect(card).toBeVisible()
    const b = await card.boundingBox()
    expect(b!.y + b!.height).toBeLessThan(vp.height - 60)
  }
})
