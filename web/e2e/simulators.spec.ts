import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// Simulated equipment is hidden in every device picker unless "Show simulators" is ticked: one setting of the box (`ui.show_simulators`), shared by all the
// pickers. One that is connected or selected stays in its list. resetSimulators turns the setting on for the other specs; this one turns it off.
const setShow = (page: import('@playwright/test').Page, value: boolean) => page.request.put('/api/ui', { data: { key: 'ui.show_simulators', value } })
const camerasTab = (page: import('@playwright/test').Page) => page.getByRole('tab', { name: /^Camera/ }).click()

test.beforeEach(async ({ page }) => { await page.goto('/'); await resetSimulators(page) })
test.afterEach(async ({ page }) => { await setShow(page, true) })

test('the camera list hides the simulator until Show simulators is ticked, and the box keeps the choice', async ({ page }) => {
  await page.request.post('/api/camera/close')
  await page.request.put('/api/ui', { data: { key: 'camera.selected', value: '' } })
  await setShow(page, false)
  await page.reload()
  await camerasTab(page)
  const pick = page.locator('#cam-pick')
  await expect(pick).toBeVisible()
  await expect(pick).not.toContainText('[simulator]')
  await expect(page.getByRole('button', { name: 'Open camera' })).toBeDisabled() // nothing real to open: no simulator is chosen for the person
  const box = page.locator('#cam-sim')
  await expect(box).not.toBeChecked()
  // the box is a target of the Gloves size
  const size = await box.boundingBox()
  expect(size!.width).toBeGreaterThanOrEqual(28)
  await box.check()
  await expect(pick).toContainText('[simulator]')
  await expect(page.getByRole('button', { name: 'Open camera' })).toBeEnabled()
  // kept on the box: after a reload it is still ticked
  await expect.poll(async () => (await (await page.request.get('/api/ui')).json())['ui.show_simulators']).toBe(true)
  await page.reload()
  await camerasTab(page)
  await expect(page.locator('#cam-sim')).toBeChecked()
  await expect(page.locator('#cam-pick')).toContainText('[simulator]')
})

test('a simulator that was chosen stays in the list when the box is unticked', async ({ page }) => {
  await page.request.post('/api/camera/close')
  await page.request.put('/api/ui', { data: { key: 'camera.selected', value: 'simulator|sim0' } })
  await setShow(page, false)
  await page.reload()
  await camerasTab(page)
  await expect(page.locator('#cam-pick')).toContainText('[simulator]')
  await expect(page.locator('#cam-pick')).toHaveValue('simulator|sim0')
})

test('the other pickers follow the same setting: filter wheel, rotator and flat cover each have the box, and none lists a simulator while it is off', async ({ page }) => {
  await page.request.post('/api/camera/close')
  await page.request.post('/api/rotator/close')
  await page.request.post('/api/filter-wheel/close')
  await page.request.post('/api/flat-cover/disconnect')
  await setShow(page, false)
  await page.reload()
  await camerasTab(page)
  for (const [title, pick] of [['Filter wheel', '#efw-pick'], ['Rotator', '#rot-pick'], ['Flat cover', '#cover-pick']] as const) {
    await page.locator('summary', { hasText: title }).first().click()
    await expect(page.locator(pick)).toBeVisible()
    await expect(page.locator(pick)).not.toContainText('[simulator]')
  }
  // ticking any one box ticks them all: it is one setting
  await page.locator('#cover-sim').check()
  await expect(page.locator('#cam-sim')).toBeChecked()
  await expect.poll(async () => (await (await page.request.get('/api/ui')).json())['ui.show_simulators']).toBe(true)
})
