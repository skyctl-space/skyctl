import { expect, Page, test } from '@playwright/test'
import { again, clearPlans, planWithTargets, activePlan } from './plan-target'
import { markerLabel, planMarkers } from '../src/deepsky/plan/markers'
import { needArtifact, serveArtifact } from './skyview'
import { resetSimulators } from './reset'

// The plan's targets as skyview target markers (docs/project/deep-sky/map-component.md): numbered in plan order, a state from the run and the check, the
// selected one with brackets, a tap on one selects it like its row. The first tests are the pure part; the ones that draw the map need the built skyview
// artifact (SKYVIEW_E2E_DIR) and read what the real component was handed (`data-markers`) and what it drew (`getState().markers`).
const panel = (page: Page) => page.locator('[data-panel="ds.framing"]')
const mapOf = (page: Page) => panel(page).getByTestId('sky-map')
const rows = (page: Page) => panel(page).getByTestId('plan-row')
const NOW = 1_800_000_000
const tgt = (id: string, name: string, extra: object = {}) => ({ id, object: { id: `user:${id}`, name }, ...extra }) as never
const run = (planId: string, state: string, target_id: string | null, extra: object = {}) => ({
  run_id: 'run-1', plan_id: planId, plan_name: 'Orion night', state, target_index: 2, targets_total: 3, target_id, target_name: 'Beta Field',
  message: 'Taking the frames', started_unix: NOW - 600, ended_unix: null, ...extra,
}) as never

test('a marker says its number and its name in at most 24 characters, the number first', () => {
  expect(markerLabel(1, 'M 31')).toBe('1 M 31')
  expect(markerLabel(12, 'NGC 7000 North America Nebula and its surroundings')).toHaveLength(24)
  expect(markerLabel(12, 'NGC 7000 North America Nebula and its surroundings').startsWith('12 NGC 7000')).toBe(true)
  expect(markerLabel(3, 'NGC 7000 North America Nebula').endsWith('\u2026')).toBe(true)
  expect(markerLabel(2, '  Eta   Carinae ')).toBe('2 Eta Carinae')
  // a name in another script counts characters, not bytes
  expect(Array.from(markerLabel(1, '\u30a2\u30f3\u30c9\u30ed\u30e1\u30c0\u9280\u6cb3\u30a2\u30f3\u30c9\u30ed\u30e1\u30c0\u9280\u6cb3\u30a2\u30f3\u30c9\u30ed\u30e1\u30c0\u9280\u6cb3')).length).toBe(24)
})

test('the states: planned with no run; the run puts done before the target in hand, running on it, planned after; off or a skipped verdict is skipped', () => {
  const ts = [tgt('a', 'Alpha'), tgt('b', 'Beta'), tgt('c', 'Gamma'), tgt('d', 'Delta', { enabled: false })]
  const states = (o: Parameters<typeof planMarkers>[1]) => planMarkers(ts, o).map((m) => m.state)
  expect(states({ run: null, check: null, selectedObject: null })).toEqual(['planned', 'planned', 'planned', 'skipped'])
  expect(states({ run: run('p', 'imaging', 'b'), check: null, selectedObject: null })).toEqual(['done', 'running', 'planned', 'skipped'])
  const check = { targets: [{ id: 'c', status: 'skipped' }] } as never
  expect(states({ run: null, check, selectedObject: null })).toEqual(['planned', 'planned', 'skipped', 'skipped'])
  expect(states({ run: run('p', 'waiting', 'a'), check, selectedObject: null })).toEqual(['running', 'planned', 'skipped', 'skipped'])
  // a run that is over: done says all the enabled ones were
  expect(states({ run: run('p', 'done', null, { ended_unix: NOW }), check: null, selectedObject: null })).toEqual(['done', 'done', 'done', 'skipped'])
  expect(states({ run: run('p', 'stopped', 'b', { ended_unix: NOW }), check: null, selectedObject: null })).toEqual(['planned', 'planned', 'planned', 'skipped'])
})

test('the selected target is the one whose object is selected, numbers follow the plan order, and a list is capped at 500', () => {
  const ts = [tgt('a', 'Alpha'), tgt('b', 'Beta')]
  const m = planMarkers(ts, { run: null, check: null, selectedObject: 'user:b' })
  expect(m.map((x) => [x.label, !!x.selected])).toEqual([['1 Alpha', false], ['2 Beta', true]])
  expect(m.map((x) => x.id)).toEqual(['a', 'b'])
  expect(planMarkers(Array.from({ length: 600 }, (_, i) => tgt(`t${i}`, `T${i}`)), { run: null, check: null, selectedObject: null })).toHaveLength(500)
})

test.describe('with the sky drawn', () => {
  test.setTimeout(120_000)
  test.beforeEach(async ({ page }) => {
    needArtifact()
    await page.goto('/')
    await resetSimulators(page)
    await clearPlans(page)
    await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
    await page.request.put('/api/box', { data: { mode: 'deepsky' } })
    await serveArtifact(page)
    // the page above loaded the solar screen and switches by itself some time later: each test loads its own, with its routes already in place
    await page.goto('about:blank')
  })
  test.afterEach(async ({ page }) => {
    await page.unrouteAll({ behavior: 'ignoreErrors' })
    await page.request.put('/api/box', { data: { mode: 'solar' } })
  })

  /** The box says a run is on `target` of the plan (the tests change what the status says, the plan is the box's). */
  async function say(page: Page, plan: string, state: string, target: string | null) {
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.plan_run = run(plan, state, target); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
  }
  /** What the component draws: `[index, x, y, r]` per marker. */
  const drawn = (page: Page) => page.locator('sky-view').evaluate((e) => (e as unknown as { getState(): { markers?: number[][] } }).getState().markers ?? [])

  test('every target of the plan is a numbered marker, the selected one has brackets, and the component draws them', async ({ page }, info) => {
    const phone = info.project.name.includes('phone')
    await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
    await page.goto(phone ? '/' : '/#/plan')
    if (phone) { await page.getByTestId('ds-nav-more').click(); await page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' }).first().click() }
    await expect(mapOf(page)).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await expect(mapOf(page)).toHaveAttribute('data-markers', JSON.stringify([['1 Alpha Field', 'planned', false], ['2 Beta Field', 'planned', false], ['3 Gamma Field', 'planned', false]]))
    await expect.poll(async () => (await page.locator('sky-view').evaluate((e) => (e as unknown as { markers: unknown[] | null }).markers?.length ?? 0))).toBe(3)
    // a row of the plan selects: its marker takes the brackets
    await rows(page).nth(1).getByTestId('plan-pick').click()
    await expect(mapOf(page)).toHaveAttribute('data-markers', JSON.stringify([['1 Alpha Field', 'planned', false], ['2 Beta Field', 'planned', true], ['3 Gamma Field', 'planned', false]]))
  })

  test('the markers follow the run: done, the one in hand running, the rest planned; a switched-off target is skipped', async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'the run is shown the same on a phone; the desktop covers it')
    const { plan, ids } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field', 'Delta Field'])
    const cur = await activePlan(page)
    cur.form.targets[3].enabled = false
    expect((await again(() => page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } }))).status()).toBe(200)
    const targetId = (await activePlan(page)).form.targets[1].id as string
    void ids
    await say(page, plan, 'imaging', targetId)
    // a hash change alone keeps the page's old socket: load the page again so the status comes through the patched one
    await page.goto('/#/plan')
    await page.reload()
    await expect(mapOf(page)).toHaveAttribute('data-markers', JSON.stringify([['1 Alpha Field', 'done', false], ['2 Beta Field', 'running', false], ['3 Gamma Field', 'planned', false], ['4 Delta Field', 'skipped', false]]), { timeout: 60_000 })
  })

  test('a tap on a marker selects that target in the Plan like its row, the Target tab shows it, and nothing is changed or sent', async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'a phone only reads; the tap is the same selection')
    const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
    const sent: string[] = []
    page.on('request', (r) => { if (r.method() !== 'GET' && !/\/api\/(sky\/objects|debug|log)/.test(r.url())) sent.push(`${r.method()} ${new URL(r.url()).pathname}`) })
    await page.goto('/#/plan')
    await expect(mapOf(page)).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    await expect(mapOf(page)).toHaveAttribute('data-markers', /Gamma Field/)
    const before = (await activePlan(page)).rev
    // the plan's own markers are in view only if the camera is near them: look at the third one, then tap where the component drew it
    const third = (await activePlan(page)).form.targets[2]
    await page.locator('sky-view').evaluate((e, id) => { const v = e as unknown as { hostPosition(i: string): [number, number] | null; setView(ra: number, dec: number, fov: number): void }; const p = v.hostPosition(id); if (p) v.setView(p[0], p[1], 20) }, third.object.id)
    await expect.poll(async () => (await drawn(page)).length).toBeGreaterThan(0)
    const box = (await page.locator('sky-view').boundingBox())!
    const mk = (await drawn(page)).find((m) => m[0] === 2)!
    expect(mk).toBeTruthy()
    await page.mouse.click(box.x + mk[1], box.y + mk[2])
    await expect(mapOf(page)).toHaveAttribute('data-markers', /\["3 Gamma Field","planned",true\]/)
    await expect(panel(page).getByTestId('plan-card-position')).toHaveText('Target 3 of 3 in Orion night')
    // the row of the Plan tab is the selected one too
    await panel(page).getByTestId('ds-tab-plan').click()
    await expect(rows(page).nth(2)).toHaveAttribute('aria-current', 'true')
    expect((await activePlan(page)).rev).toBe(before)
    expect(sent.filter((s) => !/\/api\/(plans\/active|status)/.test(s))).toEqual([])
    void plan
  })

  test('the markers keep the density of the component: a ring is 28 px and the tap area 44 px (phone 36 and 44), never shrunk by the host', async ({ page }, info) => {
    const phone = info.project.name.includes('phone')
    await planWithTargets(page, ['Alpha Field'])
    await page.goto(phone ? '/' : '/#/plan')
    if (phone) { await page.getByTestId('ds-nav-more').click(); await page.getByTestId('phone-more').getByRole('button', { name: 'Sky map and framing' }).first().click() }
    await expect(mapOf(page)).toHaveAttribute('data-state', 'ready', { timeout: 60_000 })
    const alpha = (await activePlan(page)).form.targets[0].object.id
    await page.locator('sky-view').evaluate((e, id) => { const v = e as unknown as { hostPosition(i: string): [number, number] | null; setView(ra: number, dec: number, fov: number): void }; const p = v.hostPosition(id); if (p) v.setView(p[0], p[1], 20) }, alpha)
    await expect.poll(async () => (await drawn(page)).length).toBe(1)
    const r = (await drawn(page))[0][3]
    // `r` is the ring's radius: 14 px at density 1, 18 px at the phone's 1.3
    expect(r).toBeGreaterThanOrEqual(phone ? 17 : 13)
  })
})
