import { expect, Page } from '@playwright/test'

/** The Monitor, with the camera in single exposures: the deep-sky screen puts it there by itself (there is nothing to press). */
export async function stillOnMonitor(page: Page) {
  await page.getByTestId('ds-nav-monitor').click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).camera.manual_exposure).toBe(true)
  await expect(page.locator('[data-panel="ds.live_view"]').getByTestId('ds-expose')).toBeEnabled()
}
