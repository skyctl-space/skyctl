import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { listView } from './equipment-list'

// The Calibration library panel of the deep-sky Equipment workspace: the solar screen's Darks and flats sheet in place, on the simulators.
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const step = (page: Page, kind: string) => page.locator(`[data-panel="ds.device_inspector"] [data-step="${kind}"]`)
const control = async (page: Page, id: string) => ((await status(page)).camera.controls as { id: string; value: number }[]).find((c) => c.id === id)!.value
const resetPlan = async (page: Page) => { for (const kind of ['dark', 'flat', 'flat_dark']) await put(page, '/calibration/plan', { kind, choice: 'default' }) }

/** A gain that no master of the library was taken at, so what a test sees does not depend on the tests before it. */
async function freeGain(page: Page, avoid: number[] = []): Promise<number> {
  const files = ((await (await page.request.get('/api/calibration')).json()).files ?? []) as { settings: { gain: number | null } }[]
  const taken = [...files.map((f) => f.settings.gain).filter((g): g is number => g != null), ...avoid]
  for (let g = 400; g >= 20; g -= 7) if (!taken.some((x) => Math.abs(x - g) <= 0.03 * Math.max(x, g))) return g
  throw new Error('no free gain')
}

let gain0 = 0
test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone does not show this panel')
  await listView(page)
  await page.goto('/')
  await resetSimulators(page)
  gain0 = await control(page, 'gain')
  await put(page, '/ui', { key: 'calibration.ready', value: {} })
  await resetPlan(page)
  await put(page, '/box', { mode: 'deepsky' })
  await page.setViewportSize({ width: 1440, height: 900 })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await stopCapture(page)
  await put(page, '/camera/control', { id: 'gain', value: gain0 })
  await put(page, '/ui', { key: 'calibration.ready', value: {} })
  await resetPlan(page)
  await put(page, '/box', { mode: 'solar' })
})

async function open(page: Page) {
  await page.goto('/#/equipment')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await page.getByTestId('eq-row-calibration').click()
  const p = panel(page, 'device_inspector')
  await expect(p.getByTestId('ds-calibration')).toBeVisible()
  return p
}
const takeDark = async (page: Page) => {
  // the deep-sky screen keeps the camera in single exposures: take the dark as it will find the camera, or the screen's own exposure would no longer fit it
  await put(page, '/camera/manual-exposure', { enabled: true })
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  await post(page, '/capture/darks', { frames: 3 })
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 60_000 }).toBe('idle')
  await expect.poll(async () => (await (await page.request.get('/api/calibration')).json()).dark.file, { timeout: 30_000 }).not.toBeNull()
}

test('the panel shows the three steps and lists the masters with what differs', async ({ page }) => {
  await takeDark(page)
  const p = await open(page)
  await expect(p.getByTestId('calline-steps').locator('[data-step]')).toHaveCount(3)
  await expect(step(page, 'dark')).toHaveAttribute('data-state', 'ready')
  await p.getByTestId('calline-library').click()
  await p.getByRole('radio', { name: 'Darks' }).click()
  const rows = p.getByRole('list', { name: 'Darks in the library' }).locator('li')
  await expect(rows.first()).toBeVisible()
  await expect(rows.filter({ hasText: 'Matches' }).first()).toBeVisible()
  // a master taken at another gain says what differs
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  await expect(rows.filter({ hasText: /Differs: .*gain/ }).first()).toBeVisible({ timeout: 15_000 })
})

test('Skip and Choose send the solar screen\'s plan request', async ({ page }) => {
  await takeDark(page)
  const p = await open(page)
  const dark = step(page, 'dark')
  const skip = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/calibration/plan'))
  await dark.getByRole('button', { name: 'Skip' }).click()
  expect((await skip).postDataJSON()).toMatchObject({ kind: 'dark' })
  await expect(dark).toHaveAttribute('data-state', 'skipped')
  await dark.getByRole('button', { name: 'Change' }).click()
  await expect(dark).toHaveAttribute('data-state', 'ready')
  await expect(p.getByTestId('calline-summary')).toContainText('dark')
})

test('Take new a dark starts the same route, and the applied switch of the library level sends its own', async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  const p = await open(page)
  await step(page, 'dark').getByRole('button', { name: 'Take new' }).click()
  const take = p.getByTestId('take-dark')
  await take.getByText('More options').click()
  await take.getByLabel('Dark frames').fill('3')
  const req = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/capture/darks'))
  await take.getByRole('button', { name: 'Start dark' }).click()
  expect((await req).postDataJSON()).toEqual({ frames: 3 })
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 60_000 }).toBe('idle')
  await expect(step(page, 'dark')).toHaveAttribute('data-state', 'ready', { timeout: 30_000 })
  await p.getByTestId('calline-library').click()
  await p.getByRole('radio', { name: 'Darks' }).click()
  const sw = p.getByRole('switch', { name: /Subtract the dark/ })
  const off = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/darks/applied'))
  const was = (await status(page)).darks.applied as boolean
  await sw.click()
  expect((await off).postDataJSON()).toEqual({ enabled: !was })
})

test('every action is greyed with its reason while a sequence runs, and the status message still opens the sheet', async ({ page }) => {
  await takeDark(page)
  const p = await open(page)
  await expect(step(page, 'dark')).toHaveAttribute('data-state', 'ready', { timeout: 15_000 })
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  await expect(step(page, 'dark')).toHaveAttribute('data-state', 'no_longer_fits', { timeout: 15_000 })
  await page.locator('.sbar-btn').click()
  const msg = page.locator('.sbar-pop').getByText('no longer fits', { exact: false })
  await expect(msg).toBeVisible()
  await page.locator('.sbar-pop').getByRole('button', { name: 'Change' }).click()
  const dlg = page.getByRole('dialog', { name: 'Darks and flats' })
  await expect(dlg).toBeVisible()
  await dlg.getByRole('button', { name: 'Done' }).click()
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'dscal', frames: 400, format: 'ser' })).ok(), { timeout: 20_000 }).toBe(true)
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 15_000 }).toBe('sequence')
  const dark = step(page, 'dark')
  for (const name of ['Take new', 'Choose', 'Skip']) await expect(dark.getByRole('button', { name })).toBeDisabled()
  await expect(dark).toContainText('Stop the recording first')
  await expect(p).toContainText('Locked while recording')
  await stopCapture(page)
  const files = (await (await page.request.get('/api/files')).json()) as { files?: { path: string }[] }
  for (const f of files.files ?? []) if (f.path.includes('dscal')) await page.request.delete(`/api/files/${f.path}`)
})
