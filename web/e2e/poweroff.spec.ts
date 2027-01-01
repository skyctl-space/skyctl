import { expect, Page, test } from '@playwright/test'
import { resetSimulators, skipWhereUnsupported, stopCapture } from './reset'

// Power the Pi off when a recording finishes by itself. The test server runs with SKYCTL_POWER_OFF_DRY_RUN (see playwright.config.ts): the power-off is
// announced with a notice and never done, and the countdown is 4 s instead of 60.

const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { notices: { text: string; acked: boolean }[]; power_off: { phase: string } | null; capture: { state: string } }
// acknowledged notices stay in the list: only the new ones count
const fresh = async (page: Page) => JSON.stringify((await status(page)).notices.filter((n) => !n.acked))
const power = (page: Page) => page.getByRole('switch', { name: 'Power off the Pi when the recording finishes by itself' })

test.describe('Power off the Pi when the recording finishes by itself', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    // a Mac or a Windows computer is never powered off by the box (it says so), so these tests have nothing to run there; the probe leaves the switch off
    await skipWhereUnsupported(page, () => page.request.put('/api/power-off-when-done', { data: { enabled: true } }))
    await page.request.put('/api/power-off-when-done', { data: { enabled: false } })
  })
  test.afterEach(async ({ page }) => {
    await stopCapture(page)
    await page.request.put('/api/power-off-when-done', { data: { enabled: false } })
    await page.request.post('/api/notices/ack', { data: {} }) // the notices would stay on the status bar for the tests after this one
    await page.request.put('/api/ui', { data: { key: 'ui.tab', value: 'camera' } }) // the app remembers the tab: the next test starts where an ordinary one does
  })

  test('armed, the recording finishes by itself: a countdown, then the power-off (a dry run here) @one-viewport', async ({ page }) => {
    test.setTimeout(90_000)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await expect(power(page)).toBeEnabled()
    await power(page).click()
    await expect(power(page)).toBeChecked()
    await expect(page.getByRole('button', { name: /Will power off after the recording/ })).toBeVisible()
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'poweroff', frames: 5, format: 'ser' } })).ok()).toBe(true)
    // it finished by itself: the mount goes home, the stacking is done, and the countdown says so everywhere (the chip)
    await expect(page.getByRole('button', { name: /Power off in \d+ s/ })).toBeVisible({ timeout: 30_000 })
    await expect.poll(() => fresh(page), { timeout: 20_000 }).toContain('Dry run: the Pi would be powered off now')
    await expect(power(page)).not.toBeChecked()
  })

  test('stopping the recording by hand disarms it, and says so @one-viewport', async ({ page }) => {
    test.setTimeout(60_000)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await power(page).click()
    await expect(power(page)).toBeChecked()
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'poweroff-stop', frames: 100000, format: 'ser', on_full: 'drop' } })).ok()).toBe(true)
    await expect.poll(async () => (await status(page)).capture.state, { timeout: 15_000 }).not.toBe('idle')
    await stopCapture(page)
    await expect(power(page)).not.toBeChecked({ timeout: 15_000 })
    await expect.poll(() => fresh(page), { timeout: 10_000 }).toContain('stopped or failed before it finished by itself')
    // and nothing was powered off
    await page.waitForTimeout(6000)
    expect(await fresh(page)).not.toContain('Dry run')
  })

  test('the recording says what happens when it finishes: home, and the power-off', async ({ page }) => {
    test.setTimeout(60_000)
    await page.goto('/')
    // a recording with an end, sent home when done: the line under the picture says so, on every tab
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'after', frames: 100000, format: 'ser', on_full: 'drop', home_when_done: true } })).ok()).toBe(true)
    await expect(page.getByText(/then the mount goes home/).first()).toBeVisible({ timeout: 15_000 })
    // and with the power-off armed, the whole of it
    expect((await page.request.put('/api/power-off-when-done', { data: { enabled: true } })).ok()).toBe(true)
    await expect(page.getByText(/then the mount goes home, then the Pi powers off/).first()).toBeVisible({ timeout: 10_000 })
    await stopCapture(page)
    // a series of bursts with no end never finishes by itself, and a stop does none of it: it says that instead of promising
    await page.request.put('/api/power-off-when-done', { data: { enabled: false } })
    expect((await page.request.post('/api/capture/bursts', { data: { name: 'after-open', frames: 5, interval_s: 6, format: 'ser', home_when_done: true } })).ok()).toBe(true)
    await expect(page.getByText(/runs until you stop it \(a stop does none of it\)/).first()).toBeVisible({ timeout: 15_000 })
  })

  test('with a cooled camera: a switch for the cooler alone, armed for one recording', async ({ page }) => {
    test.setTimeout(60_000)
    // the uncooled simulated camera has no such switch
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await expect(page.getByRole('switch', { name: /Switch the camera's cooler off when the recording finishes by itself/ })).toHaveCount(0)
    // a cooled one has it
    await page.request.post('/api/camera/close')
    expect((await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_cooled' } })).ok()).toBe(true)
    const sw = page.getByRole('switch', { name: /Switch the camera's cooler off when the recording finishes by itself/ })
    await expect(sw).toBeVisible({ timeout: 15_000 })
    await sw.click()
    await expect(sw).toBeChecked()
    expect(((await (await page.request.get('/api/status')).json()) as { cooler_off_when_done: boolean }).cooler_off_when_done).toBe(true)
    await sw.click()
    await expect(sw).not.toBeChecked()
    await page.request.post('/api/camera/close')
    await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
  })
})

