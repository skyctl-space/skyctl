import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { listView } from './equipment-list'

// ADR 0087: the Deep sky profile is chosen in Equipment (the Camera row); entering the deep-sky workspace OFFERS it and never switches the profile by itself.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone only reads')
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  await put(page, '/profile', { id: 'sun_ha' })
  await put(page, '/box', { mode: 'deepsky' })
  await page.setViewportSize({ width: 1440, height: 900 })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await put(page, '/profile', { id: 'sun_ha' })
  await put(page, '/box', { mode: 'solar' })
})

test('entering the deep-sky workspace changes no profile; Equipment offers Deep sky and one tap sets it', async ({ page }) => {
  expect((await status(page)).profile).toBe('sun_ha')
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('eq-row-camera').click()
  const offer = page.getByTestId('eq-profile-offer')
  await expect(offer).toBeVisible()
  expect((await status(page)).profile).toBe('sun_ha')
  await page.getByTestId('eq-profile-switch').click()
  await expect.poll(async () => (await status(page)).profile).toBe('deep_sky')
  await expect(offer).toHaveCount(0)
  // the picker (in the camera's Advanced fold) shows the choice, and a Sun profile can be chosen again: nothing is locked
  await page.getByTestId('eq-camera-advanced').locator('summary').click()
  await expect(page.getByTestId('eq-profile').getByRole('combobox')).toHaveValue('deep_sky')
  expect((await put(page, '/profile', { id: 'sun_ha' })).ok()).toBe(true)
})

test('the API accepts the deep_sky profile and refuses an unknown one', async ({ page }) => {
  expect((await put(page, '/profile', { id: 'deep_sky' })).ok()).toBe(true)
  expect((await status(page)).profile).toBe('deep_sky')
  expect((await put(page, '/profile', { id: 'nope' })).ok()).toBe(false)
})
