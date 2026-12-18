import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// A parked mount on the solar screen: the Aim tab says so and can unpark it (ADR 0074). On the simulators.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
})

const park = async (page: import('@playwright/test').Page) => (await (await page.request.get('/api/status')).json()).mount.park

test('a parked mount is unparked from the Aim tab', async ({ page }) => {
  // parking moves the mount: without confirm it is refused
  expect((await page.request.post('/api/mount/park', { data: {} })).status()).toBe(400)
  expect((await page.request.post('/api/mount/park', { data: { confirm: true } })).ok()).toBeTruthy()
  await expect.poll(() => park(page), { timeout: 30_000 }).toBe('parked')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByTestId('unpark').click()
  await expect.poll(() => park(page)).toBe('unparked')
  await expect(page.getByTestId('unpark')).toHaveCount(0)
})
