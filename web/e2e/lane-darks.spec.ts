import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Darks per lane (docs/project/darks-per-lane): the Dark step lists the exposures of the Record tab's recipe and takes the missing ones in one run.
// On the simulators. A gain nothing in the library was taken at, so that what a test sees does not depend on the tests before it.

const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const control = async (page: Page, id: string) => ((await status(page)).camera.controls as { id: string; value: number }[]).find((c) => c.id === id)!.value
const library = async (page: Page) => ((await (await page.request.get('/api/calibration')).json()).files ?? []) as { kind: string; settings: { gain: number | null; exposure_us: number | null } }[]

const DISC = 3000 // above 2 ms, so only an exact dark fits
let gain0 = 0, exposure0 = 0, gain = 0

async function freeGain(page: Page): Promise<number> {
  const taken = (await library(page)).map((f) => f.settings.gain).filter((g): g is number => g != null)
  for (let g = 397; g >= 20; g -= 7) if (!taken.some((x) => Math.abs(x - g) <= 0.03 * Math.max(x, g))) return g
  throw new Error('no free gain')
}

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  gain0 = await control(page, 'gain')
  exposure0 = await control(page, 'exposure_us')
  gain = await freeGain(page)
  await put(page, '/camera/control', { id: 'gain', value: gain })
  await put(page, '/camera/control', { id: 'exposure_us', value: DISC })
  await put(page, '/ui', { key: 'capture.kind', value: 'prominence' })
  await put(page, '/ui', { key: 'capture.promvid_factor', value: '8' })
  await put(page, '/ui', { key: 'capture.dark_frames', value: '3' })
  await put(page, '/ui', { key: 'calibration.ready', value: {} })
})
test.afterEach(async ({ page }) => {
  await stopCapture(page)
  await put(page, '/ui', { key: 'capture.kind', value: 'plain' })
  await put(page, '/ui', { key: 'capture.dark_frames', value: null })
  await put(page, '/ui', { key: 'calibration.ready', value: {} })
  await put(page, '/camera/control', { id: 'gain', value: gain0 })
  await put(page, '/camera/control', { id: 'exposure_us', value: exposure0 })
})

const darksAt = async (page: Page) => (await library(page)).filter((f) => f.kind === 'dark' && f.settings.gain === gain).map((f) => Math.round(f.settings.exposure_us ?? 0)).sort((a, b) => a - b)

test('the Dark step lists the lanes and one run takes the missing darks, then the camera has its settings back', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  // before Start the status bar names the lane without a dark; nothing is asked
  await expect(page.locator('.sbar')).toContainText(/no dark yet/i)
  await page.locator('.rec-row', { hasText: 'Darks and flats' }).click()
  const dlg = page.getByRole('dialog', { name: 'Darks and flats' })
  const dark = dlg.locator('[data-step="dark"]')
  await expect(dark.locator('[data-testid="lane-darks"] li')).toHaveCount(2)
  await expect(dark.getByTestId('state-dark')).toContainText('0 of 2')
  await expect(dlg.getByTestId('calline-summary')).toContainText('a dark for 0 of its 2 exposures')
  const take = dark.getByRole('button', { name: 'Take the 2 missing darks' })
  // the mockup's button wrapped to four lines in the third of a column: here it has the box's width
  expect((await take.boundingBox())!.height).toBeLessThan(62)
  await take.click()
  await expect(dlg.getByTestId('series-total')).toContainText('2 darks, 6 frames')
  await dlg.getByRole('button', { name: 'Start 2 darks' }).click()
  await expect.poll(() => darksAt(page), { timeout: 60_000 }).toEqual([DISC, DISC * 8])
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 30_000 }).toBe('idle')
  expect(await control(page, 'exposure_us')).toBe(DISC)
  expect(await control(page, 'gain')).toBe(gain)
  await expect(dark).toHaveAttribute('data-state', 'ready')
  await expect(dark.locator('[data-testid="lane-darks"] li[data-state="ok"]')).toHaveCount(2)
  await expect(page.locator('.sbar')).not.toContainText(/no dark yet/i)
})

test('a lane under 2 ms uses the nearest dark and says which', async ({ page }) => {
  await post(page, '/capture/darks', { series: [{ exposure_us: 1200, frames: 3 }] })
  await expect.poll(() => darksAt(page), { timeout: 60_000 }).toEqual([1200])
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 30_000 }).toBe('idle')
  const check = await (await post(page, '/calibration/check', { lanes: [{ name: 'short', exposure_us: 1500 }, { name: 'long', exposure_us: 2500 }] })).json()
  expect(check.lanes.map((l: { dark: { match: string } }) => l.dark.match)).toEqual(['short', 'nearest'])
})
