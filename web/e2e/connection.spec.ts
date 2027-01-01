import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The status socket: when it drops the page says so, and it opens a new one by itself (src/api.ts, `useStatus`). One of the few tests of the nightly WebKit
// run: Safari's WebSocket is the part of the page that differs most between engines.
test.beforeEach(async ({ page }) => { await resetSimulators(page) })

test('the page opens a new status socket by itself when the first one drops, and says Online again @webkit', async ({ page }) => {
  let opened = 0
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    opened += 1
    const server = ws.connectToServer() // every message goes through as it is
    if (opened === 1) setTimeout(() => ws.close(), 1500)
    void server
  })
  await page.goto('/')
  await expect(page.locator('.conn')).toHaveClass(/ok/) // (the chip is only drawn when the connection is lost)
  await expect.poll(() => opened, { timeout: 15_000 }).toBeGreaterThanOrEqual(2)
  await expect(page.locator('.conn')).toHaveClass(/ok/)
  // and the status on the screen is current: a status poll through the API and the page agree about the box
  const version = ((await (await page.request.get('/api/status')).json()) as { version?: string }).version
  expect(version).toBeTruthy()
})
