import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// The Inspector of the Night (docs/project/deep-sky/sequencer/, approved 2026-12-23): every sequencer setting once: the target, Start, End and All night. A change is one
// PUT of the plan, or one edit of the run while it holds the plan (targets only). The run is stubbed the way plan-run-edit does it.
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
  await page.request.post('/api/filter-wheel/close')
  await page.request.post('/api/flat-cover/disconnect')
  await page.request.put('/api/profile', { data: { id: 'other' } }) // dither is a deep-sky (or Other) thing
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
const insp = (page: Page) => panel(page, 'inspector')
const night = async (page: Page) => { await page.goto('/#/sequence'); await expect(page.getByTestId('night')).toBeVisible() }
const form = async (page: Page) => (await activePlan(page)).form
/** Opens the one Advanced fold (a fold that is open stays so). */
async function advanced(page: Page) {
  const d = insp(page).getByTestId('insp-advanced')
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
}
const type = async (page: Page, id: string, value: string) => { const f = insp(page).getByTestId(`insp-${id}`); await f.fill(value); await f.press('Enter') }
const toggle = (page: Page, id: string) => insp(page).getByTestId(`insp-field-${id}`).getByRole('switch')

test('Start: begin at a time, how dark, the cooler; the cover is greyed with its reason and the way out', async ({ page }) => {
  await setup(page)
  await night(page)
  await page.getByTestId('night-start').click()
  await expect(insp(page).getByTestId('insp-title')).toHaveText('Start of the night')
  await insp(page).getByTestId('insp-begin').selectOption('time')
  await type(page, 'begin_at', '22:15')
  await expect.poll(async () => (await form(page)).start.at_local).toBe('22:15')
  await expect(page.getByTestId('night-start')).toContainText('begins at')
  await insp(page).getByTestId('insp-begin').selectOption('dark')
  await expect.poll(async () => (await form(page)).start.at_local ?? null).toBeNull()
  await type(page, 'sun_below', '15')
  await expect.poll(async () => (await form(page)).start.when_sun_below_deg).toBe(-15)
  await type(page, 'cool', '-15')
  await expect.poll(async () => (await form(page)).start.cool?.target_c).toBe(-15)
  await expect(toggle(page, 'cover_open')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-field-cover_open')).toContainText('No cover in this rig.')
  await expect(insp(page).getByTestId('insp-field-cover_open').getByRole('link')).toHaveAttribute('href', '#/equipment')
})

test('End: what the mount does, a time, sky flats and their wait; panel flats, the cover and power off are greyed with reasons', async ({ page }) => {
  await setup(page)
  await night(page)
  await page.getByTestId('night-end').click()
  await insp(page).getByTestId('insp-then').selectOption('home')
  await expect.poll(async () => (await form(page)).end.then).toBe('home')
  await type(page, 'end_at', '05:30')
  await expect.poll(async () => (await form(page)).end.at_local).toBe('05:30')
  await insp(page).getByTestId('insp-cooler_end').selectOption('leave')
  await expect.poll(async () => (await form(page)).end.cooler_off).toBe(false)
  await insp(page).getByTestId('insp-cooler_end').selectOption('warm')
  await expect.poll(async () => (await form(page)).end.warm_min).toBe(10)
  await insp(page).getByTestId('insp-warm_min').selectOption('20')
  await expect.poll(async () => (await form(page)).end.warm_min).toBe(20)
  await insp(page).getByTestId('insp-cooler_end').selectOption('off')
  await expect.poll(async () => (await form(page)).end.cooler_off).toBe(true)
  await expect.poll(async () => (await form(page)).end.warm_min ?? null).toBeNull()
  await advanced(page)
  await expect(toggle(page, 'panel_flats')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-field-panel_flats')).toContainText('No flat panel in this rig.')
  await expect(insp(page).getByTestId('insp-flats_frames')).toBeDisabled()
  await toggle(page, 'sky_flats').click()
  await expect.poll(async () => (await form(page)).end.sky_flats).toBe(true)
  await type(page, 'flats_frames', '15')
  await expect.poll(async () => (await form(page)).end.flats_frames).toBe(15)
  await type(page, 'flats_wait', '60')
  await expect.poll(async () => (await form(page)).end.sky_flats_wait_min).toBe(60)
  const power = (await (await page.request.get('/api/status')).json()).power_off_available
  if (power) {
    await toggle(page, 'power_off').click()
    await expect.poll(async () => (await form(page)).end.power_off).toBe(true)
  } else {
    await expect(toggle(page, 'power_off')).toBeDisabled()
  }
  await expect(page.getByTestId('night-end')).toContainText('send home')
  await expect(page.getByTestId('night-end')).toContainText('sky flats')
})

test('All night: the rules are written to form.rules, dither and autofocus every N to every target', async ({ page }) => {
  await setup(page)
  await page.request.post('/api/focuser/close')
  await night(page)
  await page.getByTestId('night-triggers').click()
  // no focuser: autofocus is greyed with its reason
  await expect(insp(page).getByTestId('insp-af_min')).toBeDisabled()
  await expect(toggle(page, 'af_flip')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-field-af_flip')).toContainText('No focuser is connected.')
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  await expect(toggle(page, 'af_flip')).toBeEnabled({ timeout: 30_000 })
  await expect(toggle(page, 'af_flip')).toBeChecked()
  await toggle(page, 'af_flip').click()
  await expect.poll(async () => (await form(page)).rules?.af_after_flip).toBe(false)
  await type(page, 'af_min', '60')
  await expect.poll(async () => (await form(page)).rules?.af_every_min).toBe(60)
  await toggle(page, 'af_filter').click()
  await expect.poll(async () => (await form(page)).rules?.af_on_filter_change).toBe(true)
  await type(page, 'af_frames', '12')
  await expect.poll(async () => (await form(page)).targets.map((x: { autofocus: { every_frames: number } }) => x.autofocus?.every_frames)).toEqual([12, 12, 12])
  await type(page, 'dither_every', '4')
  await expect.poll(async () => (await form(page)).targets.map((x: { dither: { every_frames: number } }) => x.dither?.every_frames)).toEqual([4, 4, 4])
  await toggle(page, 'clouds').click()
  await expect.poll(async () => (await form(page)).rules?.cloud_hold).toBe(true)
  await type(page, 'flip_after', '12')
  await expect.poll(async () => (await form(page)).flip.after_min).toBe(12)
  await insp(page).getByTestId('insp-default_on_error').selectOption('wait')
  await expect.poll(async () => (await form(page)).defaults.on_error?.then).toBe('wait')
  await advanced(page)
  await type(page, 'dither_arcsec', '7')
  await expect.poll(async () => (await form(page)).targets[1].dither?.arcsec).toBe(7)
  // the dither pattern: the walk is the default and is not written; the other two are chosen by their tile, and the sentence under says which
  await expect(insp(page).getByTestId('insp-dither-mode-walk')).toHaveAttribute('aria-checked', 'true')
  await expect(insp(page).getByTestId('insp-field-dither_mode')).not.toContainText(/PHD2|ours/)
  await expect(insp(page).getByTestId('insp-dither-mode-note')).toContainText('Walk:')
  await insp(page).getByTestId('insp-dither-mode-spiral').click()
  await expect.poll(async () => (await form(page)).targets.map((x: { dither: { mode?: string } }) => x.dither?.mode)).toEqual(['spiral', 'spiral', 'spiral'])
  await expect(insp(page).getByTestId('insp-dither-mode-note')).toContainText('Spiral:')
  await expect(insp(page).getByTestId('insp-advanced-list')).toContainText('spiral')
  await toggle(page, 'ra_only').click()
  await expect.poll(async () => (await form(page)).targets[0].dither?.ra_only).toBe(true)
  await insp(page).getByTestId('insp-dither-mode-walk').click()
  await expect.poll(async () => (await form(page)).targets[0].dither?.mode).toBeUndefined()
  await type(page, 'cloud_check', '90')
  await expect.poll(async () => (await form(page)).rules?.cloud_check_s).toBe(90)
  await type(page, 'attempts', '3')
  await expect.poll(async () => (await form(page)).defaults.on_error?.attempts).toBe(3)
  await type(page, 'retry', '120')
  await expect.poll(async () => (await form(page)).defaults.on_error?.retry_delay_s).toBe(120)
  await toggle(page, 'flip_recentre').click()
  await expect.poll(async () => (await form(page)).flip.recentre).toBe(false)
  await expect(page.getByTestId('night-triggers')).toContainText('dither every 4')
  await expect(page.getByTestId('night-triggers')).toContainText('clouds: hold and alert')
})

test('the target: start above an altitude, end, and the Advanced fold (moon, offset, bin, if it fails)', async ({ page }) => {
  await setup(page)
  await night(page)
  await page.getByTestId('night-target-pick').nth(0).click()
  await insp(page).getByTestId('insp-start').selectOption('when_up')
  await type(page, 'above', '35')
  await expect.poll(async () => (await form(page)).targets[0].start).toEqual({ rule: 'when_up', at_local: null, above_deg: 35 })
  await insp(page).getByTestId('insp-end').selectOption('done')
  await expect.poll(async () => (await form(page)).targets[0].end.at_next_start).toBe(false)
  await advanced(page)
  await insp(page).getByTestId('insp-moon-far').click()
  await type(page, 'moon_sep', '40')
  await expect.poll(async () => (await form(page)).targets[0].constraints.moon_min_sep_deg).toBe(40)
  await type(page, 'offset', '30')
  await expect.poll(async () => (await form(page)).targets[0].blocks[0].offset).toBe(30)
  await insp(page).getByTestId('insp-bin').selectOption('2')
  await expect.poll(async () => (await form(page)).targets[0].blocks[0].bin).toBe(2)
  await insp(page).getByTestId('insp-on_error').selectOption('skip_target')
  await type(page, 'attempts', '2')
  await expect.poll(async () => (await form(page)).targets[0].on_error).toMatchObject({ then: 'skip_target', attempts: 2 })
  await expect(insp(page).getByTestId('insp-advanced-list')).toContainText('Moon ≥ 40°')
  await expect(insp(page).getByTestId('insp-choose')).toHaveCount(0)
})

test('a preset fills the filters from the wheel\'s names; one the wheel cannot serve is greyed with the filter it lacks', async ({ page }) => {
  await setup(page)
  await night(page)
  await page.getByTestId('night-target-pick').nth(0).click()
  const preset = insp(page).getByTestId('insp-preset')
  await expect(preset.locator('option[value="sho"]')).toBeDisabled()
  await expect(preset.locator('option[value="sho"]')).toContainText('no filter wheel is connected')
  await preset.selectOption('colour')
  await expect.poll(async () => (await form(page)).targets[0].blocks.map((b: { filter: string | null }) => b.filter ?? '')).toEqual([''])
})

test('Every step shows the same night as a tree; choosing a step opens the pane it belongs to', async ({ page }) => {
  await setup(page)
  await night(page)
  await page.getByTestId('night-mode-steps').click()
  const tree = page.getByTestId('seq-tree')
  for (const [kind, pane] of [['cool_camera', 'start'], ['park', 'end'], ['meridian_flip', 'night'], ['target', 'target']]) {
    await tree.locator(`[data-kind="${kind}"]`).first().getByTestId('seq-pick').first().click()
    await expect(insp(page).getByTestId('seq-inspector')).toHaveAttribute('data-kind', pane)
  }
  await page.getByTestId('night-mode-targets').click()
  await expect(page.getByTestId('night-target')).toHaveCount(3)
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
  await night(page)
  await page.getByTestId('night-target-pick').nth(1).click()
  await expect(insp(page).getByTestId('insp-frames')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-lock')).toContainText('is running or was begun')
  await page.getByTestId('night-triggers').click()
  await expect(insp(page).getByTestId('insp-flip_after')).toBeDisabled()
  await expect(insp(page).getByTestId('insp-lock')).toContainText('only the targets that have not begun')
  await page.getByTestId('night-target-pick').nth(2).click()
  await expect(insp(page).getByTestId('insp-frames')).toBeEnabled()
  await type(page, 'frames', '44')
  await expect.poll(() => edits.length).toBe(1)
  expect(edits[0].ops[0].path).toBe('targets')
  expect(edits[0].ops[0].value[2].blocks[0].count).toBe(44)
  await expect(insp(page).getByTestId('insp-run-edited')).toBeVisible()
})

test('a new plan made on the page starts with clouds: hold on; guiding only with a guide camera', async ({ page }) => {
  await night(page)
  await page.getByTestId('plan-picker').click()
  await page.getByTestId('plan-new').click()
  await page.getByTestId('plan-name-ok').click()
  await expect.poll(async () => (await activePlan(page))?.form.rules?.cloud_hold ?? null).toBe(true)
  const status = await (await page.request.get('/api/status')).json()
  expect((await form(page)).rules?.guiding ?? false).toBe(!!status.guide_camera?.connected)
  expect((await form(page)).rules?.recentre_every_min ?? null).toBe(status.solver?.ready ? 30 : null)
})
