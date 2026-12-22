import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// Monitor as designed (cohesion review K8, mockup 01-monitor): while a run goes the picture carries chips (target, last frame, HFR, stars), the run bar has its
// badge, the chips say when the run ends (there is no Run state card), and Image history is the HFR line with its caption (the table of every frame is Review's). The run is the test's own (a status
// overlay and a stubbed frames route): a real run needs a night.
const NOW = 1_800_000_000
const overlay: { on: boolean; nocam?: boolean } = { on: false }
async function patchStatus(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if (overlay.nocam) s.camera = null
        if (overlay.on) {
          s.plan_run = { run_id: 'run-k8', plan_id: 'p', plan_name: 'Winter three', state: 'imaging', target_index: 2, targets_total: 3, target_id: 't2', target_name: 'M 42', message: 'Taking the frames of M 42', message_key: 'run.imaging', message_params: { target: 'M 42' }, started_unix: NOW - 600, ended_unix: null }
          s.filter_plan = { phase: 'running', message: '', step: 1, steps_total: 1, round: 1, rounds: 1, filter: 'L', frames_done: 2, frames_total: 40, started_unix: NOW - 600, ended_unix: null, ends_at_unix: NOW + 3600 }
        }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}
const frame = (i: number) => ({ file: `f${i}.fits`, node: 'n', filter: 'L', t: '2026-12-21T23:2' + i + ':00Z', exposure_s: 60, temp_c: -10, hfr_px: 2.1 + i / 10, fwhm_px: 3, stars: 410 + i, guide_rms_arcsec: 0.6 })

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  overlay.on = false; overlay.nocam = false
})
test.afterEach(async ({ page }) => { overlay.on = false; await page.request.put('/api/box', { data: { mode: 'solar' } }) })

test('a run puts its target, last frame, stars and end on the Monitor, and Image history is the line', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the picture and the status only')
  await page.route(/\/api\/run\/run-k8\/frames/, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ run_id: 'run-k8', frames: [frame(1), frame(2)], pending: 0 }) }))
  await patchStatus(page)
  overlay.on = true
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  const chips = page.getByTestId('ds-run-chips')
  await expect(chips.locator('[data-chip=target]')).toHaveText('2 · M 42')
  await expect(chips.locator('[data-chip=frame]')).toHaveText('Frame 2 · L · 60 s')
  await expect(chips.locator('[data-chip=hfr]')).toHaveText('HFR 2.3 px')
  await expect(chips.locator('[data-chip=stars]')).toHaveText('412 stars')
  await expect(chips.locator('[data-chip=progress]')).toHaveText('frame 2 of 40')
  await expect(chips.locator('[data-chip=ends]')).toContainText('Ends')
  await expect(page.getByTestId('runbar-badge')).toHaveText('Running')
  await page.getByTestId('runbar-details').click()
  await expect(page.getByTestId('run-details').getByTestId('plan-run-target')).toHaveText('Target 2 of 3: M 42')
  await page.getByTestId('run-details-close').click()
  await expect(page.getByTestId('run-details')).toHaveCount(0)
  const h = page.locator('[data-panel="ds.image_history"]')
  await expect(h.getByTestId('ds-history-caption')).toHaveText('HFR of the last 2 frames')
  await expect(h.getByTestId('ds-history-graph')).toBeVisible()
  await expect(h.getByTestId('ds-history-table')).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('nothing running: no chips, the run bar has its badge', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the picture and the status only')
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  await expect(page.getByTestId('runbar-badge')).toHaveText(/^(Ready|Cannot start)$/)
  await expect(page.getByTestId('ds-run-chips')).toHaveCount(0)
})

test('a plan run cannot be paused: the button says why, and More has Park, which asks first', async ({ page }, info) => {
  const phone = info.project.name.includes('phone')
  const parks: string[] = []
  await page.route(/\/api\/mount\/park$/, (route) => { parks.push(route.request().method()); return route.fulfill({ status: 200, contentType: 'application/json', body: '{}' }) })
  await patchStatus(page)
  overlay.on = true
  await page.goto(phone ? '/#/glance' : '/#/monitor')
  const bar = phone ? page.getByTestId('ds-run') : page.getByTestId('runbar')
  await expect(bar.getByTestId('ds-pause')).toBeDisabled()
  await expect(bar.getByTestId('ds-pause-why')).toHaveText('Not in a plan run')
  await expect(bar.getByTestId('ds-pause')).toHaveAttribute('title', /cannot be paused/)
  if (phone) return // the phone's Glance card has the rescue set only
  await bar.getByTestId('runbar-more').click()
  await bar.getByTestId('runbar-park').click()
  await expect(bar.getByTestId('runbar-park-ask')).toBeVisible()
  expect(parks).toEqual([])
  await bar.getByTestId('runbar-park-confirm').click()
  await expect.poll(() => parks).toEqual(['POST'])
})

test('with no camera the Live view says what to do and a button opens Equipment (no promise for later)', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the picture and the status only')
  await patchStatus(page)
  overlay.nocam = true
  await page.goto('/#/monitor')
  const empty = page.getByText('No camera is connected. Connect it in Equipment.')
  await expect(empty).toBeVisible()
  await expect(page.getByText(/coming soon/i)).toHaveCount(0)
  await page.getByRole('button', { name: 'Open Equipment' }).click()
  await expect(page).toHaveURL(/#\/equipment$/)
})

// Monitor C (decided 2026-12-19) and no Run state card: the picture follows the run, the switch for Focus assist, ONE test bar on the picture while nothing
// runs, no Video or Still, and one filled button (the run bar's). A phone shows the picture only, and keeps its rescue card on Glance.
for (const size of [{ name: 'iPad landscape', width: 1180, height: 820 }, { name: 'iPad portrait', width: 820, height: 1180 }, { name: 'desktop', width: 1440, height: 900 }]) {
  test(`${size.name}: the mode switch and the test bar are on the picture, with one primary and no Run state card`, async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'the phone has its own test')
    await page.setViewportSize({ width: size.width, height: size.height })
    await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
    await page.goto('/#/monitor')
    const live = page.locator('[data-panel="ds.live_view"]')
    const stage = live.locator('.lv-stage')
    await expect(stage.getByRole('radio', { name: 'Follows the run' })).toBeChecked()
    await expect(stage.getByRole('radio', { name: 'Focus assist' })).toBeVisible()
    await expect(live.getByRole('radio', { name: /Video|Still/ })).toHaveCount(0)
    await expect(live).not.toContainText('2 ms')
    await expect(page.locator('[data-panel="ds.run_state"]')).toHaveCount(0)
    const bar = stage.getByTestId('ds-testbar')
    await expect(bar).toBeVisible()
    // in Video the bar says why and has the way out; then it takes frames
    await expect(bar.getByTestId('ds-expose')).toBeDisabled()
    await expect(bar.locator('#ds-test-why')).toContainText('Still')
    await bar.getByTestId('switch-to-still').click()
    await expect(bar.getByTestId('ds-expose')).toBeEnabled()
    await expect(bar.getByTestId('ds-expose')).toHaveText('Take one')
    await expect(bar.getByTestId('ds-save-frames')).toHaveText('Take 10 frames')
    // the only filled button is the run bar's
    await expect(page.locator('.ws [data-panel] button.primary')).toHaveCount(0)
    await stage.getByTestId('ds-view-button').click()
    await expect(stage.getByTestId('ds-view-tools')).toBeVisible()
    expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
    await page.goto('/#/sequence')
    await expect(page.locator('[data-panel="ds.sequence_tree"]')).toBeVisible()
    await expect(page.locator('[data-panel="ds.run_state"]')).toHaveCount(0)
    await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  })
}

test('a phone shows the picture only, and its rescue card stays on Glance', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone project only')
  await page.goto('/#/glance')
  await expect(page.getByTestId('phone-status')).toBeVisible()
  await expect(page.getByTestId('ds-run').getByTestId('ds-stop-motion')).toBeEnabled()
  await page.getByTestId('ds-nav-live').click()
  await expect(page.locator('[data-panel="ds.live_view"] .ds-picture')).toBeVisible()
  await expect(page.getByTestId('ds-testbar')).toHaveCount(0)
  await expect(page.getByTestId('ds-fa-toggle')).toHaveCount(0)
})
