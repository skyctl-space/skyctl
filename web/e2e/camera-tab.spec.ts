import { expect, Page, test } from '@playwright/test'
import { resetSimulators, tool } from './reset'

// The filter wheel, the rotator and the flat cover connect on their own: the Camera tab shows them with no camera open, and the
// "What are you imaging?" picker keeps its place at the top whether a camera is open or not.
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await post(page, '/filter-wheel/close'); await post(page, '/rotator/close'); await post(page, '/flat-cover/disconnect')
})
test.afterEach(async ({ page }) => { await post(page, '/filter-wheel/close'); await post(page, '/rotator/close'); await post(page, '/flat-cover/disconnect') })

test('with no camera the Camera tab still offers the filter wheel, the rotator and the flat cover', async ({ page }) => {
  expect((await post(page, '/camera/close')).ok()).toBe(true)
  await expect.poll(async () => (await status(page)).camera, { timeout: 10_000 }).toBeNull()
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(page.getByRole('button', { name: 'Open camera' })).toBeVisible()
  for (const title of ['Filter wheel', 'Rotator', 'Flat cover']) {
    await expect(page.locator('summary', { hasText: title })).toBeVisible()
  }
  // the wheel connects with no camera open
  await page.locator('summary', { hasText: 'Filter wheel' }).click()
  expect((await post(page, '/filter-wheel/open', { driver: 'simulator', id: '0' })).ok()).toBe(true)
  await expect.poll(async () => (await status(page)).filter_wheel?.name, { timeout: 10_000 }).toBeTruthy()
  expect((await status(page)).camera).toBeNull()
})

test('the profile picker is on the tab with and without a camera (the first row of Setup once a camera is open)', async ({ page }) => {
  const reach = async () => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    const row = page.locator('.profile-pick > summary')
    if (await row.count()) await row.click()
    await expect(page.getByLabel('What are you imaging?')).toBeVisible()
  }
  expect((await post(page, '/camera/close')).ok()).toBe(true)
  await expect.poll(async () => (await status(page)).camera, { timeout: 10_000 }).toBeNull()
  await reach()
  expect((await post(page, '/camera/open', { driver: 'simulator', id: 'sim0' })).ok()).toBe(true)
  await expect.poll(async () => (await status(page)).camera?.name, { timeout: 15_000 }).toBeTruthy()
  await reach()
  // with a camera it is the first row after the Setup heading
  await expect(page.locator('.setup-group > h3 + details')).toHaveClass(/profile-pick/)
})

test('the rail has Filter wheel and Flat cover buttons only while those devices are connected, and the cards hold the controls', async ({ page }) => {
  await post(page, '/flat-cover/disconnect')
  await page.goto('/')
  await expect(page.getByTestId('filterwheel-open')).toHaveCount(0)
  await expect(page.getByTestId('flatcover-open')).toHaveCount(0)
  expect((await post(page, '/filter-wheel/open', { driver: 'simulator', id: '0' })).ok()).toBe(true)
  expect((await post(page, '/flat-cover/connect', { driver: 'simulator', id: '0' })).ok()).toBe(true)
  await expect(await tool(page, page.getByTestId('filterwheel-open'))).toBeVisible()
  await expect(await tool(page, page.getByTestId('flatcover-open'))).toBeVisible()
  await (await tool(page, page.getByTestId('filterwheel-open'))).click()
  const card = page.getByTestId('filterwheel-card')
  await expect(card).toBeVisible()
  const slot2 = card.getByRole('group', { name: 'Filters' }).getByRole('button').nth(1)
  await slot2.click()
  await expect(slot2).toHaveAttribute('aria-pressed', 'true', { timeout: 15_000 })
  // one card at a time. The vitals row (ADR 0078) takes 45 px from the picture, so the card can sit over the tools drawer: the click goes to the button itself
  await (await tool(page, page.getByTestId('flatcover-open'))).dispatchEvent('click')
  await expect(card).toHaveCount(0)
  const cover = page.getByTestId('flatcover-card')
  await expect(cover.getByRole('button', { name: 'Open cap' })).toBeVisible()
  await cover.getByRole('button', { name: 'Open cap' }).click()
  await expect.poll(async () => (await status(page)).flat_cover?.cap, { timeout: 20_000 }).toBe('open')
  // disconnecting takes the buttons away
  await post(page, '/filter-wheel/close'); await post(page, '/flat-cover/disconnect')
  await expect(page.getByTestId('filterwheel-open')).toHaveCount(0)
  await expect(page.getByTestId('flatcover-open')).toHaveCount(0)
})
