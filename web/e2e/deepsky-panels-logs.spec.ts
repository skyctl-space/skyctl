import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Journal, Mount commands, Audit log and Diagnostics panels of the Deep sky screen, on the simulators.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

test('the logs workspace shows what happened, the security log and the diagnostics', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/logs')
  await expect(panel(page, 'journal').getByTestId('ds-journal').locator('li').first()).toBeVisible()
  await expect(panel(page, 'mount_log')).toContainText('commands')
  await page.getByTestId('pc-ds.audit').click()
  await panel(page, 'audit').getByText('Security log').click()
  await expect(panel(page, 'audit').getByTestId('audit-list').or(panel(page, 'audit').getByRole('note'))).toBeAttached()
  await page.getByTestId('pc-ds.diagnostics').click()
  // either the file can be made (after the question) or the box says why not
  const d = panel(page, 'diagnostics')
  const make = d.getByRole('button', { name: 'Make the diagnostic file' })
  // the button is drawn before the box has answered, so ask the box which of the two the panel will settle on
  const { available, reason } = await (await page.request.get('/api/diag')).json() as { available: boolean; reason?: string }
  if (available) {
    await make.click()
    await expect(d.getByRole('alertdialog')).toBeVisible()
    await d.getByRole('button', { name: 'Cancel' }).click()
  } else {
    if (reason) await expect(d.getByText(reason)).toBeVisible()
    await expect(make).toHaveCount(0)
  }
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('on a phone the journal is under More', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByRole('button', { name: 'Journal', exact: true }).click()
  await expect(panel(page, 'journal').getByRole('radiogroup', { name: 'Show' })).toBeVisible()
})
