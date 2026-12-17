import { expect, test } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'

// SKYCTL_DEEPSKY unset (the normal test server): Deep sky is not offered, and the app is as it was before the mode existed.
test.beforeEach(async ({ page }) => { await page.goto('/'); await resetSimulators(page) })
test.afterEach(async ({ page }) => { await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done', mode: 'solar' } }) })

test('without the variable the status, the screen and Settings offer no deep sky', async ({ page }) => {
  const status = await (await page.request.get('/api/status')).json()
  expect(Object.keys(status)).not.toContain('deepsky')

  const scripts: string[] = []
  page.on('request', (r) => { if (r.resourceType() === 'script' || r.resourceType() === 'stylesheet') scripts.push(r.url()) })
  await page.goto('/')
  await expect(page.getByTestId('settings-gear')).toBeVisible()
  const pg = await openSettings(page, 'box')
  await expect(pg.getByRole('radio', { name: 'Deep sky' })).toBeDisabled()
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
  expect(scripts.filter((u) => /DeepSky/i.test(u))).toEqual([])
  expect((await page.request.put('/api/box', { data: { mode: 'deepsky' } })).status()).toBe(400)
})

test('a box saved as deep sky opens the solar screen, says why, and can keep solar', async ({ page }) => {
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done', mode: 'deepsky' } })
  await page.goto('/')
  await expect(page.getByTestId('settings-gear')).toBeVisible()
  await expect(page.getByText('Deep sky is off here: showing solar')).toBeVisible()
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
  const box = async () => (await (await page.request.get('/api/status')).json()).box
  expect(await box()).toMatchObject({ mode: 'solar', unavailable_mode: 'deepsky' })
  const pg = await openSettings(page, 'box')
  await pg.getByTestId('box-mode-keep-solar').click()
  await expect.poll(async () => (await box()).unavailable_mode ?? null).toBe(null)
})
