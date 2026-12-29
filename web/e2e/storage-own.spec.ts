import { expect, test } from '@playwright/test'
import { mkdtempSync, rmSync } from 'fs'
import { tmpdir } from 'os'
import { join } from 'path'
import { openSettings, resetSimulators } from './reset'

// The first real night (2026-12-22): with the USB drive pulled there was no one-tap way to the computer's own storage, and the example folder was refused.
test.beforeEach(async ({ page }) => { await page.goto('/'); await resetSimulators(page) })

test('the computer\'s own storage is offered by name when another place is in use', async ({ page }) => {
  const storage = async () => (await (await page.request.get('/api/storage')).json()) as { current: { path: string }; candidates: { path: string; internal: boolean }[] }
  const own = (await storage()).candidates.find((c) => c.internal)!
  // (not beside the data folder: the folder of the box's own files is refused)
  const other = mkdtempSync(join(tmpdir(), 'skyctl-e2e-storage-'))
  try {
    expect((await page.request.put('/api/storage', { data: { path: other } })).ok()).toBe(true)
    const pg = await openSettings(page, 'storage')
    const use = pg.getByTestId('use-internal')
    await expect(use).toBeEnabled()
    await expect(use.locator('xpath=ancestor::li')).toContainText('free')
    await use.click()
    await page.getByTestId('fm-capture-go').click() // the sheet every way to another drive goes through
    await expect(use).toHaveCount(0)
    // the placeholder is a folder that works, not one the service is refused
    await expect(pg.getByPlaceholder(own.path)).toBeVisible()
  } finally {
    await page.request.put('/api/storage', { data: { path: own.path } })
    rmSync(other, { recursive: true, force: true })
  }
})
