import { expect, test } from '@playwright/test'
import { resetSimulators, stopCapture, tool } from './reset'

const status = async (page: import('@playwright/test').Page) => (await (await page.request.get('/api/status')).json())

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await page.request.put('/api/ui', { data: { key: 'capture.stop_after', value: '' } })
  await page.goto('/')
})
test.afterEach(async ({ page }) => {
  await stopCapture(page)
  await page.request.put('/api/ui', { data: { key: 'capture.stop_after', value: '' } })
})

test('Until Stop records one file from Start until Stop', async ({ page }) => {
  await page.getByRole('button', { name: 'Record', exact: true }).or(page.getByRole('tab', { name: 'Record' })).first().click()
  await page.locator('[data-tour="row-amount"]').click()
  const sheet = page.getByRole('dialog')
  await sheet.getByRole('radio', { name: 'Until Stop' }).click()
  await expect(sheet.getByLabel('Frames', { exact: true })).toBeDisabled()
  await expect(sheet.getByText('Not used: the recording runs until you press Stop.')).toBeVisible()
  await expect(sheet.getByTestId('until-room')).toBeVisible()
  await sheet.getByRole('button', { name: 'Done' }).click()
  await expect(page.locator('[data-tour="row-amount"]')).toContainText('Until you press Stop · one file')
  await expect(page.locator('[data-tour="after-burst"]')).toContainText('no stacking until it ends')
  await page.getByRole('button', { name: /^Start/ }).click()
  await expect.poll(async () => (await status(page)).capture.until_stopped).toBe(true)
  await expect(page.getByTestId('rec-lines')).toContainText('until you press Stop')
  await expect(page.getByTestId('this-recording')).toContainText('Space left')
  await page.getByRole('button', { name: 'Stop', exact: true }).first().click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Stop' }).click()
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 30_000 }).toBe('idle')
})

test('the stats pill sits on the picture, opens, and is switched off in the Display card', async ({ page }) => {
  const pill = page.getByTestId('stats')
  await expect(pill).toContainText('fps')
  await pill.getByRole('button', { name: 'Show all the stats' }).click()
  await expect(pill).toContainText('Queued')
  await expect(pill).toContainText('ROI')
  await pill.getByRole('button', { name: 'Fold the stats' }).click()
  await (await tool(page, page.getByTestId('display-open'))).click()
  await page.getByRole('switch', { name: 'Stats on the picture' }).click()
  await expect(pill).toHaveCount(0)
  await page.reload()
  await expect(page.getByTestId('size-label')).toBeVisible()
  await expect(pill).toHaveCount(0)
})
