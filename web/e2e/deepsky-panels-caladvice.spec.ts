import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { listView } from './equipment-list'

// PHD2's advice about the star guider's calibration (plan stage 3, mockup M2): one line in the Monitor's Guiding card, the advice box in the guide camera's
// Inspector with "What to do", "Calibrate again" and "Keep it", and the one-time notice that guiding now uses the new settings. The server's side (the
// checks, the event, the notice, the migration) is the Rust engine tests; here the status is played back with the advice put into it.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const guideCard = (page: Page) => page.locator('[data-panel="ds.guiding"]')
const inspector = (page: Page) => page.locator('[data-panel="ds.device_inspector"] [data-device="guide_camera"]')

type Alert = { code: string; params: Record<string, string>; details: string } | null

const CAL = { at_unix: 1_798_000_000, side: 'west', restored: false, turned_over: false, ra_angle_deg: 102, dec_angle_deg: 178, ra_rate_px_s: 7.9, dec_rate_px_s: 7.4, dec_deg: 32, ra_steps: 9, dec_steps: 8 }

async function withCalibration(page: Page, alert: Alert, notices: unknown[] = []) {
  const patch = (s: any) => { // eslint-disable-line @typescript-eslint/no-explicit-any
    if (s.guide) s.guide = { ...s.guide, calibrated: true, calibration: { ...CAL, alert } }
    if (notices.length) s.notices = [...(s.notices ?? []), ...notices]
  }
  await page.route('**/api/status', async (route) => {
    const response = await route.fetch()
    const s = await response.json()
    patch(s)
    await route.fulfill({ response, json: s })
  })
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

test.beforeEach(async ({ page }) => {
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  const list = await (await page.request.get('/api/guide-camera/list')).json()
  const sim = list.find((d: { driver: string }) => d.driver === 'simulator-guide')
  await page.request.post('/api/guide-camera/connect', { data: { driver: sim.driver, id: sim.id } })
  await expect.poll(async () => (await status(page)).guide_camera?.connected).toBe(true)
  await page.request.put('/api/guide-camera/settings', { data: { focal_mm: 400, pixel_um: 4.5 } })
  // Calibrate again is open only with the mount tracking
  await page.request.post('/api/mount/tracking', { data: { enabled: true } })
  await expect.poll(async () => (await status(page)).mount?.tracking).toBe(true)
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/guide-camera/disconnect')
  await page.request.post('/api/notices/ack')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const square: Alert = { code: 'square', params: { deg: '14' }, details: 'Non-orthogonality = 14.000' }

test('the advice is one line in the Guiding card, in full in the Inspector, and Keep it closes the box but not the line', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows status only')
  await withCalibration(page, square)
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  await page.reload()
  const line = guideCard(page).getByTestId('ds-guide-advice')
  await expect(line).toContainText('Axes 14° from square.')
  await expect(line).toContainText('Guiding works; this is advice.')
  // a shape and a word, not the colour alone
  await expect(line.locator('svg.t-warn')).toBeVisible()
  // What to do opens the guide camera's Inspector at the advice
  await line.getByTestId('ds-guide-advice-open').click()
  await expect(page).toHaveURL(/#\/equipment/)
  const box = inspector(page).getByTestId('eq-guide-advice')
  await expect(box).toContainText('Axes 14° from square')
  await expect(box).toContainText('RA and Dec should move the star at right angles. 14° off')
  await expect(box).toContainText('What to do: Calibrate again. If it stays, measure the Dec backlash with the Guiding Assistant.')
  // the calibration's numbers are beside it
  const cal = inspector(page).getByTestId('eq-guide-cal')
  await expect(cal).toContainText('9 steps')
  await expect(cal).toContainText('RA 102°, Dec 14° from square')
  // Calibrate again is a plain button that asks for a calibration
  let asked = 0
  await page.route('**/api/guide/calibrate', async (r) => { asked++; await r.fulfill({ json: {} }) })
  await expect(box.getByTestId('eq-guide-advice-calibrate')).toBeEnabled()
  await box.getByTestId('eq-guide-advice-calibrate').click()
  await expect.poll(() => asked).toBe(1)
  // Keep it closes the box, for good for this calibration, and the line stays with the calibration
  await box.getByTestId('eq-guide-advice-keep').click()
  await expect(box).toHaveCount(0)
  await page.reload()
  await page.getByTestId('eq-row-guide_camera').click()
  await expect(inspector(page).getByTestId('eq-guide-cal')).toBeVisible()
  await expect(inspector(page).getByTestId('eq-guide-advice')).toHaveCount(0)
  await page.goto('/#/monitor')
  await expect(guideCard(page).getByTestId('ds-guide-advice')).toContainText('Axes 14° from square.')
})

test('each of the five pieces of advice reads in words, and a calibration with none shows no line', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows status only')
  await page.setViewportSize({ width: 1440, height: 900 })
  const cases: [Alert, string][] = [
    [{ code: 'steps', params: { ra: '3', dec: '10' }, details: '' }, 'Few calibration steps (RA 3, Dec 10): the rates are rough.'],
    [square, 'Axes 14° from square.'],
    [{ code: 'ratio', params: { dec: '+32', expected: '0.85', actual: '0.64', pct: '25' }, details: '' }, 'RA rate off by 25 % for this declination.'],
    [{ code: 'changed', params: { pct: '27' }, details: '' }, 'Dec rate 27 % away from the last calibration.'],
    [{ code: 'high', params: { dec: '+68' }, details: '' }, 'Calibrated at Dec +68°: calibrate again nearer the equator.'],
  ]
  for (const [alert, text] of cases) {
    await page.unroute('**/api/status')
    await withCalibration(page, alert)
    await page.goto('/#/monitor')
    await page.reload()
    await expect(guideCard(page).getByTestId('ds-guide-advice')).toContainText(text)
  }
  await page.unroute('**/api/status')
  await withCalibration(page, null)
  await page.reload()
  await expect(guideCard(page).getByTestId('ds-guide-calibrate')).toBeVisible()
  await expect(guideCard(page).getByTestId('ds-guide-advice')).toHaveCount(0)
})

test('the one-time notice that guiding now uses PHD2 settings says what changed in the status bar', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the status bar is checked on the desktop')
  const n = { id: 9001, level: 'info', text: "Guiding now uses the new settings: Dec aggressiveness 100 %, largest move a frame 10 px. Your own values were kept.", key: 'notice.guide.settings_migrated_both', params: { dec: '100', max: '10' }, at: '20:00:00', acked: false }
  await withCalibration(page, null, [n])
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  await page.reload()
  const bar = page.locator('.sbar')
  await expect(bar).toContainText("Guiding now uses the new settings: Dec aggressiveness 100 %, largest move a frame 10 px. Your own values were kept.")
  // it is a line like any other in the status bar: it has Dismiss (what Dismiss does is the bar's own test)
  await expect(bar.getByRole('button', { name: 'Dismiss' })).toBeVisible()
})
