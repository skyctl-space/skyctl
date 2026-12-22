import type { Page } from '@playwright/test'

/** Opens the workspace's column when the width rule hid it (the map panel needs 880 px for its rail, ADR 0084): a no-op where the column is shown. */
export async function openColumn(page: Page) {
  const b = page.getByTestId('ws-column')
  await b.waitFor({ state: 'visible' })
  if ((await b.getAttribute('aria-pressed')) === 'false') await b.click()
}
