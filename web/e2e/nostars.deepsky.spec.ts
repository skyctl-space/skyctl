import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// A run whose last frames show no stars (cloud, dew, a cap on, a lost target) says so, calmly: one line in the status bar on every screen and, on a phone, a
// problem on the status card with what to do. It stops nothing, and it goes by itself when the stars are back. The box's own judgement (`runsignals::no_stars`) is
// tested in Rust; here the page is checked against a status the test makes the box say.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => { await page.request.put('/api/box', { data: { mode: 'solar' } }) })

const NOW = 1_800_000_000
let alert: object | null = null
async function patchStatus(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        s.plan_run = {
          run_id: 'run-ns', plan_id: 'p', plan_name: 'Orion night', state: 'imaging', target_index: 1, targets_total: 1, target_id: 't1', target_name: 'Beta Field',
          message: 'Taking the frames of Beta Field', message_key: 'run.imaging', message_params: { target: 'Beta Field' }, started_unix: NOW - 600, ended_unix: null,
          ...(alert ? { no_stars: alert } : {}),
        }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}
const noStars = (frames: number) => ({
  frames, earlier_stars: 40, message_key: 'night.no_stars_run', message_params: { frames: String(frames), earlier: '40' },
  message: `The last ${frames} frames show almost no stars (the earlier ones showed about 40). Cloud, dew, a cap left on or a lost target can do this. The run goes on and nothing was moved: look at the sky and the frame, then Pause or carry on.`,
})

test('the status bar says it in one calm line and the run goes on; it clears when the stars are back', async ({ page }, info) => {
  await patchStatus(page)
  alert = null
  await page.goto('/')
  const bar = page.locator('button.sbar-btn')
  await expect(bar).toBeVisible()
  await expect(bar).not.toHaveAttribute('aria-label', /No stars in the last/)
  alert = noStars(6)
  await expect(bar).toHaveAttribute('aria-label', /No stars in the last 6 frames: look at the sky/)
  // the run is still running: nothing was stopped
  expect((await (await page.request.get('/api/status')).json()).capture).toBeTruthy()
  if (info.project.name.includes('phone')) {
    await page.getByTestId('ds-nav-glance').click()
    await expect(page.getByTestId('ps-problems').locator('[data-problem="no_stars"]')).toContainText('Look at the sky')
  }
  alert = null
  await expect(bar).not.toHaveAttribute('aria-label', /No stars in the last/)
  if (info.project.name.includes('phone')) await expect(page.getByTestId('ps-problems').locator('[data-problem="no_stars"]')).toHaveCount(0)
})
