import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// "This recording" says what the save mode really does: the drive's speed and "drive too slow" are about the raw stream only;
// a burst stacked from memory is held in the RAM buffer and only the stack reaches the drive.
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

type Patch = { mode: string; drive_mb_s: number; dropped?: number; queued?: number }
const withMode = async (page: Page, p: Patch) => {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if (s.capture) {
          s.capture.drive_mb_s = p.drive_mb_s // far below what the simulator camera makes: the camera outruns the drive
          s.capture.dropped = p.dropped ?? 0
          s.capture.buffer_capacity = 1000
          s.capture.buffer_queued = p.queued ?? 0
        }
        if (s.after_burst) { s.after_burst.mode = p.mode; s.after_burst.stack_s_per_frame = 0.05 }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
  await page.reload()
}
const record = async (page: Page) => {
  await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 600, format: 'ser' } })).ok(), { timeout: 10_000 }).toBe(true)
  await page.getByRole('tab', { name: /^Record/ }).click()
  const card = page.getByTestId('this-recording')
  await expect(card).toBeVisible()
  return card
}
const cells = async (card: import('@playwright/test').Locator) => card.locator('[data-cell]').evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset.cell))

test('raw video: the drive tiles as before, and the verdict needs a filling buffer, not the camera rate alone', async ({ page }) => {
  await page.goto('/')
  await withMode(page, { mode: 'video', drive_mb_s: 1, queued: 0 })
  const card = await record(page)
  expect(await cells(card)).toEqual(['write', 'make', 'buffer', 'dropped', 'free', 'burst'])
  await expect(card).toContainText('Camera makes')
  await expect(card.getByText('drive keeps up')).toBeVisible() // the camera outruns the drive's speed, but nothing is queued and nothing lost
  await expect(card.getByText('drive too slow')).toHaveCount(0)
})

test('raw video: a filling buffer on a slower drive says the drive is too slow', async ({ page }) => {
  await page.goto('/')
  await withMode(page, { mode: 'video', drive_mb_s: 1, queued: 700 })
  const card = await record(page)
  await expect(card.getByText('drive too slow')).toBeVisible()
})

test('stack only: memory and stack tiles, never the drive verdict', async ({ page }) => {
  await page.goto('/')
  await withMode(page, { mode: 'stack_only', drive_mb_s: 1, queued: 700 })
  const card = await record(page)
  expect(await cells(card)).toEqual(['make', 'memory', 'stacking', 'saved', 'free', 'dropped'])
  await expect(card.getByText('Burst in memory')).toBeVisible()
  await expect(card.getByText('Saved per burst')).toBeVisible()
  await expect(card.getByText('memory is tight')).toBeVisible()
  await expect(card.getByText(/drive too slow|drive keeps up/)).toHaveCount(0)
  await expect(card.getByText('Writing')).toHaveCount(0)
})

test('video and stack: two labelled groups, the drive verdict in the video one only', async ({ page }) => {
  await page.goto('/')
  await withMode(page, { mode: 'video_stack', drive_mb_s: 1, queued: 700 })
  const card = await record(page)
  const video = card.locator('[data-cell-group="video"]')
  const stack = card.locator('[data-cell-group="stack"]')
  await expect(video).toContainText('Video (raw frames)')
  await expect(stack).toContainText('Stack')
  await expect(video.getByText('drive too slow')).toBeVisible()
  await expect(stack.locator('[data-cell]')).toHaveCount(3)
  await expect(stack.getByText('Stacking', { exact: true })).toBeVisible()
  await expect(stack.getByText('drive too slow')).toHaveCount(0)
})
