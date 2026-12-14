import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Issue 429: after a burst that is stacked from memory the bar said "Stopping: writing 0 frames" for a minute and a half. The status is
// mocked here (the real stack takes seconds on the simulators): the camera is flushing with nothing queued and one burst being stacked.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

type Patch = (s: any) => void

/** Every status the page receives is passed through `patch`, which the test may change between checks. */
async function mockStatus(page: Page, patch: { v: Patch }) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch.v(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

const stacking = (left: number | null): Patch => (s) => {
  s.capture.state = 'flushing'; s.capture.stopping = null; s.capture.buffer_queued = 0; s.capture.buffer_capacity = 2008
  s.capture.burst = 1; s.capture.disk_mb_s = 35
  s.after_burst = { ...(s.after_burst ?? {}), mode: 'video_stack', stacker_connected: true, stacking: 1, stack_left_s: left }
}

for (const width of [320, 360, 412]) {
  test(`a stack from memory is named in the bar with the time left, at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    const patch = { v: stacking(40) }
    await mockStatus(page, patch)
    await page.goto('/')
    const bar = page.locator('.recbar')
    await expect(bar).toContainText('Stacking burst 1 from memory')
    await expect(bar).toContainText('about 40 s left')
    await expect(bar).not.toContainText('writing 0 frames')
    await expect(bar).not.toContainText('Stopping')
    await expect(bar).not.toContainText('safe to unplug')
    await expect(bar).toContainText('wait before unplugging')
    // no estimate yet: no countdown, still the words
    patch.v = stacking(null)
    await expect(bar).toContainText('Stacking burst 1 from memory')
    await expect(bar).not.toContainText('left')
    // over the estimate: it says so instead of 0 s
    patch.v = stacking(0)
    await expect(bar).toContainText('finishing up')
    // the bar does not push the page sideways
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)
    expect(overflow).toBeLessThanOrEqual(0)
    const box = await bar.boundingBox()
    expect(box!.x + box!.width).toBeLessThanOrEqual(width + 0.5)
  })
}

test('frames still queued are "writing N frames", and an empty queue with nothing else is "finishing the files"', async ({ page }) => {
  const patch = { v: ((s: any) => { s.capture.state = 'flushing'; s.capture.stopping = null; s.capture.buffer_queued = 120; s.after_burst = { ...(s.after_burst ?? {}), stacking: 0 } }) as Patch }
  await mockStatus(page, patch)
  await page.goto('/')
  const bar = page.locator('.recbar')
  await expect(bar).toContainText('Saving: writing 120 frames')
  await expect(bar).toContainText('safe to unplug when this is done')
  patch.v = (s) => { s.capture.state = 'flushing'; s.capture.stopping = null; s.capture.buffer_queued = 0; s.after_burst = { ...(s.after_burst ?? {}), stacking: 0 } }
  await expect(bar).toContainText('finishing the files')
  await expect(bar).not.toContainText('writing 0')
})

test('the buffer card says stacking from memory, not flushing, and hides a stale disk rate', async ({ page }, info) => {
  test.skip(info.project.name === 'phone', 'the buffer widget is off on a phone')
  const patch = { v: stacking(40) }
  await mockStatus(page, patch)
  await page.goto('/')
  const card = page.locator('.hud-w', { has: page.getByLabel('RAM buffer in use') })
  await expect(card).toContainText('stacking from memory')
  await expect(card).not.toContainText('flushing')
  await expect(card).not.toContainText('MB/s to storage')
})

test('the plan line names the buffer the recording will really get, from the memory the server reports', async ({ page }) => {
  const patch = { v: ((s: any) => { s.memory = { ...(s.memory ?? {}), buffer_ceiling_mb: 100 }; s.capture.buffer_mb = 1024 }) as Patch }
  await mockStatus(page, patch)
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.locator('.rec-row', { hasText: 'How much and how often' }).click()
  await page.getByLabel('Frames', { exact: true }).fill('5000')
  await page.getByRole('dialog').getByRole('button', { name: 'Done' }).click()
  const st = await (await page.request.get('/api/status')).json()
  const frameBytes = st.camera.width * st.camera.height * (st.camera.bits / 8)
  const text = await page.locator('.rec-summary').innerText()
  const m = text.match(/Larger than the RAM buffer \((\d+) frames\)/)
  expect(m, text).not.toBeNull()
  // 100 MB of free-memory ceiling, not the 1024 MB setting
  expect(Number(m![1])).toBe(Math.floor((100 * 1048576) / frameBytes))
})
