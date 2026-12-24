import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { activePlan, again, clearPlans, longitudeUnder, planWithTargets } from './plan-target'

// A mosaic (ADR 0092, the screens approved 2026-12-23 in docs/project/deep-sky/mosaic/): framed on Frame, one target on Night with its panels, the run's
// panel on the bar and Monitor, read only on the phone, and light per panel on Review.
const SETUP = 'Mosaic%20scope'

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.put(`/api/optics/setups/${SETUP}`, { data: { focal_length_mm: 400, aperture_mm: 80 } })
  await page.request.post(`/api/optics/setups/${SETUP}/apply`)
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.post('/api/night/plan/stop').catch(() => {})
  await clearPlans(page)
  await page.request.delete(`/api/optics/setups/${SETUP}`).catch(() => {})
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const mosaicOf = async (page: Page) => (await activePlan(page))?.form.targets[0]?.framing?.mosaic ?? null

/** A plan with one target of 3 x 2 panels, stored through the API as Frame would. */
async function mosaicPlan(page: Page) {
  const { plan } = await planWithTargets(page, ['Heart'])
  const doc = await activePlan(page)
  const form = doc.form
  form.targets[0].framing = { angle_deg: 0, mosaic: { columns: 3, rows: 2, overlap_pct: 15 } }
  form.targets[0].blocks = [{ id: '', enabled: true, filter: '', exposure_s: 1, count: 2 }]
  const r = await again(() => page.request.put(`/api/plans/${plan}`, { data: { name: doc.name, form }, headers: { 'If-Match': `"${doc.rev}"` } }))
  expect(r.status()).toBe(200)
  // the page read its plans before these writes
  await page.reload()
}

test('Frame draws the panels, a panel is left out, and Use writes the grid', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'no Frame screen on a phone')
  await page.request.put('/api/site', { data: { latitude: 40, longitude: longitudeUnder(10) } }) // Go to is greyed below the horizon
  await planWithTargets(page, ['Heart'])
  await page.goto('/#/frame')
  await page.getByTestId('frame-as-mosaic').click()
  await expect(page.getByTestId('frame-panel')).toHaveCount(4)
  await page.getByTestId('frame-columns-more').click()
  await expect(page.getByTestId('frame-panel')).toHaveCount(6)
  await expect(page.getByTestId('frame-mosaic-note')).toContainText('6 panels')
  await expect(page.getByTestId('frame-draft')).toBeVisible()
  // the picture is only a draft until Use
  expect(await mosaicOf(page)).toBeNull()
  await page.locator('[data-testid=frame-panel][data-panel=P5]').focus()
  await page.keyboard.press('Enter')
  await page.getByTestId('frame-panel-toggle').click()
  await expect(page.getByTestId('frame-mosaic-note')).toContainText('5 panels')
  await expect(page.getByTestId('frame-mosaic-note')).toContainText('P5')
  await page.getByTestId('frame-use').click()
  await expect.poll(async () => (await mosaicOf(page))?.panels?.filter((p: { enabled: boolean }) => p.enabled).length).toBe(5)
  await expect(page.getByTestId('frame-target').first()).toContainText('mosaic 3 × 2')
  await expect(page.getByTestId('frame-optics')).toContainText('each')
  // Go there now asks for the first panel's own place (an offset from the object), and the box decides
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  const asked: { offset_east_arcmin?: number; offset_north_arcmin?: number }[] = []
  await page.route('**/api/mount/goto', (r) => { asked.push(r.request().postDataJSON()); return r.fulfill({ json: { would: 'refuse', kind: 'limit', reason: 'test', ra_hours: 0, dec_deg: 0, separation_sun_deg: 90, alt_deg: 10 } }) })
  await page.getByTestId('frame-tab').getByRole('button', { name: /Go to/ }).first().click()
  await expect.poll(() => asked.length).toBeGreaterThan(0)
  expect(Math.abs(asked[0].offset_east_arcmin ?? 0)).toBeGreaterThan(1)
  expect(Math.abs(asked[0].offset_north_arcmin ?? 0)).toBeGreaterThan(1)
  // Go there now asks for the chosen panel's place, the box decides
  await page.getByTestId('frame-one').click()
  await page.getByTestId('frame-use').click()
  await expect.poll(async () => await mosaicOf(page)).toBeNull()
})

test('Night has one row for the mosaic, its strip is cut into panels, and Visit is set', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone reads only')
  await mosaicPlan(page)
  await page.goto('/#/sequence')
  await expect(page.getByTestId('night-target')).toHaveCount(1)
  await expect(page.getByTestId('night-mosaic')).toContainText('6 panels')
  await expect(page.getByTestId('night-totals')).toContainText('6 panels')
  await page.getByTestId('night-target-pick').click()
  await expect(page.getByTestId('insp-panels').getByTestId('panel-cell')).toHaveCount(6)
  await page.getByTestId('insp-panels').getByTestId('insp-field-visit').locator('select').selectOption('round_each')
  await expect.poll(async () => (await mosaicOf(page))?.visit).toBe('round_each')
  await page.getByTestId('insp-panel-menu').click()
  await page.getByTestId('insp-panel-toggle').click()
  await expect.poll(async () => (await mosaicOf(page))?.panels?.filter((p: { enabled: boolean }) => !p.enabled).length).toBe(1)
})

const jpg = Buffer.from('/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////wgALCAABAAEBAREA/8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABPxA=', 'base64')

/** A run at panel P4 of the stored plan: the simulators' own night cannot be waited for, so the status is overlaid (the box's run of a mosaic is tested in Rust). */
async function atPanel(page: Page, capture = 'sequence') {
  const doc = await activePlan(page)
  const target = doc.form.targets[0]
  const panel = target.framing.mosaic.panels.find((p: { seq: number }) => p.seq === 4)
  const run = { run_id: 'run-1', plan_id: doc.id, plan_name: doc.name, state: 'imaging', target_index: 4, targets_total: 6, target_id: `${target.id}-${panel.id}`, target_name: 'Heart P4', panel: { id: panel.id, label: 'P4', n: 4, of: 6 }, message: 'Taking the frames of Heart P4', message_key: 'run.imaging', message_params: { target: 'Heart P4' }, started_unix: Math.floor(Date.now() / 1000) - 600, ended_unix: null }
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        s.plan_run = run
        s.filter_plan = { phase: 'running', message: '', step: 1, steps_total: 1, round: 1, rounds: 1, filter: null, frames_done: 1, frames_total: 2, started_unix: run.started_unix, ended_unix: null }
        s.capture = { ...s.capture, state: capture, done: 1, total: 2 }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
  return { doc, target, panel }
}

test('a run says its panel, and Skip panel asks and sends next_panel; the phone shows the grid to read only', async ({ page }, info) => {
  await mosaicPlan(page)
  await atPanel(page)
  await page.reload()
  const sent: Record<string, unknown>[] = []
  await page.route('**/api/run/run-1/skip', (r) => { sent.push(r.request().postDataJSON()); return r.fulfill({ json: {} }) })
  if (info.project.name.includes('phone')) {
    await page.goto('/')
    await expect(page.getByTestId('run-panel')).toContainText('P4 of 6')
    await page.getByTestId('run-skip-panel').click()
    await page.getByTestId('run-skip-panel-confirm').click()
    await page.getByTestId('ds-nav-run').click()
    await expect(page.getByTestId('phone-panels').getByTestId('panel-cell')).toHaveCount(6)
    await expect(page.getByTestId('phone-panels').getByRole('button')).toHaveCount(0)
  } else {
    await page.goto('/#/monitor')
    await expect(page.getByTestId('ds-panel-chip')).toContainText('P4 of 6')
    await expect(page.getByTestId('mon-tonight').getByTestId('panel-cell')).toHaveCount(6)
    await expect(page.getByTestId('ds-foot-text')).toContainText('1 Heart · P4 of 6')
    await page.getByTestId('runbar-skip-panel').click()
    await page.getByTestId('runbar-skip-panel-confirm').click()
  }
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toMatchObject({ confirm: true, to: 'next_panel' })
})

test('Review draws the layout and the light of each panel, and a panel chooses its frames', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the layout is checked on the wide screen')
  await mosaicPlan(page)
  const doc = await activePlan(page)
  const target = doc.form.targets[0]
  const panels: { id: string; seq: number }[] = [...target.framing.mosaic.panels].sort((a, b) => a.seq - b.seq)
  const started = new Date().toISOString() // tonight: an hour ago is the night before, from noon to one
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/progress/, (r) => r.fulfill({ json: { plan_id: doc.id, targets: [{ id: target.id, object_id: target.object.id, name: 'Heart', goal_h: {}, nights: [{ run_id: 'run-1', started, kept_s: { '': 4 } }], panels: panels.map((p) => ({ id: p.id, label: `P${p.seq}`, enabled: true, kept_s: p.seq <= 2 ? { '': 2 } : {}, done: p.seq <= 2 })) }] } }))
  const frames = [1, 2, 3, 4].map((n) => ({ n, file: `d/f${n}.fits`, node: `${target.id}-${panels[n <= 2 ? 0 : 1].id}.x.expose`, panel_id: panels[n <= 2 ? 0 : 1].id, filter: '', t: started.slice(0, 19), exposure_s: 1, temp_c: null, hfr_px: 2, stars: 100 + n, left_out: null, put_back: false, size: 10 }))
  await page.route(/\/api\/run\/run-1\/frames$/, (r) => r.fulfill({ json: { run_id: 'run-1', targets: panels.map((p) => ({ id: `${target.id}-${p.id}`, object_id: target.object.id, name: 'Heart' })), frames, pending: 0 } }))
  await page.route(/\/api\/run\/run-1\/frames\/\d+\/thumb\.jpg/, (r) => r.fulfill({ status: 200, contentType: 'image/jpeg', body: jpg }))
  await page.reload()
  await page.goto('/#/review')
  await expect(page.getByTestId('ds-review-panel')).toHaveCount(6)
  await expect(page.getByTestId('ds-review-panel-row')).toHaveCount(6)
  await page.getByTestId('ds-review-panel-row').first().click()
  await expect(page.getByTestId('ds-review-counts')).toContainText('2')
  await expect(page.locator('[data-testid=ds-review-panel][data-panel=P1]')).toHaveAttribute('data-chosen', '')
})

test('Logs cuts the night lane into the panels, taken and planned', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'no timeline on a phone')
  await mosaicPlan(page)
  const doc = await activePlan(page)
  const target = doc.form.targets[0]
  const panels: { id: string; seq: number }[] = [...target.framing.mosaic.panels].sort((a, b) => a.seq - b.seq)
  // one fixed night on the page's own clock: the events, the frames and the model night are all of it
  const at = (h: number, m: number) => new Date(2026, 5, 20, h, m)
  await page.clock.setFixedTime(at(23, 0))
  const events = [{ seq: 1, t: at(22, 0).toISOString(), event: 'goto', severity: 'info' }]
  await page.route(/\/api\/events(\?|$)/, (r) => r.fulfill({ json: { head: 1, events } }))
  const frames = [0, 1].map((i) => ({ n: i + 1, node: `${target.id}-${panels[i].id}.blk_1.expose`, panel: `P${i + 1}`, filter: 'Ha', t: at(22, 10 + 10 * i).toISOString(), exposure_s: 300, temp_c: null, hfr_px: 2, stars: 100, guide_rms_arcsec: null }))
  await page.route(/\/api\/run\/run-1\/frames$/, (r) => r.fulfill({ json: { run_id: 'run-1', targets: [], frames, pending: 0 } }))
  const when = (d: Date) => ({ t: d.getTime() / 1000, t_local: d.toISOString().slice(0, 19) })
  const planned = [2, 3].map((i) => ({ id: `${target.id}-${panels[i].id}`, number: 1, status: 'imaged', reason: null, start: when(at(23, 10 + 20 * (i - 2))), end: when(at(23, 30 + 20 * (i - 2))), frames_done: 0, frames_total: 2 }))
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, (r) => r.fulfill({ json: { plan_id: doc.id, rev: doc.rev, blocking: [], warnings: [], targets: planned, timeline: [], totals: {}, sky_checked: true } }))
  await atPanel(page, 'idle')
  await page.goto('/#/logs')
  await page.reload()
  const taken = page.getByTestId('logs-block')
  await expect(taken).toHaveText(['1 Heart · P1 · Ha', 'P2 · Ha'])
  await expect(taken.first()).toHaveAttribute('data-cut', 'first')
  await expect(taken.last()).toHaveAttribute('data-cut', 'last')
  await expect(page.getByTestId('logs-planned')).toHaveText([/1 Heart.*P3/, 'P4'])
})
