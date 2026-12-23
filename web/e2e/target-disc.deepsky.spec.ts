import { expect, Page, test } from '@playwright/test'
import fs from 'node:fs'
import path from 'node:path'
import { resetSimulators, stopCapture } from './reset'
import { clearPlans, makeObject } from './plan-target'

// A target has its number AND its colour (DESIGN.md, "Target colours"): five colours by plan order, the sixth is the first again, all red in the red theme.
// With SKYCTL_DISC_SHOTS=<folder> the test also writes the screens at 1180 x 820 (the pull request shows them beside the mockups).
const NAMES = ['California Nebula', 'Rosette Nebula', 'Horsehead', 'Pleiades', 'Bode Galaxy', 'Whirlpool']
const COLOURS = ['rgb(232, 137, 79)', 'rgb(95, 216, 238)', 'rgb(180, 140, 255)', 'rgb(92, 154, 50)', 'rgb(242, 245, 155)', 'rgb(232, 137, 79)']

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Night cards and the plan list are drawn for a wide screen')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await stopCapture(page)
  await clearPlans(page)
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const fills = (page: Page, scope: string) => page.locator(`${scope} [data-testid=target-disc]`).evaluateAll((els) => els.map((e) => getComputedStyle(e).backgroundColor))

async function shot(page: Page, name: string) {
  const dir = process.env.SKYCTL_DISC_SHOTS
  if (!dir) return
  fs.mkdirSync(dir, { recursive: true })
  await page.screenshot({ path: path.join(dir, `${name}.png`), scale: 'css' })
}

test('six targets wear the five colours with their numbers, then red in the red theme', async ({ page }) => {
  await page.setViewportSize({ width: 1180, height: 820 })
  const targets = []
  for (const [i, name] of NAMES.entries()) targets.push({ object: { id: await makeObject(page, name, 10 + i * 20, 41 - i * 5) }, blocks: [{ filter: '', exposure_s: 120, count: 40 }] })
  const made = await page.request.post('/api/plans', { data: { name: 'Autumn night', form: { targets } } })
  expect(made.status()).toBe(201)
  await page.request.put('/api/plans/active', { data: { id: (await made.json()).id } })
  for (const theme of ['night', 'red']) {
    await page.request.put('/api/ui', { data: { key: 'ui.theme', value: theme } })
    const want = theme === 'red' ? NAMES.map(() => 'rgb(255, 0, 0)') : COLOURS
    await page.goto('/')
    await page.goto('/#/sequence')
    const night = page.getByTestId('night')
    await expect(night.getByTestId('night-target')).toHaveCount(6)
    const cards = '[data-testid=night-target]'
    await expect(page.locator(`${cards} [data-testid=target-disc]`)).toHaveText(['1', '2', '3', '4', '5', '6'])
    await expect.poll(() => fills(page, cards)).toEqual(want)
    await expect(page.getByTestId('night-strip').getByTestId('tn')).toBeVisible()
    await page.locator(cards).first().evaluate((e) => e.scrollIntoView({ block: 'start' }))
    await shot(page, `sequence-${theme}`)

    await page.goto('/#/plan')
    await page.locator('.ds-rail-tabs').getByRole('tab', { name: 'Plan' }).click()
    const rows = '[data-testid=plan-rows]'
    await expect(page.locator(`${rows} [data-testid=target-disc]`)).toHaveText(['1', '2', '3', '4', '5', '6'])
    await expect.poll(() => fills(page, rows)).toEqual(want)
    // the night strip's bars wear the same colour as the rows. Only targets the night has a place for get a bar, and which those are depends on the day and
    // the hour the test runs at, so the first bar is checked against its own number, not taken to be target 1
    const bar = page.getByTestId('plan-night-strip').locator('button.tn-bar').first()
    await expect(bar).toHaveText(/^[1-6]$/)
    await expect(bar).toHaveCSS('background-color', want[Number(await bar.textContent()) - 1])
    // one lane: every bar starts at the same height (they once stacked one under another)
    await expect.poll(() => page.getByTestId('tn-lane-one').locator('button.tn-bar').evaluateAll((b) => new Set(b.map((e) => Math.round(e.getBoundingClientRect().top))).size)).toBe(1)
    await shot(page, `plan-${theme}`)
  }
})
