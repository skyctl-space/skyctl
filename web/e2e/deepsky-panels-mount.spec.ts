import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Mount and Rotator panels of the Deep sky screen, on the simulators. A phone has neither (panels.md).
test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the panel is not on a phone')
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/frame')
  await expect(page.getByTestId('deepsky')).toBeVisible()
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.request.post('/api/rotator/close')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const open = async (page: Page, id: string) => { await page.getByTestId(`pc-ds.${id}`).click(); await expect(panel(page, id)).not.toHaveClass(/strip/) }

test('the mount panel asks before it changes tracking', async ({ page }) => {
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  await open(page, 'mount')
  const p = panel(page, 'mount')
  await expect(p.getByRole('switch')).toBeVisible()
  const was = (await status(page)).mount.tracking as boolean
  await p.getByRole('switch').click()
  const ask = p.getByRole('alertdialog')
  await expect(ask).toBeVisible()
  expect((await status(page)).mount.tracking).toBe(was)
  await ask.getByRole('button', { name: 'Change tracking' }).click()
  await expect.poll(async () => (await status(page)).mount.tracking).toBe(!was)
  await expect(p.getByTestId('ds-mount-stop')).toBeEnabled()
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('the mount panel sets a park position, parks after the question and unparks', async ({ page }) => {
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await open(page, 'mount')
  const p = panel(page, 'mount')
  await p.getByTestId('ds-set-park').click()
  await p.getByRole('alertdialog').getByRole('button', { name: 'Set park position' }).click()
  await expect(p.getByText(/Park position: hour angle/)).toBeVisible()
  await p.getByTestId('ds-park').click()
  expect((await status(page)).mount.park).toBe('unparked') // asking moves nothing
  await p.getByRole('alertdialog').getByRole('button', { name: 'Park', exact: true }).click()
  await expect.poll(async () => (await status(page)).mount.park, { timeout: 30_000 }).toBe('parked')
  await expect(p.getByTestId('ds-park')).toBeDisabled()
  await expect(p.getByTestId('ds-set-park')).toBeDisabled()
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await p.getByTestId('ds-unpark').click()
  await expect.poll(async () => (await status(page)).mount.park).toBe('unparked')
})

test('the search for the target is greyed with its reason, asks before it moves and stops at once', async ({ page }) => {
  await page.request.post('/api/camera/close') // an earlier test may have left the camera open
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  await page.request.put('/api/site', { data: { latitude: 20, longitude: -100 } })
  await open(page, 'mount')
  const p = panel(page, 'mount')
  await p.getByText('Search for the target', { exact: true }).click()
  await expect(p.getByTestId('ds-hand-search-start')).toBeDisabled()
  await expect(p.locator('#ds-hs-why')).toBeVisible() // the reason is written under the button (no camera, or no focal length yet)
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
  await page.request.put('/api/optics', { data: { focal_length_mm: 2250, binning: 1 } })
  await expect(p.getByTestId('ds-hand-search-start')).toBeEnabled()
  await p.getByTestId('ds-hand-search-start').click()
  await expect(p.getByRole('alertdialog')).toBeVisible()
  expect((await status(page)).hand_search ?? null).toBeNull() // asking moves nothing
  await p.getByRole('alertdialog').getByRole('button', { name: 'Search around here' }).click()
  await expect.poll(async () => (await status(page)).hand_search?.state ?? '', { timeout: 30_000 }).not.toBe('')
  if ((await status(page)).hand_search?.state === 'searching') {
    await expect(p.getByTestId('ds-hand-search-line')).toContainText('Looking: place')
    await p.getByTestId('ds-hand-search-stop').click()
  }
  await expect.poll(async () => (await status(page)).hand_search?.state).not.toBe('searching')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('the rotator panel connects a rotator and turns it only after the question', async ({ page }) => {
  // absent, not greyed, without a rotator (the rail's rule); connecting is in Equipment
  await expect(panel(page, 'rotator')).toHaveCount(0)
  expect((await page.request.post('/api/rotator/open', { data: { driver: 'simulator', id: '0' } })).ok()).toBe(true)
  await open(page, 'rotator')
  const p = panel(page, 'rotator')
  await expect(p.getByTestId('rotator-angle')).toBeVisible()
  const before = (await status(page)).rotator.angle_deg as number
  await p.getByRole('button', { name: /Turn by 10 degrees/ }).click()
  const ask = p.getByRole('alertdialog')
  await expect(ask).toBeVisible()
  await ask.getByRole('button', { name: 'Turn', exact: true }).click()
  await expect.poll(async () => (await status(page)).rotator.angle_deg).not.toBe(before)
  await p.getByRole('button', { name: 'Disconnect' }).click()
  await expect(panel(page, 'rotator')).toHaveCount(0)
})
