import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { activePlan, clearPlans, longitudeUnder, planWithTargets } from './plan-target'

// Frame (the planning screens approved 2026-12-23): one target of the night at a time, the sensor rectangle dragged and turned, a draft until it is used, one
// request with Undo, Go there now to the framed centre (the server decides, ADR 0070), and Solve and Sync in Last solve only.
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const SETUP = 'Frame%20scope'

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'no Frame screen on a phone')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.put(`/api/optics/setups/${SETUP}`, { data: { focal_length_mm: 400, aperture_mm: 80 } })
  await page.request.post(`/api/optics/setups/${SETUP}/apply`)
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await clearPlans(page)
  await page.request.delete(`/api/optics/setups/${SETUP}`).catch(() => {})
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const framing = async (page: Page, i = 0) => (await activePlan(page))?.form.targets[i]?.framing ?? null
async function open(page: Page) {
  await page.goto('/#/frame')
  await expect(page.getByTestId('frame-tab')).toBeVisible()
  await expect(page.getByTestId('frame-sensor')).toBeAttached()
}

test('the night\'s targets are chips; dragging and turning the rectangle is a draft, Use writes angle and offset with one request, and Undo takes it back', async ({ page }) => {
  await planWithTargets(page, ['First', 'Second'])
  await open(page)
  await expect(page.getByTestId('frame-target')).toHaveCount(2)
  await expect(page.getByTestId('frame-target').first()).toHaveAttribute('aria-pressed', 'true')
  await expect(page.getByTestId('ds-search-input')).toHaveCount(0) // no search on this screen
  await expect(page.getByTestId('frame-use')).toBeDisabled()
  const box = (await page.getByTestId('frame-drag').boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width / 2 - 40, box.y + box.height / 2 - 20, { steps: 4 })
  await page.mouse.up()
  // left on the screen is east, up is north
  await expect.poll(async () => Number(await page.getByTestId('frame-east').inputValue())).toBeGreaterThan(0)
  expect(Number(await page.getByTestId('frame-north').inputValue())).toBeGreaterThan(0)
  await page.getByTestId('frame-knob').focus()
  await page.keyboard.press('ArrowLeft')
  await expect(page.getByTestId('frame-angle')).toHaveValue('1')
  await expect(page.getByTestId('frame-draft')).toBeVisible()
  expect(await framing(page)).not.toHaveProperty('offset_east_arcmin')
  await page.getByTestId('frame-use').click()
  await expect(page.getByTestId('frame-used')).toContainText('target 1')
  await expect.poll(async () => (await framing(page))?.angle_deg).toBe(1)
  expect((await framing(page)).offset_east_arcmin).toBeGreaterThan(0)
  await expect(page.getByTestId('frame-count')).toContainText('1 of 2')
  await page.getByTestId('frame-undo').click()
  await expect.poll(async () => (await framing(page))?.angle_deg ?? null).toBeNull()
  expect(await framing(page)).not.toHaveProperty('offset_east_arcmin')
})

test('Back to the object zeroes the offset, and another target has its own framing', async ({ page }) => {
  await planWithTargets(page, ['First', 'Second'])
  await open(page)
  await page.getByTestId('frame-east').fill('5')
  await page.getByTestId('frame-east').blur()
  await expect(page.getByTestId('frame-sensor')).toHaveAttribute('data-east', '5')
  await page.getByTestId('frame-back').click()
  await expect(page.getByTestId('frame-sensor')).toHaveAttribute('data-east', '0')
  await page.getByTestId('frame-target').nth(1).click()
  await expect(page.getByTestId('frame-name')).toHaveText('Second')
  await expect(page.getByTestId('frame-use')).toContainText('target 2')
})

test('Go there now asks first and is asked for the framed centre', async ({ page }) => {
  await page.request.put('/api/site', { data: { latitude: 40, longitude: longitudeUnder(10) } }) // Go to is greyed below the horizon
  await planWithTargets(page, ['First'])
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  await open(page)
  await page.getByTestId('frame-north').fill('6')
  await page.getByTestId('frame-north').blur()
  const sent: Record<string, unknown>[] = []
  await page.route('**/api/mount/goto', (r) => { sent.push(r.request().postDataJSON()); return json(r, 200, { would: 'refuse', kind: 'limit', reason: 'test', ra_hours: 0, dec_deg: 0, separation_sun_deg: 90, alt_deg: 10 }) })
  await page.getByTestId('frame-tab').getByRole('button', { name: /Go to/ }).first().click()
  await expect.poll(() => sent.length).toBeGreaterThan(0)
  expect(sent[0]).toMatchObject({ check_only: true, offset_north_arcmin: 6 })
})

test('Solve and Sync are in Last solve only', async ({ page }) => {
  await planWithTargets(page, ['First'])
  await open(page)
  await expect(page.getByTestId('ds-last-solve')).toBeVisible()
  await expect(page.getByTestId('ds-solve')).toBeVisible()
  await page.goto('/#/plan')
  await expect(page.getByTestId('ds-solve')).toHaveCount(0)
})
