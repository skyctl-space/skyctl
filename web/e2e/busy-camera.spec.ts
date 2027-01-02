import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// A camera stuck for a moment in its driver answers a change with 503 and Retry-After (issue #1300). The page sends an idempotent PUT once more after
// that wait, quietly; only a second 503 is shown, in the server's own sentence (owner's decision of 2026-12-30). The answers are stubbed.
const busy = { error: 'the camera is not answering (it is busy in its driver); try again in a few seconds', key: 'error.camera_busy', params: {} }

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

async function change(page: import('@playwright/test').Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const box = page.getByRole('textbox', { name: /type a value/ }).first()
  await box.fill('37')
  await box.blur()
}

test('a busy camera is asked again once, quietly', async ({ page }) => {
  let puts = 0
  await page.route('**/api/camera/control', (route) => {
    if (route.request().method() !== 'PUT') return route.continue()
    puts++
    return puts === 1 ? route.fulfill({ status: 503, headers: { 'retry-after': '1' }, json: busy }) : route.continue()
  })
  await change(page)
  await expect.poll(() => puts, { timeout: 15_000 }).toBe(2)
  await expect(page.getByText('busy in its driver')).toHaveCount(0)
})

test('a second 503 shows the clear message, and nothing is sent a third time', async ({ page }) => {
  let puts = 0
  await page.route('**/api/camera/control', (route) => {
    if (route.request().method() !== 'PUT') return route.continue()
    puts++
    return route.fulfill({ status: 503, headers: { 'retry-after': '1' }, json: busy })
  })
  await change(page)
  await expect(page.getByText(/busy in its driver/).first()).toBeVisible({ timeout: 15_000 })
  expect(puts).toBe(2)
})
