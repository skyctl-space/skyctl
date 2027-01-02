import { expect, test } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'

// Settings, Help and records, Send diagnostics: the block that makes and downloads the file we ask for when something does not work. On the test server the Debian package is not
// installed, so the collector is not there: the page says so, and the API refuses to start it.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

test('Send diagnostics explains itself and says why it cannot run where the package is not installed', async ({ page }) => {
  // macOS and Windows have the collector built into the app (the server says so: `available`); the page below is the Linux one, which needs the Debian package
  const available = (await (await page.request.get('/api/diag')).json()).available
  test.skip(available === true, 'this operating system has its own collector built into the app: the page of the Debian package is not shown')
  await page.goto('/')
  await openSettings(page, 'help')
  const d = page.getByTestId('help-diagnostics')
  await expect(d).toBeVisible()
  await expect(d.getByRole('heading', { name: 'Send diagnostics' })).toBeVisible()
  await expect(d).toContainText('installed package')
  const r = await page.request.get('/api/diag')
  expect((await r.json()).available).toBe(false)
  expect((await page.request.post('/api/diag/collect', { data: { camera_test: false } })).status()).toBe(400)
  expect((await page.request.get('/api/diag/download')).status()).toBe(404)
})
