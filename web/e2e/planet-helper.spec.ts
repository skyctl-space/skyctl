import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The planet helper (issue #680): a button in the Camera tab next to the profile picker opens a floating card on the picture. States (the mockup
// "A" of docs/project/mockups-planetary-helper-2026-12-18): nothing measured, measuring (a thin bar), result, applied (before and after, Undo), the
// planet not on the frame, too dim, frame rate out of reach, and the button greyed with its reason off the Planet profile (ADR 0021). The arithmetic is
// in the unit tests (`recommend.rs`, with the numbers of the Jupiter session of 2026-12-17).
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
type St = { sun: { radius: number } | null; roi: { x: number; y: number; width: number; height: number }; camera: { controls: { id: string; value: number }[] } }
const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as St
const control = async (page: Page, id: string) => (await status(page)).camera.controls.find((c) => c.id === id)!.value

async function toPlanet(page: Page) {
  await put(page, '/profile', { id: 'planet' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 3 })
  await expect.poll(async () => (await status(page)).sun != null, { timeout: 20_000 }).toBe(true)
}
async function openCard(page: Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await page.locator('.profile-pick > summary').click()
  await page.getByTestId('planet-helper-button').click()
  const card = page.getByTestId('planet-helper-card')
  await expect(card).toBeVisible()
  return card
}
const state = (page: Page) => page.getByTestId('planet-helper')

test.beforeEach(async ({ page }) => { await resetSimulators(page); await put(page, '/ui', { key: 'ui.tab', value: 'camera' }) })
test.afterEach(async ({ page }) => {
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/camera/roi', { fraction: 1 })
  await put(page, '/camera/control', { id: 'exposure_us', value: 2000 })
  await put(page, '/profile', { id: 'sun_ha' })
  await stopCapture(page)
})

test('off the Planet profile the button is greyed with its reason written under it, and the API still answers', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await page.locator('.profile-pick > summary').click()
  const b = page.getByTestId('planet-helper-button')
  await expect(b).toBeVisible()
  await expect(b).toBeDisabled()
  await expect(page.getByText(/Choose the Planet profile above/)).toBeVisible()
  expect(await b.getAttribute('aria-describedby')).toBe('why-planet-helper')
  const r = await (await page.request.get('/api/helper/planet')).json()
  expect(r.applies).toBe(false)
  // choosing Planet makes it available
  await put(page, '/profile', { id: 'planet' })
  await expect(b).toBeEnabled()
})

test('the card opens from the button, floats over the picture, and nothing changes until Apply', async ({ page }) => {
  await toPlanet(page)
  const before = await status(page)
  const card = await openCard(page)
  await expect(state(page)).toHaveAttribute('data-state', 'first')
  await expect(card.getByText(/It only proposes/)).toBeVisible()
  await expect(card.getByRole('button', { name: /^Measure/ })).toBeEnabled({ timeout: 15_000 })
  // the key is written on the button and works only while the card is open
  await expect(card.getByRole('button', { name: /^Measure/ }).locator('kbd')).toHaveText('M')
  expect((await status(page)).roi.width).toBe(before.roi.width)
  // Escape closes it; the keys then do nothing
  await page.keyboard.press('Escape')
  await expect(card).toHaveCount(0)
  await page.keyboard.press('m')
  await page.waitForTimeout(1500)
  await expect(card).toHaveCount(0)
  expect(await control(page, 'exposure_us')).toBe(2000)
})

test('measure with the key, a thin bar while it runs, the result with four reasons, Apply, then Undo @one-viewport', async ({ page }) => {
  test.setTimeout(150_000)
  await toPlanet(page)
  const [e0, g0] = [await control(page, 'exposure_us'), await control(page, 'gain')]
  const r0 = (await status(page)).roi
  const card = await openCard(page)
  await expect(card.getByTestId('planet-helper-measure')).toBeEnabled({ timeout: 15_000 })
  await page.keyboard.press('m')
  await expect(state(page)).toHaveAttribute('data-state', 'measuring')
  await expect(card.getByRole('progressbar')).toBeVisible()
  await expect(card.getByRole('button', { name: 'Stop and put the settings back' })).toBeVisible()
  // measuring, the card is a thin bar: it leaves most of the stage free, and never covers the middle of the picture where the planet is
  const stage = (await page.locator('.live').boundingBox())!
  const box = (await card.boundingBox())!
  expect(box.height).toBeLessThan(stage.height * 0.6) // a thin bar, not a card (on a short picture the bar's top edge can pass the centre line: the vitals row took 45 px)
  expect(box.y + box.height).toBeGreaterThan(stage.y + stage.height * 0.85) // docked at the bottom, leaving the middle free
  await expect(state(page)).toHaveAttribute('data-state', 'result', { timeout: 100_000 })
  const steps = card.getByTestId('planet-helper-step')
  await expect(steps).toHaveCount(4)
  await expect(card.getByText(/up to [\d.]+ ms/)).toBeVisible()
  await expect(card.getByText(/[\d.]+ ms · gain \d+/)).toBeVisible()
  await expect(card.getByText(/keeps it in the middle with room for drift/)).toBeVisible()
  // the camera is as it was: it only proposed
  expect([await control(page, 'exposure_us'), await control(page, 'gain')]).toEqual([e0, g0])
  expect((await status(page)).roi.width).toBe(r0.width)
  // Apply (the key A, written on the button)
  await expect(card.getByTestId('planet-helper-apply').locator('kbd')).toHaveText('A')
  await page.keyboard.press('a')
  await expect(state(page)).toHaveAttribute('data-state', 'applied')
  const t = card.getByTestId('planet-helper-applied')
  await expect(t).toContainText('Before')
  await expect(t).toContainText('Now')
  await expect(t).toContainText(`${r0.width} × ${r0.height}`)
  await expect.poll(async () => (await status(page)).roi.width, { timeout: 10_000 }).toBeLessThan(r0.width)
  // Undo puts all three back
  await card.getByTestId('planet-helper-undo').click()
  await expect.poll(async () => (await status(page)).roi.width, { timeout: 10_000 }).toBe(r0.width)
  await expect.poll(async () => control(page, 'gain'), { timeout: 10_000 }).toBe(g0)
  expect(await control(page, 'exposure_us')).toBe(e0)
})

test('Stop puts the exposure and gain back', async ({ page }) => {
  test.setTimeout(120_000)
  await toPlanet(page)
  const [e0, g0] = [await control(page, 'exposure_us'), await control(page, 'gain')]
  const card = await openCard(page)
  await expect(card.getByTestId('planet-helper-measure')).toBeEnabled({ timeout: 15_000 })
  await card.getByTestId('planet-helper-measure').click()
  await expect(state(page)).toHaveAttribute('data-state', 'measuring')
  await card.getByRole('button', { name: 'Stop and put the settings back' }).click()
  await expect(card.getByText(/Stopped: the exposure and gain are back/)).toBeVisible({ timeout: 30_000 })
  expect([await control(page, 'exposure_us'), await control(page, 'gain')]).toEqual([e0, g0])
})

test('no planet in the picture: the card says so and Measure waits', async ({ page }) => {
  await put(page, '/profile', { id: 'planet' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 1 }) // a flat field: no disc
  const card = await openCard(page)
  await expect(state(page)).toHaveAttribute('data-state', 'fail_noplanet', { timeout: 15_000 })
  await expect(card.getByTestId('planet-helper-noplanet')).toContainText('No planet found in the picture')
  await expect(card.getByTestId('planet-helper-measure')).toBeDisabled()
})

test('too dim and a frame rate out of reach are said in words, with what to try', async ({ page }) => {
  await toPlanet(page)
  const msg = (key: string, text: string) => ({ key, params: {}, text })
  const base = {
    applies: true, blocked: null, disc: { diameter_px: 49 }, test: { running: false },
    region: { roi: { x: 0, y: 0, width: 256, height: 192 }, frame_width: 256, frame_height: 192, whole_sensor: false, same_as_now: false, reasons: [msg('helper.region.reason', 'The disc is 49 px across.')] },
    length: { recommended_s: 100, longest_s: 160, fps: 60, measured_fps: true, reasons: [msg('x', 'Jupiter turns slowly.')] }, length_note: null,
    apply: { region: null, exposure_us: 20000, gain: 480 },
  }
  const dim = { ...base, frame_rate: { exposure_us: 7000, max_fps: 114, fps_at_knee: 114, fell: true, link_limited: false, suggest_region: null, reasons: [msg('helper.rate.reason', 'The camera keeps 114 fps up to 7 ms.')] },
    level: { exposure_us: 20000, gain: 480, level: 0.22, saturated: 0, target: 0.7, on_target: false, end: 'LongerExposure', reasons: [msg('helper.level.longer', 'The gain is at its maximum.')] } }
  const slow = { ...base, frame_rate: { exposure_us: 1000, max_fps: 62, fps_at_knee: 62, fell: false, link_limited: true, suggest_region: { width: 320, height: 240, est_fps: 150 }, reasons: [msg('helper.rate.link_limited', 'The camera cannot reach the rate its exposure allows: it tops out at 62 fps even at 1 ms, so the link or the camera is the limit. A smaller region may help: 320 x 240 px should give about 150 fps.')] },
    level: { exposure_us: 1000, gain: 300, level: 0.7, saturated: 0, target: 0.7, on_target: true, end: 'OnTarget', reasons: [msg('helper.level.reason', 'On target.')] } }
  let answer: unknown = dim
  await page.route('**/api/helper/planet/test', (r) => r.fulfill({ json: answer }))
  const card = await openCard(page)
  await expect(card.getByTestId('planet-helper-measure')).toBeEnabled({ timeout: 15_000 })
  await card.getByTestId('planet-helper-measure').click()
  await expect(card.getByTestId('planet-helper-dim')).toContainText('The disc is too dim: at gain 480 and 20 ms it reads 22 % of full scale')
  answer = slow
  await card.getByTestId('planet-helper-measure').click()
  await expect(card.getByTestId('planet-helper-fps')).toContainText('A smaller region may help: 320 x 240 px should give about 150 fps')
})
