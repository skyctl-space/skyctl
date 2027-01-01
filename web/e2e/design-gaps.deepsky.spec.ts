import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { clearPlans, planWithTargets } from './plan-target'
import { night, NIGHT, stubNight } from './monitor-night'

// The small items of the design gap (docs/project/design-gap-2026-12-22.md): 13 px buttons, the status bar's facts, the Equipment list's badges and task tiles,
// Connect buttons without driver names, and the night strip on the phone. The night is stubbed (monitor-night.ts); the box is the simulators.
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const fontSize = (page: Page, selector: string) => page.locator(selector).first().evaluate((e) => getComputedStyle(e).fontSize)

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await put(page, '/site', { latitude: 40, longitude: -105 })
  await put(page, '/box', { mode: 'deepsky' })
  night.on = false
  night.idle = false
})
test.afterEach(async ({ page }) => {
  night.on = false
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await clearPlans(page)
  await put(page, '/box', { mode: 'solar' })
})

test('buttons are 13 px in deep sky, and the solar screen keeps its size', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the wide screen')
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/equipment')
  // a tile's button and a list row: the two that took the solar 0.95rem (15.2 px)
  expect(await fontSize(page, '.ds [data-testid="eq-open-polar"]')).toBe('13px')
  await page.getByTestId('eq-view-list').click()
  expect(await fontSize(page, '.ds [data-testid="eq-row-camera"]')).toBe('13px')
  await put(page, '/box', { mode: 'solar' })
  await page.evaluate(() => localStorage.setItem('rf-ui-size', 'gloves')) // the solar sheet at Gloves, its own size (the deep-sky projects are Automatic)
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toHaveCount(0)
  // the solar sheet is not touched: a plain button there is still 0.95rem
  expect(await page.evaluate(() => { const b = document.body.appendChild(document.createElement('button')); const px = getComputedStyle(b).fontSize; b.remove(); return px })).toBe('15.2px')
})

test('the status bar says guiding, the Moon, the free space, the clock and the box', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the wide screen')
  night.on = true
  night.idle = true
  await stubNight(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/monitor')
  await page.reload() // the stubbed status is wired into a new socket
  const bar = page.locator('.sbar')
  await expect(bar.locator('[data-fact="box"]')).toHaveText('skybox')
  // a message takes the left part of the bar: dismiss what an earlier test left on the box
  await expect(async () => {
    const dismiss = bar.getByRole('button', { name: 'Dismiss', exact: true })
    if (await dismiss.count()) await dismiss.first().click()
    await expect(bar.locator('[data-fact="guiding"]')).toBeVisible({ timeout: 500 })
  }).toPass()
  await expect(bar.locator('[data-fact="guiding"]')).toHaveText('Guiding 0.62″')
  await expect(bar.locator('[data-fact="moon"]')).toHaveText(`Moon ${Math.round(NIGHT.moon.illuminated * 100)} %`)
  await expect(bar.locator('[data-fact="free"]')).toContainText('free')
  await expect(bar.locator('[data-fact="clock"]')).toHaveText(/\d{1,2}:\d{2}/)
  await expect(bar.locator('[data-fact="box"]')).toHaveText('skybox')
})

test('the Equipment list has one badge per row, the tiles say Start and wait for a run, and Connect names no driver', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the wide screen')
  await post(page, '/focuser/close')
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/equipment')
  await expect(page.getByTestId('eq-open-autofocus')).toHaveText('Start')
  await expect(page.getByTestId('eq-open-autofocus')).toBeEnabled()
  await page.getByTestId('eq-view-list').click()
  await expect(page.getByTestId('eq-row-camera').locator('.badge')).toHaveText('Connected')
  await expect(page.getByTestId('eq-state-calibration')).toHaveText(/missing|Done|Redo/)
  await page.getByTestId('eq-row-focuser').click()
  const connect = page.getByTestId('eq-inspector').getByRole('button', { name: /^Connect / })
  await expect(connect.first()).toBeVisible()
  for (const text of await connect.allTextContents()) expect(text).not.toContain('[')

  night.on = true
  await stubNight(page)
  await page.reload()
  await page.getByTestId('eq-view-picture').click()
  await expect(page.getByTestId('eq-open-autofocus')).toBeDisabled()
  await expect(page.getByTestId('eq-before')).toContainText('these wait for it to end')
})

test('the phone status draws the night strip, read only', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone project only')
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  expect(plan).toBeTruthy()
  night.on = true
  await stubNight(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.reload()
  await page.getByTestId('ds-nav-glance').click()
  const strip = page.getByTestId('ps-night')
  await expect(strip.locator('.tn-bar')).toHaveCount(2)
  await expect(strip.locator('.tn-bar').first()).toContainText('Alpha Field')
  await expect(strip.getByRole('button')).toHaveCount(0)
  expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)).toBe(0)
})
