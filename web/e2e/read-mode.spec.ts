import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The read mode of a camera is a labelled select in the Frame size section: absent for a camera with none, greyed with its reason for one with a single mode and while a
// recording runs, a choice that is remembered for the camera. The simulated cooled camera has two modes (Standard, Low noise), the colour one has one.
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown = {}) => page.request.put(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => {
  await stopCapture(page)
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
  await put(page, '/camera/read-mode', { index: 0 })
})

const openFrameSize = async (page: Page) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await page.getByText('Frame size').first().click()
}

test('a camera with no read mode shows no select', async ({ page }) => {
  await openFrameSize(page)
  await expect(page.getByLabel('Read mode')).toHaveCount(0)
  expect((await put(page, '/camera/read-mode', { index: 1 })).ok()).toBe(false)
})

test('a camera with one read mode shows the select greyed, with its reason', async ({ page }) => {
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_osc' })
  await expect.poll(async () => (await status(page)).camera?.choices?.length).toBe(1)
  await openFrameSize(page)
  const sel = page.getByLabel('Read mode')
  await expect(sel).toBeDisabled()
  await expect(page.getByText('This camera has only one read mode.')).toBeVisible()
})

test('the read mode of a camera with two is chosen, remembered, and refused while recording', async ({ page }) => {
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
  await expect.poll(async () => (await status(page)).camera?.choices?.[0]?.options?.length).toBe(2)
  await openFrameSize(page)
  const sel = page.getByLabel('Read mode')
  await expect(sel).toBeEnabled()
  await expect(sel.locator('option')).toHaveText(['Standard', 'Low noise'])
  await sel.selectOption({ label: 'Low noise' })
  await expect.poll(async () => (await status(page)).camera?.choices?.[0]?.value).toBe(1)
  // closed and opened again: the choice is applied again by itself
  await post(page, '/camera/close')
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
  await expect.poll(async () => (await status(page)).camera?.choices?.[0]?.value).toBe(1)
  await expect(page.getByLabel('Read mode')).toHaveValue('1')
  // greyed while a recording runs, with the reason; the API refuses with the same
  // (a recording that was just stopped may still be flushing: the start is tried again for a few seconds)
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'readmode', frames: 100000, format: 'ser', on_full: 'drop' })).ok(), { timeout: 15_000 }).toBe(true)
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 10_000 }).not.toBe('idle')
  await expect(page.getByLabel('Read mode')).toBeDisabled()
  await expect(page.locator('#why-choice-read_mode')).toHaveText('Not while recording.')
  const refused = await put(page, '/camera/read-mode', { index: 0 })
  expect(refused.ok()).toBe(false)
  expect(await refused.text()).toContain('capture is running')
})
