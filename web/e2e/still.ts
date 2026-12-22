import { expect, Page } from '@playwright/test'

/** The camera in Still, chosen where the deep-sky screen offers it: the Monitor's test bar (there is no Video or Still switch). */
export async function stillOnMonitor(page: Page) {
  await page.getByTestId('ds-nav-monitor').click()
  const live = page.locator('[data-panel="ds.live_view"]')
  const still = async () => (await (await page.request.get('/api/status')).json()).camera.manual_exposure as boolean
  await expect(live.getByTestId('ds-testbar')).toBeVisible()
  if (!(await still())) await live.getByTestId('switch-to-still').click()
  await expect.poll(still).toBe(true)
  await expect(live.getByTestId('ds-expose')).toBeEnabled()
}
