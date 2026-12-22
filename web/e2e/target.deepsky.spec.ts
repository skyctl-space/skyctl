import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { openColumn } from './column'
import { activePlan, cardFor, clearPlans, makeObject, planWithTarget } from './plan-target'

// The explicit target (U1 of docs/project/deep-sky/plan-workspace.md): Use as target and Add to plan on the object's card, the target the Inspector,
// Centre on and the flip read, the one-time migration to Plan 1 and the single Solve and Sync. Runs on the deep-sky server against the simulators.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
/** The Sequence with the plan's first target chosen: its Inspector with the Advanced fold open (Centre on, Solve and Sync are in it). */
const form = async (page: Page) => {
  await page.getByTestId('ds-nav-sequence').click()
  await page.getByTestId('night-target-pick').first().click()
  const f = panel(page, 'inspector')
  const d = f.getByTestId('insp-advanced')
  await expect(d).toBeVisible()
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
  return f
}
/** The camera in Still, chosen in the Monitor's test bar. */
const still = async (page: Page) => {
  await page.getByTestId('ds-nav-monitor').click()
  await panel(page, 'live_view').getByRole('radio', { name: 'Still' }).click()
  await expect.poll(async () => (await status(page)).camera.manual_exposure).toBe(true)
}
const sheet = async (page: Page, id: string) => { await page.goto(`/#sky/${encodeURIComponent(id)}`); await expect(page.getByTestId('sky-card')).toBeVisible() }

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Inspector is not on a phone')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.post('/api/night/recentre/stop', { data: {} })
  await stopCapture(page)
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('Use as target makes Plan 1 on first use, looking at another object changes nothing, and Use as target again replaces it, with Undo', async ({ page }) => {
  const a = await makeObject(page, 'Alpha Field'), b = await makeObject(page, 'Beta Field', 83.8, -5.4)
  await cardFor(page, a, 'Alpha Field'); await cardFor(page, b, 'Beta Field')
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect(page.getByTestId('ds-nav-sequence')).toBeVisible()
  await page.getByTestId('ds-nav-sequence').click()
  await expect(page.getByTestId('night-target')).toHaveCount(0)

  await sheet(page, a)
  const sent = page.waitForRequest((r) => /\/api\/plans\/[^/]+\/targets$/.test(r.url()) && r.method() === 'POST')
  await page.getByTestId('plan-use-target').click()
  const req = await sent
  expect(req.postDataJSON()).toEqual({ object_id: a, mode: 'add' })
  await expect(page.getByTestId('plan-ack')).toContainText('Alpha Field is now the target of Plan 1')
  expect((await activePlan(page)).form.targets.map((t: { object: { id: string } }) => t.object.id)).toEqual([a])
  // it is in the plan now: the card shows its place in the plan instead of the two buttons, and the line with Undo stays
  await expect(page.getByTestId('plan-card')).toHaveAttribute('data-in-plan', '')
  await expect(page.getByTestId('plan-use-target')).toHaveCount(0)

  // looking at another object changes nothing
  await sheet(page, b)
  await expect(page.getByTestId('plan-ack')).toHaveCount(0)
  expect((await activePlan(page)).form.targets.map((t: { object: { id: string } }) => t.object.id)).toEqual([a])
  await page.goto('/#/sequence')
  await expect(page.getByTestId('seq-plan-name')).toContainText('Plan 1')
  await expect(page.getByTestId('night-target').first()).toContainText('Alpha Field')
  await expect(page.getByTestId('night-target').first()).toHaveAttribute('data-selected', '')

  // Use as target on B replaces the selected target; Undo puts A back
  await sheet(page, b)
  const sent2 = page.waitForRequest((r) => /\/api\/plans\/[^/]+\/targets$/.test(r.url()) && r.method() === 'POST')
  await page.getByTestId('plan-use-target').click()
  const body = (await sent2).postDataJSON()
  expect(body.object_id).toBe(b)
  expect(body.mode).toBe('replace')
  expect(typeof body.target_id).toBe('string')
  await expect.poll(async () => (await activePlan(page)).form.targets.map((t: { object: { id: string } }) => t.object.id)).toEqual([b])
  await page.getByTestId('plan-undo').click()
  await expect.poll(async () => (await activePlan(page)).form.targets.map((t: { object: { id: string } }) => t.object.id)).toEqual([a])
  await expect(page.getByTestId('plan-ack')).toHaveCount(0)
})

test('Add to plan appends a target and never replaces the target', async ({ page }) => {
  const a = await planWithTarget(page, 'Alpha Field'), b = await makeObject(page, 'Beta Field', 83.8, -5.4)
  await cardFor(page, b, 'Beta Field')
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await sheet(page, b)
  const sent = page.waitForRequest((r) => /\/targets$/.test(r.url()) && r.method() === 'POST')
  await page.getByTestId('plan-add-to-plan').click()
  expect((await sent).postDataJSON()).toEqual({ object_id: b, mode: 'add' })
  await expect(page.getByTestId('plan-ack')).toContainText('Beta Field was added to Plan 1')
  await expect.poll(async () => (await activePlan(page)).form.targets.map((t: { object: { id: string } }) => t.object.id)).toEqual([a, b])
  // the target of the Inspector is still the first
  await page.goto('/#/sequence')
  await expect(page.getByTestId('night-target').first()).toHaveAttribute('data-selected', '')
})

test('the Sun, Moon and planets are not a target: greyed with the reason', async ({ page }) => {
  await cardFor(page, 'body:Mars', 'Mars')
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await sheet(page, 'body:Mars')
  await expect(page.getByTestId('plan-use-target')).toBeDisabled()
  await expect(page.getByTestId('plan-add-to-plan')).toBeDisabled()
  await expect(page.getByTestId('plan-actions')).toContainText('cannot be a target of a plan yet')
})

test('Centre on and the flip use the plan target, not the last object looked at', async ({ page }) => {
  const a = await planWithTarget(page, 'Alpha Field'), b = await makeObject(page, 'Beta Field', 83.8, -5.4)
  await cardFor(page, b, 'Beta Field')
  // the old implicit memory must not be read
  // the simulators have no solver program: the server's status says it is ready
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.solver = { ...(s.solver ?? {}), ready: true }; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
  })
  await page.addInitScript((id) => localStorage.setItem('rf-sky-recents', JSON.stringify([{ id, name: 'Beta Field', kind: 'galaxy' }])), b)
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await sheet(page, b) // looked at, not chosen
  await still(page)
  const f = await form(page)
  await expect(f.getByTestId('ds-centre-ask')).toHaveText('Centre on Alpha Field')
  // Centre on sends the plan target's id, only after the person confirms
  const sent: unknown[] = []
  await page.route('**/api/night/recentre', (r) => { sent.push(r.request().postDataJSON()); return r.fulfill({ status: 200, contentType: 'application/json', body: '{}' }) })
  const centre = f.getByTestId('ds-centre-ask')
  await expect(centre).toBeEnabled()
  await centre.click()
  expect(sent).toEqual([])
  await f.getByTestId('ds-centre-go').click()
  await expect.poll(() => sent).toEqual([{ object_id: a, confirm: true }])
})

test('with no target the Inspector has nothing to centre: the Night says so and the Advanced fold is not there', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('ds-nav-sequence').click()
  await expect(page.getByTestId('seq-empty-targets').or(page.getByTestId('night-strip'))).toBeVisible()
  await expect(panel(page, 'inspector').getByTestId('ds-centre-ask')).toHaveCount(0)
})

test('the first load makes Plan 1 from the old device setting once, with no target, and a second page does not make another', async ({ page, context }) => {
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  // the old setting of this device, as the page had written it
  await page.evaluate(() => new Promise<void>((ok, no) => {
    const r = indexedDB.open('skyctl', 1)
    r.onupgradeneeded = () => r.result.createObjectStore('device')
    r.onsuccess = () => { const tx = r.result.transaction('device', 'readwrite'); tx.objectStore('device').put({ name: null, frames: 40, format: 'fits', filter: '', extra: [], rounds: 2, endDawn: false, minAlt: null, then: 'none', endAt: null, coolerOff: false, flipMin: 5, dither: null }, 'capture-plan'); tx.oncomplete = () => ok(); tx.onerror = () => no(tx.error) }
  }))
  const other = await context.newPage()
  await Promise.all([page.goto('/'), other.goto('/')])
  await expect.poll(async () => ((await (await page.request.get('/api/plans')).json()).plans ?? []).length).toBe(1)
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.reload(); await other.reload()
  await expect(page.getByTestId('deepsky')).toBeVisible()
  const list = await (await page.request.get('/api/plans')).json()
  expect(list.plans).toHaveLength(1)
  expect(list.plans[0].name).toBe('Plan 1')
  expect(list.plans[0].targets).toBe(0)
  expect(list.active).toBe(list.plans[0].id)
  await page.getByTestId('ds-nav-sequence').click()
  await expect(page.getByTestId('night-target')).toHaveCount(0)
  await other.close()
})

test('a box with no old setting makes no plan until Use as target', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('ds-nav-sequence').click()
  await expect(page.getByTestId('night-target')).toHaveCount(0)
  expect(((await (await page.request.get('/api/plans')).json()).plans ?? [])).toHaveLength(0)
})

test('Solve shows a line, and Sync asks first and sends nothing until it is confirmed', async ({ page }) => {
  await planWithTarget(page, 'Alpha Field')
  // the box keeps its last plate solve, and an earlier spec on this server may have left one: this page is told there is none until the test gives it one
  let solved = false
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if (solved) {
          s.solver = { ...(s.solver ?? {}), ready: true }
          s.solve = { phase: 'solved', message: 'Solved', at_unix: Date.now() / 1000, seconds: 3, stars: 40, ra_hours: 0.7123, dec_deg: 41.27, ra_j2000_hours: 0.7, dec_j2000_deg: 41.2, offset_arcmin: 12.3, rotation_deg: 5, scale_arcsec_px: 1.2, synced: false, simulated: true }
          if (s.mount) s.mount = { ...s.mount, can_sync: true, slewing: false, park: 'unparked' }
        } else if ('solve' in s) s.solve = null
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
  })
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await still(page)
  const f = await form(page)
  // Solve and Sync have one home: the Last solve card of Frame (owner, 2026-12-21); the Inspector has none
  await expect(f.getByTestId('ds-solve-sync')).toHaveCount(0)
  await page.getByTestId('ds-nav-frame').click()
  await openColumn(page)
  const box = panel(page, 'last_solve').getByTestId('ds-solve-sync')
  await expect(box).toBeVisible()
  // without a solve there is nothing to sync: greyed, with the reason
  await expect(box.getByTestId('ds-sync-ask')).toBeDisabled()
  const sv = (await status(page)).solver
  if (!sv?.ready) {
    await expect(box.getByTestId('ds-solve')).toBeDisabled()
    await expect(box.locator('[data-why]')).toBeVisible()
  }
  // a solved picture, as the server reports it (the simulators have no solver program)
  const posts: { path: string; body: unknown }[] = []
  await page.route('**/api/solve/sync', (r) => { posts.push({ path: 'sync', body: r.request().postDataJSON() }); return r.fulfill({ status: 200, contentType: 'application/json', body: '{}' }) })
  solved = true
  await page.reload()
  await still(page)
  const f2 = await form(page)
  await page.getByTestId('ds-nav-frame').click()
  await openColumn(page)
  const b = panel(page, 'last_solve').getByTestId('ds-solve-sync')
  await expect(b.getByTestId('ds-solve-result')).toContainText('The picture points at RA')
  await expect(b.getByTestId('ds-solve-result')).toContainText('12.3')
  await b.getByTestId('ds-sync-ask').click()
  await expect(b.getByRole('alertdialog')).toContainText('It moves nothing')
  expect(posts).toEqual([])
  await b.getByRole('button', { name: 'Cancel' }).click()
  expect(posts).toEqual([])
  await b.getByTestId('ds-sync-ask').click()
  await b.getByTestId('ds-sync-go').click()
  await expect.poll(() => posts).toEqual([{ path: 'sync', body: {} }])
})
