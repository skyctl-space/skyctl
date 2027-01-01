import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Warm up a cooled camera (ADR 0099), on the simulated cooled camera. The test server shortens the ramp (SKYCTL_WARMUP_STEP_MS and friends in playwright.config.ts).

type CoolerStatus = { on: boolean; target_c: number | null; warmup: { then: string } | null; warmup_last: { ended_by: string } | null }
const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { camera?: { temperature_c: number | null; cooler: CoolerStatus }; notices: { key?: string; acked: boolean }[]; camera_closed_cooler_on?: unknown }
const cooler = async (page: Page) => (await status(page)).camera?.cooler

async function coolDown(page: Page) {
  await page.request.post('/api/camera/close', { data: {} })
  expect((await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_cooled' } })).ok()).toBe(true)
  await expect.poll(async () => (await cooler(page))?.on !== undefined).toBe(true)
  expect((await page.request.put('/api/camera/cooler', { data: { on: true, target_c: 12 } })).ok()).toBe(true)
  await expect.poll(async () => (await status(page)).camera?.temperature_c ?? 99, { timeout: 15_000 }).toBeLessThan(13.5)
}
const coolerSection = (page: Page) => page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Cooler$/ }) })
async function openCooler(page: Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const d = coolerSection(page)
  await expect(d).toBeVisible()
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
}

test.describe('warm up a cooled camera', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  test.afterEach(async ({ page }) => {
    await page.request.delete('/api/camera/cooler/warmup')
    await page.request.put('/api/camera/cooler', { data: { on: false } })
    await stopCapture(page)
    await page.request.post('/api/camera/close', { data: {} })
    await page.request.post('/api/notices/ack', { data: {} })
  })

  test('the sheet starts a ramp: progress, Start greyed, the status bar says it, and the cooler goes off by itself @one-viewport', async ({ page }) => {
    test.setTimeout(90_000)
    await coolDown(page)
    await openCooler(page)
    await page.getByRole('button', { name: 'Warm up…' }).click()
    const sheet = page.getByRole('dialog', { name: 'Warm up the camera' })
    await expect(sheet).toBeVisible()
    await expect(sheet.getByRole('radio', { name: '20 min' })).toBeVisible() // the choice is 5, 10 or 20 min (10 the first time; the phone and desktop runs share a server, so the one chosen last may be checked)
    await sheet.getByRole('radio', { name: '5 min' }).click()
    await sheet.getByRole('button', { name: 'Warm up', exact: true }).click()
    await expect(page.getByTestId('warmup-progress')).toBeVisible()
    await expect(page.getByTestId('warmup-progress')).toContainText('Warming up')
    await expect(page.getByRole('button', { name: /^Start/ })).toBeDisabled()
    await expect(page.getByText('Cancel warm-up first').first()).toBeVisible()
    // the Cooler box says it here, so the status bar does not say it again; on another tab the bar does (UI review F17)
    await expect(page.locator('.sbar')).not.toContainText('Warming up')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await expect(page.locator('.sbar')).toContainText('Warming up')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await expect(page.locator('.sbar')).not.toContainText('Warming up')
    // the engine ends it when the cooler has nothing left to do
    await expect.poll(async () => (await cooler(page))?.on, { timeout: 60_000 }).toBe(false)
    expect((await cooler(page))?.warmup).toBeNull()
    expect((await cooler(page))?.warmup_last?.ended_by).toBe('done')
    await expect(page.getByTestId('warmup-progress')).toBeHidden()
    // and the length is remembered for the camera
    await page.request.put('/api/camera/cooler', { data: { on: true, target_c: 12 } })
    await expect.poll(async () => (await status(page)).camera?.temperature_c ?? 99, { timeout: 15_000 }).toBeLessThan(13.5)
    await page.getByRole('button', { name: 'Warm up…' }).click()
    await expect(page.getByRole('dialog', { name: 'Warm up the camera' }).getByRole('radio', { name: '5 min' })).toBeChecked()
  })

  test('Cancel warm-up leaves the cooler on at the target it reached @one-viewport', async ({ page }) => {
    await coolDown(page)
    await openCooler(page)
    await page.getByRole('button', { name: 'Warm up…' }).click()
    await page.getByRole('dialog', { name: 'Warm up the camera' }).getByRole('button', { name: 'Warm up', exact: true }).click()
    await expect(page.getByTestId('warmup-progress')).toBeVisible()
    await page.getByTestId('warmup-progress').getByRole('button', { name: 'Cancel warm-up' }).click()
    await expect(page.getByTestId('warmup-cancelled')).toContainText('The cooler holds')
    await expect(page.getByTestId('warmup-progress')).toBeHidden()
    expect((await cooler(page))?.on).toBe(true)
    await expect(page.getByRole('button', { name: /^Start/ })).toBeEnabled()
  })

  test('Disconnect with the cooler on asks, and Disconnect now leaves a warning @one-viewport', async ({ page }) => {
    await coolDown(page)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await page.getByRole('button', { name: 'Disconnect camera' }).click()
    const ask = page.getByRole('alertdialog', { name: 'Disconnect the camera' })
    await expect(ask).toContainText('The cooler is on')
    await expect(ask.getByRole('button', { name: 'Warm up, then disconnect' })).toBeVisible()
    await expect(ask.getByRole('button', { name: 'Keep the camera connected' })).toBeVisible()
    await ask.getByRole('button', { name: 'Disconnect now' }).click()
    await expect(page.getByTestId('left-cold')).toContainText('with its cooler on')
    await expect(page.locator('.sbar')).toContainText('disconnected with its cooler on')
    expect((await status(page)).camera).toBeFalsy()
  })

  test('Warm up, then disconnect: the camera is closed once the cooler is off @one-viewport', async ({ page }) => {
    test.setTimeout(90_000)
    await coolDown(page)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await page.getByRole('button', { name: 'Disconnect camera' }).click()
    await page.getByRole('alertdialog', { name: 'Disconnect the camera' }).getByRole('button', { name: 'Warm up, then disconnect' }).click()
    await expect.poll(async () => (await status(page)).camera, { timeout: 60_000 }).toBeFalsy()
    const n = (await status(page)).notices.map((x) => x.key)
    expect(n).toContain('notice.cooler_warmup_done_disconnected')
    expect((await status(page)).camera_closed_cooler_on ?? null).toBeNull() // it was warmed: no warning
  })

  test('during a recording Warm up is greyed with its reason, and Off still works @one-viewport', async ({ page }) => {
    await coolDown(page)
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'warm-rec', frames: 100000, format: 'ser', on_full: 'drop' } })).ok()).toBe(true)
    await openCooler(page)
    const b = page.getByRole('button', { name: 'Warm up…' })
    await expect(b).toBeDisabled()
    await expect(page.locator('#warm-why')).toBeVisible()
    expect((await page.request.post('/api/camera/cooler/warmup', { data: {} })).status()).toBe(409)
    await page.getByRole('switch', { name: /^Cooler/ }).click()
    await expect.poll(async () => (await cooler(page))?.on).toBe(false)
  })

  test('the API: a recording cannot start while it runs, and Warm up needs the cooler on @one-viewport', async ({ page }) => {
    await coolDown(page)
    await page.request.put('/api/camera/cooler', { data: { on: false } })
    expect((await page.request.post('/api/camera/cooler/warmup', { data: {} })).status()).toBe(409) // the cooler is off
    await page.request.put('/api/camera/cooler', { data: { on: true, target_c: 12 } })
    expect((await page.request.post('/api/camera/cooler/warmup', { data: { minutes: 99 } })).status()).toBe(400)
    expect((await page.request.post('/api/camera/cooler/warmup', { data: { minutes: 5 } })).ok()).toBe(true)
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'warm-no', frames: 3, format: 'ser' } })).ok()).toBe(false)
    expect((await page.request.delete('/api/camera/cooler/warmup')).ok()).toBe(true)
    expect((await page.request.delete('/api/camera/cooler/warmup')).status()).toBe(400)
  })
})
