import { expect, Page, test } from '@playwright/test'
import { asLinuxBox, resetSimulators, tool } from './reset'

// Plate solving, over the picture (Moon, planet and Other profiles): a button on the image opens a card that solves, says how far the mount is,
// and offers Sync and Sync and Go to. On the simulators the answer is made up from the mount's reading, so the flow is what is tested.

const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { solve: { phase: string; synced: boolean } | null; solver: { ready: boolean }; notices: { text: string; acked: boolean }[] }
const noonSite = () => {
  const utcH = (Date.now() % 86_400_000) / 3_600_000
  return { latitude: 20, longitude: (((11 - utcH) * 15 + 180) % 360 + 360) % 360 - 180 }
}

/** One Still exposure is on the screen (the picture a solve uses): exposes until the server says there is one. */
async function expectStill(page: Page) {
  await expect.poll(async () => {
    const cam = ((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean; exposing: boolean; picture_ready: boolean } }).camera
    if (cam.manual_exposure && !cam.exposing) await page.request.post('/api/camera/expose')
    return cam.manual_exposure && cam.picture_ready
  }, { timeout: 20_000 }).toBe(true)
}

test.describe('Plate solve on the picture', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await page.request.put('/api/site', { data: noonSite() })
    await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
    await page.request.put('/api/profile', { data: { id: 'moon' } })
    await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
    // a solve needs a Still picture: this browser is in Still mode (it tells the server so) and one exposure has been taken
    await page.addInitScript(() => localStorage.setItem('rf.exposureMode', 'long'))
    await page.request.put('/api/camera/manual-exposure', { data: { enabled: true } })
    await expectStill(page)
  })
  test.afterEach(async ({ page }) => {
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
    await page.request.post('/api/notices/ack', { data: {} })
    await page.request.put('/api/ui', { data: { key: 'ui.tab', value: 'camera' } })
  })

  test('the button is on the picture for the Moon, solves, and syncs only after a confirmation', async ({ page }) => {
    test.setTimeout(60_000)
    await page.goto('/')
    const chip = page.getByTestId('solve-open')
    await tool(page, chip)
    await expect(chip).toBeVisible()
    await (await tool(page, chip)).click()
    const card = page.getByRole('dialog', { name: 'Plate solve' })
    await expect(card).toBeVisible()
    await expect(card).toContainText('Expose')
    await page.keyboard.press('Escape')
    await expect(card).toHaveCount(0)
    await (await tool(page, chip)).click()
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(card).toHaveCount(0)
    await (await tool(page, chip)).click()
    const solve = card.getByRole('button', { name: /^Solve( again)?$/ })
    await expect(solve).toBeEnabled({ timeout: 15_000 })
    await solve.click()
    await expect(card).toContainText('Solved in', { timeout: 15_000 })
    await expect(card).toContainText('(simulated)')
    // nothing has moved or been changed yet
    expect((await status(page)).solve?.synced).toBe(false)
    await card.getByRole('button', { name: 'Sync', exact: true }).click()
    const ask = card.getByRole('alertdialog', { name: 'Sync' })
    await expect(ask).toContainText('It moves nothing')
    await ask.getByRole('button', { name: 'Sync', exact: true }).click()
    await expect(card).toContainText('The mount is synced to this position', { timeout: 15_000 })
    expect((await status(page)).solve?.synced).toBe(true)
  })

  test('the stars say the scale: the same Use measured offer as the Sun and Moon give, blind or not, and it fixes the optics', async ({ page }) => {
    test.setTimeout(60_000)
    await page.request.put('/api/optics', { data: { focal_length_mm: 2800, focal_multiplier: 1, pixel_size_um: 3.76, binning: 1 } })
    // the stars say 0.5 arcsec per pixel: 1551 mm with these pixels, a factor of 0.55 on the 2800 mm entered
    await page.request.put('/api/debug/sim-solve-scale', { data: { scale_arcsec_px: 0.5 } })
    try {
      await page.goto('/')
      await (await tool(page, page.getByTestId('solve-open'))).click()
      const card = page.getByRole('dialog', { name: 'Plate solve' })
      await card.getByRole('checkbox', { name: /Solve without the focal length/ }).check()
      const solve = card.getByRole('button', { name: /^Solve( again)?$/ })
      await expect(solve).toBeEnabled({ timeout: 15_000 })
      await solve.click()
      await expect(card).toContainText('0.500″ per pixel', { timeout: 15_000 })
      await expect(card).toContainText('the stars say this picture is 0.500″ per pixel')
      await card.getByRole('button', { name: /^Use measured 0\.55/ }).click()
      await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { optics: { focal_multiplier: number } }).optics.focal_multiplier, { timeout: 10_000 }).toBeCloseTo(0.554, 2)
      await expect(card).toContainText('matches the stars in the plate solve')
      // the same offer, the same words, in More, Optics
      await card.getByRole('button', { name: 'Close' }).click()
      await page.getByRole('tab', { name: /^More/ }).click()
      await page.getByText('Optical setup').first().click().catch(() => {})
      await expect(page.getByText('matches the stars in the plate solve').first()).toBeVisible({ timeout: 10_000 })
    } finally {
      await page.request.put('/api/debug/sim-solve-scale', { data: { scale_arcsec_px: null } })
      await page.request.put('/api/optics', { data: { focal_length_mm: 2800, focal_multiplier: 1, pixel_size_um: 3.76, binning: 1 } })
    }
  })

  test('Sync and go to says that it MOVES the mount, and the Sun profiles have no button', async ({ page }) => {
    test.setTimeout(60_000)
    await page.goto('/')
    await (await tool(page, page.getByTestId('solve-open'))).click()
    const card = page.getByRole('dialog', { name: 'Plate solve' })
    await expect(card.getByRole('button', { name: /^Solve( again)?$/ })).toBeEnabled({ timeout: 15_000 })
    await card.getByRole('button', { name: /^Solve( again)?$/ }).click()
    await expect(card).toContainText('Solved in', { timeout: 15_000 })
    // the Go to button is disabled for a body below the horizon, so which body this test can use depends on the hour: the first one that is up
    const options = await card.getByLabel('Go to after the sync').locator('option').evaluateAll((os) => os.map((o) => ({ value: (o as HTMLOptionElement).value, text: o.textContent ?? '' })))
    const up = options.find((o) => !/below the horizon/i.test(o.text))
    test.skip(!up, 'every body of the list is below the horizon at this hour, so there is nothing to go to')
    await card.getByLabel('Go to after the sync').selectOption(up!.value)
    await card.getByRole('button', { name: /^Sync and go to / }).click()
    await expect(card.getByRole('alertdialog', { name: 'Sync and Go to' })).toContainText('MOVES')
    await card.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).click()
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
    await expect(page.getByTestId('solve-open')).toHaveCount(0, { timeout: 10_000 })
  })

  test('in Video mode the button is greyed with the reason; Still and Expose enable it', async ({ page }) => {
    test.setTimeout(60_000)
    await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
    await page.addInitScript(() => localStorage.setItem('rf.exposureMode', 'video'))
    await page.goto('/')
    await (await tool(page, page.getByTestId('solve-open'))).click()
    const card = page.getByRole('dialog', { name: 'Plate solve' })
    const solve = card.getByRole('button', { name: /^Solve( again)?$/ })
    await expect(solve).toBeDisabled()
    await expect(card.getByRole('note').filter({ hasText: 'Use Still and Expose first' })).toBeVisible()
    // the API does not refuse, it says what to expect
    const r = await page.request.post('/api/solve')
    expect(((await r.json()) as { warning?: string }).warning).toContain('Still')
    await expect.poll(async () => (await status(page)).solve?.phase, { timeout: 15_000 }).toBe('solved')
    // the switch to Still enables it (the server's mode is what counts, so a reload or another viewer sees the same)
    await page.getByRole('radiogroup', { name: 'Exposure mode' }).getByRole('radio', { name: 'Still' }).click()
    await expectStill(page)
    await expect(solve).toBeEnabled({ timeout: 15_000 })
    await expect(card.getByRole('note').filter({ hasText: 'Use Still and Expose first' })).toHaveCount(0)
  })

  test('while it solves the card counts the seconds against the limit, and Cancel stops it', async ({ page }) => {
    test.setTimeout(60_000)
    await page.request.put('/api/debug/sim-solve-delay', { data: { seconds: 30 } })
    try {
      await page.goto('/')
      await (await tool(page, page.getByTestId('solve-open'))).click()
      const card = page.getByRole('dialog', { name: 'Plate solve' })
      const solve = card.getByRole('button', { name: /^Solve( again)?$/ })
      await expect(solve).toBeEnabled({ timeout: 15_000 })
      await solve.click()
      await expect(card).toContainText(/Solving… [1-9]\d* s of 120 s/, { timeout: 15_000 })
      await card.getByRole('button', { name: 'Cancel', exact: true }).click()
      await expect(card).toContainText('Cancelled', { timeout: 10_000 })
      expect((await status(page)).solve?.phase).toBe('cancelled')
      await expect(solve).toBeEnabled()
      // a cancelled solve is not an error, and the next one works
      await expect(card.getByRole('alert')).toHaveCount(0)
      await page.request.put('/api/debug/sim-solve-delay', { data: { seconds: 0 } })
      await solve.click()
      await expect(card).toContainText('Solved in', { timeout: 15_000 })
    } finally {
      await page.request.put('/api/debug/sim-solve-delay', { data: { seconds: 0 } })
    }
  })

  test('More has the plate solving settings: the longest focal length and the storage give a plan', async ({ page }) => {
    // the field size comes from the open camera's real sensor when there is one: the plan below is for the default sensor (11.3 mm), so no camera
    await page.request.post('/api/camera/close', { data: {} })
    await asLinuxBox(page) // a Mac or Windows app greys the settings (the solver is not offered there)
    await page.goto('/')
    await page.getByRole('tab', { name: /^More/ }).click()
    const sum = page.locator('details.disc > summary', { has: page.locator('.disc-title', { hasText: /^Plate solving$/ }) })
    await sum.click()
    await page.getByLabel('Longest focal length for plate solving in millimetres').fill('6000')
    await page.getByLabel('Storage for plate solving index files in gigabytes').fill('20')
    await page.getByRole('button', { name: 'Save' }).click()
    await expect.poll(async () => JSON.stringify(((await (await page.request.get('/api/status')).json()) as { solver: { plan: { series: number[] }; settings: { max_focal_length_mm: number } } }).solver)).toContain('"max_focal_length_mm":6000')
    await expect(page.getByText(/The storage limit leaves out/)).toBeVisible()
    // restore the default for the tests after this one
    await page.request.put('/api/solver/settings', { data: { max_focal_length_mm: 3000, max_storage_gb: 10, sensor_height_mm: 11.3 } })
  })
})

test.describe('Binning', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page); await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } }) })
  test.afterEach(async ({ page }) => { await page.request.put('/api/camera/binning', { data: { bin: 1 } }); await page.request.put('/api/ui', { data: { key: 'ui.tab', value: 'camera' } }) })

  test('the camera tab offers the binning the camera lists, and the picture and the scale follow', async ({ page }) => {
    await page.request.put('/api/optics', { data: { focal_length_mm: 2800, focal_multiplier: 1, pixel_size_um: 3.76, binning: 1 } })
    await page.goto('/')
    // the tab is this test's to choose: the page a previous test left open can write its own tab after that test's clean-up
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await page.getByText('Frame size').first().click()
    const bin = page.getByRole('radiogroup', { name: 'Binning' })
    await expect(bin).toBeVisible()
    await bin.getByText('2×2').click()
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { binning: number; width: number } }).camera.width, { timeout: 10_000 }).toBe(640)
    const st = (await (await page.request.get('/api/status')).json()) as { camera: { binning: number }; roi: { width: number; sensor_width: number } }
    expect(st.camera.binning).toBe(2)
    expect(st.roi.width).toBe(st.roi.sensor_width) // regions stay in sensor pixels
    // but what is named on the screen is the picture: a half of the sensor, not the region in sensor pixels
    await expect(page.getByTestId('size-label')).toContainText('640×480')
    await expect(page.getByText('binning 2×2 · 640×480')).toBeVisible()
    await bin.getByText('None').click()
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { width: number } }).camera.width, { timeout: 10_000 }).toBe(1280)
  })
})

test.describe('Long exposure', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
    await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 5000 } })
    await page.request.put('/api/preview', { data: { stretch: false } })
  })
  test.afterEach(async ({ page }) => {
    await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 5000 } })
    await page.request.put('/api/preview', { data: { stretch: false } })
    await page.request.put('/api/ui', { data: { key: 'ui.tab', value: 'camera' } })
  })

  test('the long exposure mode sets a long exposure and the stretch, shows progress on the picture, and video puts both back @one-viewport', async ({ page }) => {
    test.setTimeout(60_000)
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.exposureMode'))
    await page.reload()
    const mode = page.getByRole('radiogroup', { name: 'Exposure mode' })
    await expect(mode).toBeVisible()
    await mode.getByRole('radio', { name: 'Still' }).click()
    // the simulated camera exposes up to 2 s: the exposure is a long one, the stretch is on, and the picture says how far it is
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { controls: { id: string; value: number }[] } }).camera.controls.find((c) => c.id === 'exposure_us')?.value, { timeout: 10_000 }).toBeGreaterThanOrEqual(1_000_000)
    expect(((await (await page.request.get('/api/preview')).json()) as { stretch: boolean }).stretch).toBe(true)
    // the camera does not expose until asked: no picture arrives by itself; Expose takes one
    const frames = async () => ((await (await page.request.get('/api/status')).json()) as { camera: { frames: number; manual_exposure: boolean } }).camera
    await expect.poll(async () => (await frames()).manual_exposure).toBe(true)
    // nothing is exposed yet: the picture area says so instead of staying blank
    await expect(page.getByTestId('still-hint')).toContainText('nothing exposed yet')
    await page.waitForTimeout(1500)
    const f0 = (await frames()).frames
    await page.waitForTimeout(1500)
    expect((await frames()).frames, 'nothing is exposed until asked').toBe(f0)
    await expect(page.getByRole('button', { name: 'Snap', exact: true })).toHaveCount(0)
    await page.getByRole('button', { name: /^Expose/ }).click()
    await expect(page.getByRole('button', { name: /^Exposing/ })).toBeVisible({ timeout: 10_000 }) // the Expose button says it (the Still exposure widget was removed, ADR 0078)
    await expect.poll(async () => (await frames()).frames, { timeout: 15_000 }).toBe(f0 + 1)
    await expect(page.getByTestId('still-hint')).toHaveCount(0) // the picture is there now
    await expect(page.getByRole('radiogroup', { name: 'Long exposure time' })).toBeVisible()
    // Save keeps the picture of the last exposure as a file, without exposing again
    const f1 = (await frames()).frames
    // the plate solution of this picture goes into the saved file (the simulated solve has no WCS, but says what was measured and what the mount said)
    expect((await page.request.post('/api/solve')).ok()).toBe(true)
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { solve?: { phase: string } }).solve?.phase, { timeout: 15_000 }).toBe('solved')
    // the file of an earlier exposure may still be the last one: wait for a different one
    const lastFile = async () => ((await (await page.request.get('/api/status')).json()) as { capture: { last_file: string | null } }).capture.last_file
    const before = await lastFile()
    await page.getByRole('button', { name: 'Save', exact: true }).click()
    await expect.poll(async () => { const f = await lastFile(); return f !== before && /exposure_.*\.fits$/.test(f ?? '') }, { timeout: 10_000 }).toBe(true)
    const saved = ((await (await page.request.get('/api/status')).json()) as { capture: { last_file: string } }).capture.last_file
    const header = await (await page.request.get(`/files/${saved}`)).body()
    expect(header.subarray(0, 8000).toString('latin1')).toContain('plate solved by astrometry.net')
    expect((await frames()).frames, 'saving does not expose').toBe(f1)
    // Save says what it saved, rests for this exposure with its reason, and a second request writes nothing (#675)
    const chip = page.getByTestId('save-chip')
    await expect(chip).toContainText(/^Saved: exposure_.*\.fits$/)
    await expect(chip).toContainText(saved.split('/').pop()!)
    const saveBtn = page.getByRole('button', { name: /^Save/ })
    await expect(saveBtn).toBeDisabled()
    await expect(saveBtn).toHaveAccessibleDescription(/Saved\. Expose again to save another\./)
    const again = await (await page.request.post('/api/capture/last-exposure', { data: { format: 'fits' } })).json() as { already_saved?: boolean; name?: string }
    expect(again.already_saved).toBe(true)
    expect(again.name).toBe(saved.split('/').pop())
    expect(((await (await page.request.get('/api/status')).json()) as { capture: { last_file: string } }).capture.last_file, 'no second file').toBe(saved)
    await expect(chip, 'the chip goes away by itself').toHaveCount(0, { timeout: 10_000 })
    // a new exposure can be saved again
    await page.getByRole('button', { name: /^Expose/ }).click()
    await expect.poll(async () => (await frames()).frames, { timeout: 15_000 }).toBe(f1 + 1)
    await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeEnabled({ timeout: 10_000 })
    await page.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(chip).toContainText(/^Saved: exposure_.*\.fits$/)
    expect(((await (await page.request.get('/api/status')).json()) as { capture: { last_file: string } }).capture.last_file).not.toBe(saved)
    await mode.getByRole('radio', { name: 'Video' }).click()
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { controls: { id: string; value: number }[] } }).camera.controls.find((c) => c.id === 'exposure_us')?.value, { timeout: 10_000 }).toBe(5000)
    expect(((await (await page.request.get('/api/preview')).json()) as { stretch: boolean }).stretch).toBe(false)
    await expect(page.getByTestId('exposure-progress')).toHaveCount(0)
  })
})
