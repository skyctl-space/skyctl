import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// Monitor as designed (cohesion review K8, mockup 01-monitor): while a run goes the picture carries chips (target, last frame, HFR, stars), the Run card has its
// badge and when the run ends, and Image history is the HFR line with its caption (the table of every frame is Review's). The run is the test's own (a status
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
  await expect(page.getByTestId('run-badge')).toHaveText('Running')
  await expect(page.getByTestId('run-ends')).toBeVisible()
  const h = page.locator('[data-panel="ds.image_history"]')
  await expect(h.getByTestId('ds-history-caption')).toHaveText('HFR of the last 2 frames')
  await expect(h.getByTestId('ds-history-graph')).toBeVisible()
  await expect(h.getByTestId('ds-history-table')).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('nothing running: no chips, the Run card has its badge', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the picture and the status only')
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  await expect(page.getByTestId('run-badge')).toHaveText(/^(Ready|Cannot start)$/)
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
=======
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
>>>>>>> 3183e7ac (Deep sky first screens: Night opens on the target cards, Frame on the plan's target, no promises for later)
})
