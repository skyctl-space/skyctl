import { expect, Page, test } from '@playwright/test'
import { asLinuxBox, resetSimulators, stopCapture } from './reset'

// Settings > Box (ADR 0056, 0060, 0061): the name is edited and saved, the mode is shown with Deep sky greyed and its reason, the ways to reach the box,
// the time zone and the box number, and the first-run setup (Finish setup while it is not done, Run setup again after).
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const boxState = async (page: Page) => (await (await page.request.get('/api/box')).json()) as { name: string; box_id: string; setup: { step: string } }

// the name the box starts each test with: a test that failed after saving its name would leave that name for the next one, and a name typed over itself
// is no change (no input event), so every test after it would fail on a Save that stays greyed
const START_NAME = 'Skybox'
test.beforeEach(async ({ page }) => { await resetSimulators(page); await put(page, '/box', { name: START_NAME }); await post(page, '/debug/sim-box-setup', { step: 'done' }) })
test.afterEach(async ({ page }) => { await stopCapture(page); await put(page, '/box', { name: START_NAME }); await post(page, '/debug/sim-box-setup', { step: 'done' }) })

test('the name is edited, discarded and saved; the list row and the box agree', async ({ page }) => {
  const before = (await boxState(page)).name
  await page.goto('/#settings/box')
  const pg = page.getByTestId('box-page')
  await expect(pg).toBeVisible()
  const name = page.getByTestId('box-name')
  await expect(name).toHaveValue(before)
  const save = page.getByTestId('box-name-save')
  await expect(save).toBeDisabled() // nothing typed
  await name.fill('Roof scope')
  await expect(save).toBeEnabled()
  await page.getByTestId('box-name-discard').click()
  await expect(name).toHaveValue(before)
  await name.fill('Roof scope')
  await save.click()
  await expect(page.getByTestId('box-name-saved')).toBeVisible()
  expect((await boxState(page)).name).toBe('Roof scope')
  // an empty name is not saved and says why
  await name.fill('')
  await expect(save).toBeDisabled()
  await expect(pg).toContainText('Give it a name.')
  await name.fill(before)
  await save.click()
  await expect.poll(async () => (await boxState(page)).name).toBe(before)
})

test('the mode shows Deep sky, labelled Beta, with solar the default; the box number and the version are there; the setup can be run again', async ({ page }) => {
  await page.goto('/#settings/box')
  const pg = page.getByTestId('box-page')
  const deep = pg.getByRole('radio', { name: 'Deep sky' })
  await expect(deep).toBeEnabled()
  await expect(deep.getByTestId('beta-badge')).toBeVisible()
  await expect(pg.getByRole('radio', { name: 'Solar and planetary' })).toBeChecked()
  await expect(page.getByTestId('box-id')).toHaveText((await boxState(page)).box_id)
  await expect(pg).toContainText('By name')
  // a box that is done offers Run setup again; it opens the wizard from the first step and moves nothing
  const run = page.getByTestId('box-setup')
  await expect(run).toHaveText('Run setup again')
  await run.click()
  await expect(page.getByTestId('setup-wizard')).toHaveAttribute('data-rerun', 'true')
  await expect(page.getByTestId('setup-name')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByTestId('setup-wizard')).toHaveCount(0)
  expect((await boxState(page)).setup.step).toBe('done')
})

test('a box whose setup is not done offers Finish setup', async ({ page }) => {
  await post(page, '/debug/sim-box-setup', { step: 'mode' })
  await page.goto('/#settings/box')
  await expect(page.getByTestId('box-setup')).toHaveText('Finish setup')
})

test('the network name is greyed with its reason while a recording runs', async ({ page }) => {
  await asLinuxBox(page) // a Mac or Windows app does not rename the computer: the field is always greyed there
  // the test box may have no host name to show: the page is given one
  await page.route('**/api/box', async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch()
    await route.fulfill({ response: r, json: { ...(await r.json()), hostname: 'testbox' } })
  })
  await page.goto('/#settings/box')
  await expect(page.getByTestId('box-host')).toBeEnabled()
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'boxpage', frames: 400, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state).not.toBe('idle')
  const host = page.getByTestId('box-host')
  await expect(host).toBeDisabled()
  await expect(page.locator(`[id="${await host.getAttribute('aria-describedby')}"]`)).toContainText('while a recording runs')
  // renaming the box is not disturbed by a recording
  await expect(page.getByTestId('box-name')).toBeEnabled()
})
