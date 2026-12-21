import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { activePlan, clearPlans, planWithTargets } from './plan-target'

// The Sequence toolbar (docs/project/deep-sky/shell.md): Save says the plan is already saved, Undo and Redo put back the changes made from this page, each greyed with its reason.
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const bar = (page: Page) => page.locator('.ws-tools')

/** A plan of one target with one block of 20 frames. */
async function onePlan(page: Page) {
  const { plan } = await planWithTargets(page, ['Alpha Field'])
  const cur = await activePlan(page)
  cur.form.targets[0].blocks = [{ enabled: true, filter: 'L', exposure_s: 120, count: 20, gain: null }]
  const r = await page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })
  expect(r.status()).toBe(200)
}

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'there is no Sequence on a phone')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }, info) => {
  if (info.project.name.includes('phone')) return
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await stopCapture(page)
  await clearPlans(page)
  await page.evaluate(() => new Promise<void>((ok) => { const r = indexedDB.open('skyctl'); r.onsuccess = () => { const tx = r.result.transaction('device', 'readwrite'); tx.objectStore('device').delete('layouts'); tx.oncomplete = () => { r.result.close(); ok() } } }))
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('with no plan the three buttons are greyed with the reason', async ({ page }) => {
  await page.goto('/#/sequence')
  await expect(bar(page).getByTestId('seq-save')).toBeDisabled()
  await expect(bar(page).getByTestId('seq-undo')).toBeDisabled()
  await expect(bar(page).getByTestId('seq-redo')).toBeDisabled()
  await expect(bar(page).getByTestId('seq-bar-saved')).toHaveText('No plan yet')
  await expect(bar(page).getByTestId('seq-bar-why')).toContainText('no plan')
})

test('Save says the plan is saved; Undo puts back the page\'s change with the revision, Redo does it again, and a change from elsewhere ends them', async ({ page }) => {
  await onePlan(page)
  const first = await activePlan(page)
  await page.goto('/#/sequence')
  await expect(bar(page).getByTestId('seq-save')).toBeDisabled()
  await expect(bar(page).getByTestId('seq-bar-saved')).toContainText(`revision ${first.rev}`)
  await expect(bar(page).getByTestId('seq-undo')).toBeDisabled()
  await expect(bar(page).getByTestId('seq-bar-why')).toContainText('Nothing to undo')
  // a change from the Inspector
  await page.getByRole('tab', { name: 'Sequence tree' }).click()
  await panel(page, 'sequence_tree').locator('[data-kind="expose"]').first().getByTestId('seq-pick').first().click()
  await page.getByRole('tab', { name: 'Inspector' }).click()
  const frames = panel(page, 'inspector').getByTestId('insp-field-count').getByRole('textbox')
  const before = (await activePlan(page)).form.targets[0].blocks[0].count
  await frames.fill('77')
  await frames.press('Enter')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].count).toBe(77)
  await expect(bar(page).getByTestId('seq-undo')).toBeEnabled()
  await expect(bar(page).getByTestId('seq-redo')).toBeDisabled()
  const puts: string[] = []
  page.on('request', (r) => { if (r.method() === 'PUT' && /\/api\/plans\/[0-9a-f-]{36}$/.test(r.url())) puts.push(r.headers()['if-match'] ?? '') })
  await bar(page).getByTestId('seq-undo').click()
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].count).toBe(before)
  expect(puts).toHaveLength(1)
  expect(puts[0]).toMatch(/^"\d+"$/)
  await expect(bar(page).getByTestId('seq-redo')).toBeEnabled()
  await expect(bar(page).getByTestId('seq-undo')).toBeDisabled()
  await bar(page).getByTestId('seq-redo').click()
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].count).toBe(77)
  await expect(bar(page).getByTestId('seq-undo')).toBeEnabled()
  // another device changes the plan: the page's history no longer applies, and the button says why
  const cur = await activePlan(page)
  cur.form.targets[0].note = 'from elsewhere'
  const r = await page.request.put(`/api/plans/${cur.id}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })
  expect(r.status()).toBe(200)
  await page.reload()
  await expect(bar(page).getByTestId('seq-undo')).toBeDisabled()
})

test('a change that was not the page\'s own (read again from the box) is never undone over', async ({ page }) => {
  await onePlan(page)
  await page.goto('/#/sequence')
  await page.getByRole('tab', { name: 'Sequence tree' }).click()
  await panel(page, 'sequence_tree').locator('[data-kind="expose"]').first().getByTestId('seq-pick').first().click()
  await page.getByRole('tab', { name: 'Inspector' }).click()
  const frames = panel(page, 'inspector').getByTestId('insp-field-count').getByRole('textbox')
  await frames.fill('31')
  await frames.press('Enter')
  await expect(bar(page).getByTestId('seq-undo')).toBeEnabled()
  // the box's plan moves on behind the page's back; the page reads it again (Plan's tab sets showPlans)
  const cur = await activePlan(page)
  cur.form.targets[0].note = 'elsewhere'
  expect((await page.request.put(`/api/plans/${cur.id}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })).status()).toBe(200)
  await page.goto('/#/plan')
  await page.goto('/#/sequence')
  await expect(bar(page).getByTestId('seq-undo')).toBeDisabled()
  await expect(bar(page).getByTestId('seq-bar-why')).toContainText('changed elsewhere')
})
