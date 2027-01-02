import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
// the flats this spec takes stay in the library (there is no way to delete a master), and a flat does not depend on the gain: at 2x2, which no other spec works at, they never
// become the flat of a spec that expects none (darks-flats.spec.ts)
test.beforeEach(async ({ page }) => { await put(page, '/camera/binning', { bin: 2 }) })
test.afterEach(async ({ page }) => { await put(page, '/camera/binning', { bin: 1 }); await put(page, '/camera/control', { id: 'sim_scene', value: 0 }); await stopCapture(page) })

test('after flats the sheet offers flat darks, each flat row says whether its dark matches, and they are not compulsory (issue 289)', async ({ page }) => {
  const darkBefore = (await status(page)).darks.name // a dark an earlier test left in the live view is not this test's business
  // flats on the simulator's flat scene
  await put(page, '/camera/control', { id: 'sim_scene', value: 1 })
  await put(page, '/camera/control', { id: 'exposure_us', value: 300 })
  await post(page, '/capture/flats', { frames: 3, level: 0.5 })
  await expect.poll(async () => (await status(page)).flats.available, { timeout: 60_000 }).toBe(true)
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 60_000 }).toBe('idle')

  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const row = page.locator('[data-tour="flats-darks"]')
  await row.getByRole('button', { name: 'Manage' }).click()
  await page.getByRole('button', { name: 'Library (all masters)' }).click()
  const dlg = page.getByRole('dialog', { name: 'Flats and darks' })
  // the flat row says whether a flat dark goes with it (an earlier run's dark at the same exposure counts), and nothing is compulsory
  await expect(dlg.getByTestId('flat-dark-line').first()).toContainText(/Flat dark: (matches|none)/)
  await expect(dlg.getByRole('button', { name: /Start flats/ })).toBeEnabled()
  // the cap-on prompt names the 20 frames
  await dlg.getByRole('button', { name: /Take flat darks/ }).click()
  const prompt = dlg.getByRole('alertdialog', { name: 'Flat darks' })
  await expect(prompt).toContainText('Put the cap on')
  await expect(prompt).toContainText('the number follows the exposure')
  await prompt.getByLabel('Flat dark frames').fill('3')
  const imaging = ((await status(page)).camera.controls as { id: string; value: number }[]).find((c) => c.id === 'exposure_us')!.value
  await prompt.getByRole('button', { name: 'Capture' }).click()
  // the sheet stays open while the frames are taken: wait for the run to end
  const flatFile = ((await status(page)).flats.name as string).replace('_master.png', '_master.fits')
  await expect.poll(async () => ((await (await page.request.get('/api/calibration')).json()).files as { kind: string; flat_for?: string }[]).some((f) => f.kind === 'dark' && f.flat_for === flatFile), { timeout: 60_000 }).toBe(true)
  await expect.poll(async () => (await status(page)).flats.flat_dark, { timeout: 30_000 }).toMatch(/\/darks\/dark_.*_master\.png$/)
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 60_000 }).toBe('idle')
  const after = await status(page)
  expect(after.darks.name, 'a flat dark is not the live dark').toBe(darkBefore)
  expect((after.camera.controls as { id: string; value: number }[]).find((c) => c.id === 'exposure_us')!.value).toBe(imaging)
  await expect(async () => {
    if ((await dlg.count()) === 0) {
      await row.getByRole('button', { name: 'Manage' }).click()
      await page.getByRole('button', { name: 'Library (all masters)' }).click()
    }
    await expect(dlg.getByTestId('flat-dark-line').first()).toContainText('Flat dark: matches', { timeout: 2000 })
  }).toPass({ timeout: 20_000 })
  const lib = await (await page.request.get('/api/calibration')).json()
  const flat = lib.files.find((f: { kind: string }) => f.kind === 'flat')
  expect(flat.flat_dark.match).toBe('exact')
  expect(flat.flat_exposure_us).toBeGreaterThan(0)
  await dlg.getByRole('radio', { name: 'Darks' }).click()
  await expect(dlg.getByText('Flat dark', { exact: true }).first()).toBeVisible()
  // the recorder's catalog carries the flat dark beside the dark and the flat
  await post(page, '/capture/sequence', { name: 'fd', frames: 5, format: 'ser' })
  await expect.poll(async () => (await status(page)).capture.last_file, { timeout: 30_000 }).toMatch(/seq_.*_fd\.ser$/)
  const file: string = (await status(page)).capture.last_file
  const folder = file.slice(0, file.lastIndexOf('/'))
  await expect.poll(async () => (await page.request.get(`/files/${folder}/catalog.json`)).ok(), { timeout: 20_000 }).toBe(true)
  await post(page, '/catalog/refresh', { path: folder })
  const cat = await (await page.request.get(`/files/${folder}/catalog.json`)).json()
  const mine = cat.recordings.find((r: { file: string }) => r.file === file.slice(file.lastIndexOf('/') + 1))
  expect(mine.flat_dark).toBeTruthy()
})

test('the flats target level says its range, and a value below it is raised at once with a message (issue 435)', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await page.locator('[data-tour="flats-darks"]').getByRole('button', { name: 'Manage' }).click()
  await page.getByRole('button', { name: 'Library (all masters)' }).click()
  const dlg = page.getByRole('dialog', { name: 'Flats and darks' })
  const level = dlg.getByLabel('Target level (%)')
  await expect(dlg).toContainText('At least 10 %, at most 90 %')
  await expect(level).toHaveAttribute('placeholder', '10 to 90')
  await level.fill('2')
  await level.blur()
  await expect(level).toHaveValue('10')
  await expect(dlg.getByTestId('flat-level-note')).toContainText('2 % is below the lowest target level (10 to 90 %): raised to 10 %.')
  await level.fill('30')
  await expect(dlg.getByTestId('flat-level-note')).toHaveCount(0)
  await level.fill('120')
  await level.blur()
  await expect(level).toHaveValue('90')
  await expect(dlg.getByTestId('flat-level-note')).toContainText('lowered to 90 %')
})

test('the API stays tolerant of a level outside the range and its answer carries the level it uses (issue 435)', async ({ page }) => {
  await put(page, '/camera/control', { id: 'sim_scene', value: 1 })
  const r = await post(page, '/capture/flats', { frames: 3, level: 0.02 })
  expect(r.ok()).toBe(true)
  expect(await r.json()).toMatchObject({ level: 0.1, requested_level: 0.02, level_adjusted: true, level_min: 0.1, level_max: 0.9 })
  await stopCapture(page)
})
