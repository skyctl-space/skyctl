import { Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
const OUT = '/private/tmp/claude-501/s/244812715380/scratchpad/darks/shots'
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
for (const [tag, size] of [['phone', { width: 390, height: 844 }], ['desktop', { width: 1180, height: 820 }]] as const) {
  test(`shots ${tag}`, async ({ page }) => {
    await page.setViewportSize(size)
    await resetSimulators(page)
    await put(page, '/camera/control', { id: 'gain', value: tag === 'phone' ? 331 : 251 })
    await put(page, '/camera/control', { id: 'exposure_us', value: 1230 })
    await put(page, '/ui', { key: 'capture.kind', value: 'prominence' })
    await put(page, '/ui', { key: 'capture.promvid_factor', value: '8' })
    await put(page, '/ui', { key: 'capture.dark_frames', value: null })
    await post(page, '/capture/darks', { series: [{ exposure_us: 1230, frames: 3 }] })
    await page.waitForTimeout(3000)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await page.screenshot({ path: `${OUT}/${tag}-record.png` })
    await page.locator('.rec-row', { hasText: 'Darks and flats' }).click()
    const dlg = page.getByRole('dialog', { name: 'Darks and flats' })
    await dlg.locator('[data-testid="lane-darks"]').waitFor()
    await dlg.locator('[data-step="dark"]').scrollIntoViewIfNeeded()
    await page.screenshot({ path: `${OUT}/${tag}-step.png` })
    await dlg.locator('[data-step="dark"] .cb-take').click()
    await dlg.getByTestId('take-series').scrollIntoViewIfNeeded()
    await dlg.getByTestId('series-total').scrollIntoViewIfNeeded()
    await page.screenshot({ path: `${OUT}/${tag}-take.png` })
    await post(page, '/capture/darks', { series: [{ exposure_us: 200, frames: 3 }, { exposure_us: 100000, frames: 200 }, { exposure_us: 10000, gain: 200, frames: 100 }] })
    await dlg.getByTestId('run-dark-series').waitFor()
    await page.waitForTimeout(1500)
    await dlg.locator('[data-step="dark"]').scrollIntoViewIfNeeded()
    await page.screenshot({ path: `${OUT}/${tag}-running.png` })
    await stopCapture(page)
    // recording with one message
    const fine = { match: 'exact', differs: [], problem: null, exposure_us: 1230 }
    const lanes = [{ lane: 'disc', exposure_us: 1230, gain: 100, dark: fine, flat: fine }, { lane: 'prominence', exposure_us: 9840, gain: 100, dark: { match: 'nearest', differs: ['exposure'], problem: 'differs', exposure_us: 1230 }, flat: fine }]
    const patch = (s: any) => { s.calibration = { lanes } } // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.route('**/api/status', async (route) => { const r = await route.fetch(); const s = await r.json(); patch(s); await route.fulfill({ response: r, json: s }) })
    await page.routeWebSocket(/\/api\/ws/, (ws) => { const server = ws.connectToServer(); server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } }); ws.onMessage((m) => server.send(m)) })
    await post(page, '/capture/lanes', { kind: 'prominence', lanes: [{ name: 'disc', exposure_us: 1230, frames: 200 }, { name: 'prominence', exposure_us: 9840, frames: 200 }] })
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await page.getByTestId('lane-stacks').scrollIntoViewIfNeeded()
    await page.locator('.sbar-btn').click()
    await page.screenshot({ path: `${OUT}/${tag}-recording.png` })
    await stopCapture(page)
    await put(page, '/ui', { key: 'capture.kind', value: 'plain' })
  })
}
