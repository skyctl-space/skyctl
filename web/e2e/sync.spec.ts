import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// Sync the mount to what is in view (Aim tab): with the object in view (centred, or anywhere on a ZWO mount), the mount's pointing model is corrected there. On the simulators.

const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { goto: unknown; notices: { text: string; acked: boolean }[]; mount: { slewing: boolean | null; can_sync: boolean } | null }

/** A site where it is about eleven in the morning by the Sun now, whatever the time of the test: the Sun is up, an hour before the meridian. */
const noonSite = () => {
  const utcH = (Date.now() % 86_400_000) / 3_600_000
  const lon = (((11 - utcH) * 15 + 180) % 360 + 360) % 360 - 180
  return { latitude: 20, longitude: lon }
}

test.describe('Sync the mount to what is in view', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  test.afterEach(async ({ page }) => {
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
    await page.request.post('/api/notices/ack', { data: {} }) // the notices would stay on the status bar for the tests after this one
    await page.request.put('/api/ui', { data: { key: 'ui.tab', value: 'camera' } }) // the app remembers the tab: the next test starts where an ordinary one does
  })

  test('the panel is there for a mount that can sync, and syncs on the Sun after a Go to', async ({ page }) => {
    test.setTimeout(60_000)
    expect((await page.request.put('/api/site', { data: noonSite() })).ok()).toBe(true)
    expect((await page.request.post('/api/mount/goto', { data: { target: 'sun', confirm: true, allow_unsynced_clock: true, allow_below_horizon: false } })).ok()).toBe(true)
    await expect.poll(async () => { const s = await status(page); return !s.goto && s.mount?.slewing !== true }, { timeout: 20_000 }).toBe(true)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await expect(page.getByRole('heading', { name: 'Sync the mount to what is in view' })).toBeVisible()
    await expect(page.getByLabel('Sync target')).toHaveValue('sun')
    await expect(page.getByText(/The mount says it points .* from the Sun/)).toBeVisible({ timeout: 15_000 })
    const button = page.getByRole('button', { name: 'Sync to the Sun' })
    await expect(button).toBeEnabled({ timeout: 15_000 })
    await button.click()
    const dialog = page.getByRole('alertdialog', { name: 'Sync to the Sun' })
    await expect(dialog).toBeVisible()
    await expect(dialog).toContainText('It moves nothing')
    await dialog.getByRole('button', { name: 'Sync to the Sun' }).click()
    await expect.poll(async () => JSON.stringify((await status(page)).notices.filter((n) => !n.acked)), { timeout: 15_000 }).toContain('The mount is synced to the Sun')
  })

  test('with the Planets profile nothing is assumed: an object has to be chosen, and the button says so', async ({ page }) => {
    expect((await page.request.put('/api/site', { data: noonSite() })).ok()).toBe(true)
    await page.request.put('/api/profile', { data: { id: 'planet' } })
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    const sel = page.getByLabel('Sync target')
    await expect(sel).toHaveValue('')
    await expect(page.getByRole('button', { name: 'Sync to the object' })).toBeDisabled()
    await expect(page.getByText('Choose the object you centred.')).toBeVisible()
    // the Moon is always in the list: choosing it is a choice, and the accuracy of a planet is said
    await sel.selectOption('moon')
    await expect(page.getByText(/the position of the Moon is good to under an arcminute/)).toBeVisible({ timeout: 15_000 })
  })
})
