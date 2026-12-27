import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

/** Rewrites the status the page receives over its WebSocket, to put the stats in a recording the simulators do not make. Call before page.goto. */
async function patchStatus(page: Page, patch: (s: any) => void) { // eslint-disable-line @typescript-eslint/no-explicit-any
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

/** A camera making 17 frames a second of 4 MB frames (68 MB/s) and a drive taking 14 of them, writing now. */
function recording(s: any, state: 'bursts' | 'sequence', queued: number) { // eslint-disable-line @typescript-eslint/no-explicit-any
  s.camera = Object.assign(s.camera ?? {}, { width: 2000, height: 1000, bits: 16, fps: 17 })
  Object.assign(s.capture, { state, phase: 'capturing', next_in_s: null, disk_mb_s: 56, buffer_capacity: 801, buffer_queued: queued, dropped: 0 })
}

test.describe('the stats pill warns about the drive only when frames are at risk', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()).camera?.fps ?? 0), { timeout: 10_000 }).toBeGreaterThan(1)
    // open, so the Disk row is there on a phone and on a wide screen
    await page.addInitScript(() => { for (const k of ['phone', 'wide']) localStorage.setItem(`skyctl.stats.${k}`, JSON.stringify({ on: true, open: true })) })
  })

  test('bursts: a drive slower than the camera while the buffer takes the burst is no warning', async ({ page }) => {
    await patchStatus(page, (s) => recording(s, 'bursts', 398))
    await page.goto('/')
    const disk = page.locator('[data-stat="disk"]')
    await expect(disk).toContainText('14')
    await expect(page.locator('[data-stat="queued"]')).toContainText('398')
    await page.waitForTimeout(2600) // longer than the pill's two seconds
    await expect(disk).not.toHaveClass(/warn/)
    await expect(page.getByTestId('stats')).not.toHaveClass(/behind/)
  })

  test('bursts: a nearly full buffer warns', async ({ page }) => {
    await patchStatus(page, (s) => recording(s, 'bursts', 760))
    await page.goto('/')
    await expect(page.locator('[data-stat="disk"]')).toHaveClass(/warn/, { timeout: 8000 })
  })

  test('a continuous recording with a slow drive and frames piling up warns', async ({ page }) => {
    await patchStatus(page, (s) => recording(s, 'sequence', 398))
    await page.goto('/')
    await expect(page.locator('[data-stat="disk"]')).toHaveClass(/warn/, { timeout: 8000 })
  })
})
