import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// Buttons and empty states (L5, group 4): Stop motion is the loud red button only while the mount tracks or moves; a button that is not built says why inside itself. Simulators only.
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the foot bar and the Mount panel are on the wide screens')
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await post(page, '/mount/disconnect')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const red = (page: Page, id: string) => page.getByTestId(id).evaluate((e) => e.classList.contains('stop'))

test('Stop motion is one tap away at all times but red only while the mount tracks or moves', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await post(page, '/mount/connect', { driver: 'simulator' })
  await page.goto('/#/sequence')
  const stop = page.getByTestId('ds-stop-motion')
  await expect(stop).toBeVisible()
  await expect(stop).toBeEnabled()
  // tracking is off on a freshly connected simulator: normal weight
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).mount.tracking).toBe(false)
  expect(await red(page, 'ds-stop-motion')).toBe(false)
  await post(page, '/mount/tracking', { enabled: true })
  await expect.poll(() => red(page, 'ds-stop-motion')).toBe(true)
  await expect(stop).toBeEnabled() // never greyed, either way
})

test('a button that is not built is not drawn, and Abort is there only while something runs', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/sequence')
  const bar = page.getByTestId('runbar')
  for (const name of ['Park', 'Skip', 'Refocus']) await expect(bar.getByRole('button', { name: new RegExp(`^${name}`) })).toHaveCount(0)
  await expect(bar).not.toContainText('Coming soon')
  // idle: Start the night (greyed with its reason) and Stop motion; no Pause, no Abort
  await expect(bar.getByTestId('ds-abort')).toHaveCount(0)
  await expect(bar.getByTestId('ds-pause')).toHaveCount(0)
  await expect(bar.getByTestId('ds-stop-motion')).toBeEnabled()
})
