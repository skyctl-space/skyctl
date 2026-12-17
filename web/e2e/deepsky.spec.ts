import { expect, Page, test } from '@playwright/test'
import { openSettings, resetSimulators, stopCapture } from './reset'
import { overflowing } from './overflow'

// The deep-sky preview, on a server started with SKYCTL_DEEPSKY=1 (its own, see playwright.config.ts).
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/profile', { data: { id: 'other' } })
  await page.goto('/?ui=deepsky')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.evaluate(() => { localStorage.removeItem('rf.deepskyWorkspace'); localStorage.removeItem('rf.deepskyName'); localStorage.removeItem('rf.deepskyFrames') })
})
test.afterEach(async ({ page }) => {
  await stopCapture(page)
  await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } })
})

/** Long exposures need the camera in Still (the switch is the solar screen's). */
async function still(page: Page) {
  await page.getByRole('radio', { name: 'Still' }).click()
  await expect(page.getByRole('textbox', { name: 'Seconds' })).toBeEnabled()
}

const status = async (page: Page) => (await page.request.get('/api/status')).json()

/** Opens a workspace: the rail on a wide screen; the bottom bar, with its More, on a phone. */
async function workspace(page: Page, id: string) {
  const item = page.getByTestId(`ds-ws-${id}`).locator('visible=true')
  if (!(await item.count())) await page.getByTestId('ds-ws-more').click()
  await item.click()
}

/** The document is as big as the window and nothing sticks out of it. */
async function fixed(page: Page, where: string) {
  const size = await page.evaluate(() => ({ h: document.documentElement.scrollHeight - window.innerHeight, w: document.documentElement.scrollWidth - window.innerWidth }))
  expect(size, where).toEqual({ h: 0, w: 0 })
}

test('a test exposure is taken and saved, then a sequence of long exposures is recorded without a guider', async ({ page }) => {
  await page.getByRole('textbox', { name: 'Name of the files' }).fill('M 42')
  await still(page)
  await page.getByRole('textbox', { name: 'Seconds' }).fill('1')
  await page.getByRole('textbox', { name: 'Seconds' }).press('Enter')
  await expect.poll(async () => (await status(page)).camera.controls.find((c: { id: string }) => c.id === 'exposure_us').value).toBe(1_000_000)
  await page.getByTestId('ds-expose').click()
  await expect(page.getByTestId('ds-save')).toBeEnabled()
  await page.getByTestId('ds-save').click()
  await expect(page.getByText(/^Saved: /)).toBeVisible()

  await page.getByRole('textbox', { name: 'Frames' }).fill('3')
  await page.getByRole('textbox', { name: 'Frames' }).press('Enter')
  await expect(page.getByTestId('ds-total')).toContainText('3 × 1 s')
  await page.getByTestId('ds-start').click()
  await expect(page.getByTestId('ds-run')).toContainText('Recording')
  await expect.poll(async () => (await status(page)).capture.last_file ?? '', { timeout: 20_000 }).toContain('M')
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 20_000 }).toBe('idle')
  expect((await status(page)).guiding.state).not.toBe('guiding')
})

test('stopping a sequence asks first', async ({ page }) => {
  await still(page)
  await page.getByRole('textbox', { name: 'Seconds' }).fill('1')
  await page.getByRole('textbox', { name: 'Seconds' }).press('Enter')
  await page.getByTestId('ds-start').click()
  await page.getByTestId('ds-stop').click()
  await page.getByRole('button', { name: 'Keep recording' }).click()
  await expect(page.getByTestId('ds-stop')).toBeVisible()
  await page.getByTestId('ds-stop').click()
  await page.getByRole('alertdialog').getByRole('button', { name: /Stop/ }).click()
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 20_000 }).toBe('idle')
  await expect(page.getByTestId('ds-start')).toBeVisible()
})

test('what cannot be done yet is greyed with its reason', async ({ page }) => {
  for (const name of ['One FITS file per frame', 'Dither between frames']) await expect(page.getByRole('button', { name })).toBeDisabled()
  await expect(page.getByText('dithering is not built yet')).toBeVisible()
  await workspace(page, 'sequence')
  await expect(page.getByTestId('ds-todo')).toContainText('Not built in this preview yet')
  await workspace(page, 'review')
  await expect(page.getByRole('button', { name: 'Grade the frames' })).toBeDisabled()
})

test('the other workspaces show what the box has: devices, solve and field, tonight, files and the journal', async ({ page }) => {
  await workspace(page, 'equipment')
  await expect(page.getByRole('radio', { name: 'Camera' })).toBeChecked()
  await page.getByRole('radio', { name: 'Mount' }).click()
  await expect(page.getByRole('button', { name: /Disconnect/ }).first()).toBeAttached()
  await workspace(page, 'frame')
  await page.getByTestId('ds-solve').click()
  await expect(page.getByTestId('solve-card')).toBeVisible()
  await workspace(page, 'plan')
  await expect(page.getByTestId('ds-plan')).toBeVisible()
  await page.getByRole('button', { name: 'Find a target' }).click()
  await expect(page).toHaveURL(/ui=deepsky#sky/)
  await page.goBack()
  await expect(page.getByTestId('ds-plan')).toBeVisible()
  await workspace(page, 'logs')
  await expect(page.getByTestId('ds-logs').locator('li').first()).toBeVisible()
})

test('the screen is fixed at phone and desktop sizes, in three languages', async ({ page }, info) => {
  const sizes = info.project.name.includes('phone') ? [[320, 640], [390, 844], [844, 390]] : [[1280, 800], [1180, 820]]
  for (const lang of ['en', 'es', 'fr']) {
    await page.evaluate((l) => localStorage.setItem('rf-lang', l), lang)
    for (const [width, height] of sizes) {
      await page.setViewportSize({ width, height })
      await page.goto('/?ui=deepsky')
      for (const ws of ['monitor', 'equipment', 'frame', 'plan', 'review', 'logs']) {
        await workspace(page, ws)
        await fixed(page, `${lang} ${width}x${height} ${ws}`)
        expect((await overflowing(page)).filter((o) => !o.clippedBy), `${lang} ${width}x${height} ${ws}`).toEqual([])
      }
      await workspace(page, 'monitor')
    }
  }
  await page.evaluate(() => localStorage.removeItem('rf-lang'))
})

test('Settings leads to the screen and back', async ({ page }) => {
  await page.goto('/')
  const pg = await openSettings(page, 'deepsky')
  await pg.getByRole('button', { name: 'Open the deep-sky screen' }).click()
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByRole('button', { name: 'Solar', exact: true }).click()
  await expect(page.getByTestId('settings-gear')).toBeVisible()
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
})
