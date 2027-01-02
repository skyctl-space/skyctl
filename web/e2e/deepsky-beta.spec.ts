import { expect, test } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'

// Deep sky is on every computer and labelled Beta (owner, 2026-12-31). The first switch of a computer to it is asked once; the answer stays on the computer.
const box = async (page: import('@playwright/test').Page) => (await page.request.get('/api/box')).json()
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done', mode: 'solar' } })
})
test.afterEach(async ({ page }) => { await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done', mode: 'solar' } }) })

test('Deep sky is offered with no variable, solar stays the default, and the API refuses nothing for want of the notice', async ({ page }) => {
  const status = await (await page.request.get('/api/status')).json()
  expect(status.deepsky).toBe(true)
  expect(status.box).toMatchObject({ mode: 'solar' })
  expect(Object.keys(status.box)).not.toContain('deepsky_beta_ack')
  expect((await page.request.put('/api/box', { data: { mode: 'deepsky' } })).status()).toBe(200)
  expect(await box(page)).toMatchObject({ mode: 'deepsky', deepsky_beta_ack: false })
})

test('the first switch to Deep sky is asked once: Cancel keeps solar, OK switches, and nobody is asked again', async ({ page }) => {
  await page.goto('/')
  let pg = await openSettings(page, 'box')
  const choice = pg.getByRole('radio', { name: /Deep sky/ })
  await expect(choice).toBeEnabled()
  await expect(choice.getByTestId('beta-badge')).toBeVisible()

  // Cancel keeps solar and remembers nothing
  await choice.click()
  const ask = pg.getByTestId('deepsky-beta-ask')
  await expect(ask).toContainText('Deep sky is Beta')
  await expect(ask).toContainText('tested on simulators only')
  await expect(ask).toContainText('stay near the telescope')
  await ask.getByTestId('deepsky-beta-cancel').click()
  await expect(ask).toHaveCount(0)
  expect(await box(page)).toMatchObject({ mode: 'solar', deepsky_beta_ack: false })

  // OK switches and keeps the answer on the computer
  await choice.click()
  await pg.getByTestId('deepsky-beta-ok').click()
  await expect.poll(async () => (await box(page)).mode).toBe('deepsky')
  expect(await box(page)).toMatchObject({ deepsky_beta_ack: true })
  expect((await (await page.request.get('/api/status')).json()).box.deepsky_beta_ack).toBe(true)

  // the screen says Beta in its top bar
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect(page.locator('[data-slot="topbar"]').getByTestId('beta-badge')).toBeVisible()

  // back to solar, and to Deep sky again: the plain confirmation, no Beta ask
  pg = await openSettings(page, 'box')
  await pg.getByRole('radio', { name: 'Solar and planetary' }).click()
  await pg.getByTestId('box-mode-change').click()
  await expect.poll(async () => (await box(page)).mode).toBe('solar')
  await page.goto('/')
  pg = await openSettings(page, 'box')
  await pg.getByRole('radio', { name: /Deep sky/ }).click()
  await expect(pg.getByTestId('deepsky-beta-ask')).toHaveCount(0)
  await expect(pg.getByTestId('box-mode-change')).toBeVisible()
})
