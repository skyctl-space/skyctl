import { expect, Page, test } from '@playwright/test'
import { activePlan, clearPlans, planWithTarget } from './plan-target'
import { resetSimulators, stopCapture } from './reset'

// The Deep sky controls of the night's plan (a filter plan with Rounds, Centre on an object, a night that ends by itself, autofocus on stars) and the
// help a first-time user finds beside them: a glossary term with a small i. The guided tour belongs to the solar screen, so the help here is the glossary.
// Runs on the deep-sky server against the simulators (see playwright.config.ts).
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the sequence and its panels are not on a phone')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/night/plan/stop', { data: {} })
  await page.request.post('/api/night/autofocus/stop', { data: {} })
  await page.request.post('/api/night/recentre/stop', { data: {} })
  await stopCapture(page)
  await page.request.post('/api/focuser/close')
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } })
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const still = async (page: Page) => {
  await page.getByTestId('ds-nav-monitor').click()
  await panel(page, 'live_view').getByRole('radio', { name: 'Still' }).click()
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
  await panel(page, 'live_view').getByLabel('Long exposure time').selectOption('1')
  await expect.poll(async () => (await status(page)).camera.controls.find((c: { id: string }) => c.id === 'exposure_us').value).toBe(1_000_000)
}
/** The Sequence with the plan's first target chosen: its Inspector with the Advanced fold open. */
const sequence = async (page: Page) => {
  await page.getByTestId('ds-nav-sequence').click()
  await page.getByTestId('night-target-pick').first().click()
  const f = panel(page, 'inspector')
  const d = f.getByTestId('insp-advanced')
  await expect(d).toBeVisible()
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
  return f
}
/** A plan with one target (M 31) that has one block of one second and one frame. */
async function oneBlock(page: Page) {
  await planWithTarget(page, 'M 31') // the plan's target, chosen with Use as target: what was looked at last is not read
  const cur = await activePlan(page)
  cur.form.targets[0].blocks = [{ enabled: true, filter: null, exposure_s: 1, count: 1, gain: null }]
  expect((await page.request.put(`/api/plans/${cur.id}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })).status()).toBe(200)
  await page.goto('/')
}
/** The small i beside a glossary word opens its one sentence. */
const readsTerm = async (page: Page, scope: ReturnType<typeof panel>, term: string, text: RegExp) => {
  await scope.getByRole('button', { name: `What is ${term}?`, exact: true }).first().click() // a panel can hold the same term twice (the Focus panel names HFR twice): the first one reads it
  await expect(page.getByRole('dialog', { name: term })).toContainText(text)
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog', { name: term })).toHaveCount(0)
}

test('Add a filter makes a row, Rounds repeat the list, and the plan holds them', async ({ page }) => {
  await oneBlock(page)
  const form = await sequence(page)
  await readsTerm(page, form, 'Filter plan', /Several filters in turn/)
  await form.getByTestId('ds-add-step').click()
  await expect(form.getByTestId('ds-step')).toHaveCount(2)
  await form.getByLabel('Seconds 2').fill('2')
  await form.getByLabel('Seconds 2').press('Enter')
  await form.getByLabel('Frames 2').fill('3')
  await form.getByLabel('Frames 2').press('Enter')
  await form.getByLabel('Rounds').fill('2')
  await form.getByLabel('Rounds').press('Enter')
  await expect.poll(async () => { const x = (await activePlan(page)).form.targets[0]; return [x.blocks.length, x.blocks[1].exposure_s, x.blocks[1].count, x.rounds] }).toEqual([2, 2, 3, 2])
  await form.getByRole('button', { name: 'Remove filter 2' }).click()
  await expect(form.getByTestId('ds-step')).toHaveCount(1)
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks.length).toBe(1)
})

test('the end-by-itself switches are part of the target: the low-altitude limit is kept in the plan', async ({ page }) => {
  await oneBlock(page)
  const form = await sequence(page)
  await readsTerm(page, form, 'A night that ends by itself', /already met/)
  await form.getByRole('switch', { name: 'End when the target is low' }).click()
  await expect.poll(async () => (await activePlan(page)).form.targets[0].end.below_alt_deg).toBe(30)
  await form.getByLabel('Lowest altitude (degrees)').fill('80')
  await form.getByLabel('Lowest altitude (degrees)').press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].end.below_alt_deg).toBe(80)
})

test('the dither says what it needs, the flip is explained, and the plan keeps the dither', async ({ page }) => {
  test.setTimeout(120_000)
  await oneBlock(page)
  await page.request.post('/api/mount/disconnect')
  const form = await sequence(page)
  const dither = form.getByRole('switch', { name: 'Dither' })
  await readsTerm(page, form, 'Dither', /never moves during a frame/)
  // greyed with the reason beside it, never hidden
  await expect(dither).toBeDisabled()
  await expect(form.getByText('Needs a mount: it moves the mount a little between frames.')).toBeVisible()
  // a mount and the site: the dither only on the deep-sky profile
  await page.request.put('/api/site', { data: { latitude: 60, longitude: 10 } })
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  await page.request.put('/api/profile', { data: { id: 'sun_white' } })
  await expect(dither).toBeDisabled()
  await expect(form.getByText('Only on the deep-sky profile')).toBeVisible()
  await page.request.put('/api/profile', { data: { id: 'other' } })
  await expect(dither).toBeEnabled({ timeout: 30_000 })
  await dither.click()
  await expect.poll(async () => (await activePlan(page)).form.targets[0].dither).toEqual({ every_frames: 1, arcsec: 10, settle_s: 5 })
  // the flip is a step of All night
  await page.getByTestId('night-step').and(page.locator('[data-node="trg.flip"]')).click()
  await readsTerm(page, panel(page, 'inspector'), 'Meridian flip of a night target', /already past that point/)
})

test('Centre on an object asks before it moves the mount, and cancelling moves nothing', async ({ page }) => {
  await oneBlock(page)
  await still(page)
  const form = await sequence(page)
  await readsTerm(page, form, 'Centre on an object', /it asks first/)
  const centre = form.getByTestId('ds-centre-ask')
  await expect(centre).toHaveText('Centre on M 31')
  await expect(centre).toBeEnabled()
  const before = await status(page)
  await centre.click()
  const ask = form.getByRole('alertdialog')
  await expect(ask).toContainText('This moves the mount')
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(ask).toHaveCount(0)
  await expect(centre).toBeVisible()
  expect((await status(page)).recentre ?? null).toEqual(before.recentre ?? null)
})

test('Centre on an object says why it is greyed when the camera is not in Still mode', async ({ page }) => {
  await oneBlock(page)
  const form = await sequence(page)
  await expect(form.getByTestId('ds-centre-ask')).toBeDisabled()
  await expect(form.getByTestId('ds-centre').getByText('Switch to Still (long exposure) first: the loop takes its pictures one by one.')).toBeVisible()
})

test('autofocus on stars asks first and ends with No stars on the simulator, which has none', async ({ page }) => {
  test.setTimeout(120_000)
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  await still(page)
  await page.getByTestId('ds-nav-equipment').click()
  const body = panel(page, 'focus')
  await body.scrollIntoViewIfNeeded()
  if (!(await body.getByTestId('ds-focus').isVisible())) await body.getByRole('button').first().click()
  await readsTerm(page, body, 'HFR and autofocus on stars', /needs stars/i)
  const start = body.getByTestId('ds-focus-start')
  await expect(start).toBeEnabled()
  // the server keeps the last focus run's result until the next one (an earlier spec's focus loop leaves a "stopped" one): cancelling must change nothing
  const before = (await status(page)).star_focus ?? null
  await start.click()
  await expect(body.getByText('This moves the focuser through a sweep')).toBeVisible()
  await body.getByRole('button', { name: 'Cancel' }).click()
  expect((await status(page)).star_focus ?? null).toEqual(before)
  await start.click()
  await body.getByRole('button', { name: 'Autofocus on stars', exact: true }).last().click()
  await expect(body.getByTestId('ds-focus-result')).toContainText('No stars were found', { timeout: 60_000 })
  expect((await status(page)).star_focus.phase).toBe('failed')
})

test('Polar alignment is a deep-sky panel: it opens and says why it is greyed without a mount', async ({ page }) => {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.mount = null; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  await page.goto('/')
  await page.getByTestId('ds-nav-equipment').click()
  const body = panel(page, 'polar')
  await body.scrollIntoViewIfNeeded()
  if (!(await body.getByTestId('polar-panel').isVisible())) await body.getByRole('button').first().click()
  await expect(body.locator('#why-polar')).toContainText('Connect the mount first')
  await expect(body.getByRole('button', { name: /^Expose done: solve and keep position/ })).toBeDisabled()
})

test('Polar alignment: "I turn it" moves nothing, says so, and has no Go there button', async ({ page }) => {
  await page.goto('/')
  await page.getByTestId('ds-nav-equipment').click()
  const body = panel(page, 'polar')
  await body.scrollIntoViewIfNeeded()
  if (!(await body.getByTestId('polar-panel').isVisible())) await body.getByRole('button').first().click()
  await body.getByRole('button', { name: 'I turn it' }).click()
  await expect(body.getByTestId('polar-hand-note')).toContainText('Nothing moves from here')
  await expect(body.getByRole('button', { name: 'Go there' })).toHaveCount(0)
  // three positions to solve in this mode, each written with its angle
  await expect(body.locator('.polar-steps li')).toHaveCount(3)
  await expect(body.locator('.polar-steps li').nth(1)).toContainText('turn the mount about')
  // the choice can be undone while nothing is kept
  await body.getByRole('button', { name: 'The box turns it' }).click()
  await expect(body.getByTestId('polar-hand-note')).toHaveCount(0)
})
