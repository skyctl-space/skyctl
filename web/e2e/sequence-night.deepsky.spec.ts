import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { again, activePlan, clearPlans, planWithTargets } from './plan-target'

// The Night document of the Sequence workspace.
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

async function setup(page: Page) {
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field', 'Gamma Field'])
  const cur = await activePlan(page)
  cur.form.end = { ...cur.form.end, then: 'park' }
  cur.form.targets.forEach((x: { blocks: unknown; dither?: unknown }, i: number) => {
    x.blocks = [{ enabled: true, filter: 'L', exposure_s: 120, count: 20, gain: null }, { enabled: true, filter: 'Ha', exposure_s: 300, count: 10, gain: 100 }]
    if (i === 0) x.dither = { every_frames: 3, arcsec: 5, settle_s: 5 }
  })
  const r = await again(() => page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } }))
  expect(r.status()).toBe(200)
  const ids = (await activePlan(page)).form.targets.map((x: { id: string }) => x.id) as string[]
  return { plan, ids }
}


// The Night (ds.sequence_tree in Sequence's main area, docs/project/deep-sky/cohesion/README.md): the night as one document, no map.
// a fresh load: the page was open while `setup` wrote the plan, and a change of hash alone can keep a read of the plan that began before the last write
const open = async (page: Page) => {
  await page.goto('/#/sequence')
  await page.reload()
  await expect(page.getByTestId('night')).toBeVisible()
}

test('the Night is the main area: the night strip, Start, one card a target with a row a filter, End and All night; there is no map', async ({ page }) => {
  await setup(page)
  await open(page)
  const night = page.locator('[data-slot=main] [data-panel="ds.sequence_tree"]')
  await expect(night).toBeVisible()
  await expect(page.locator('[data-panel="ds.framing"]')).toHaveCount(0)
  await expect(page.getByTestId('night-strip')).toBeVisible()
  await expect(page.getByTestId('night-start')).toContainText('wait for dark')
  const cards = page.getByTestId('night-target')
  await expect(cards).toHaveCount(3)
  await expect(cards.nth(0)).toContainText('Alpha Field')
  await expect(cards.nth(0).getByTestId('night-row')).toHaveCount(2)
  await expect(cards.nth(0).getByTestId('night-row').nth(0)).toContainText('L')
  await expect(cards.nth(0).getByTestId('night-row').nth(0)).toContainText('0 of 20 · 120 s')
  await expect(cards.nth(0).getByTestId('night-row').nth(1)).toContainText('0 of 10 · 300 s')
  await expect(page.getByTestId('night-end')).toContainText('park')
  await expect(page.getByTestId('night-triggers')).toContainText('flip 5 min after')
})

test('a row selects its step for the Inspector; Every step shows the same night as the tree and Targets brings the cards back', async ({ page }) => {
  await setup(page)
  await open(page)
  await page.getByTestId('night-target').nth(1).getByTestId('night-row').nth(1).click()
  await expect(page.getByTestId('night-target').nth(1)).toHaveAttribute('data-selected', '')
  await page.getByTestId('night-mode-steps').click()
  await expect(page.getByTestId('seq-node').first()).toBeVisible()
  await expect(page.getByTestId('night-target')).toHaveCount(0)
  await page.getByTestId('night-mode-targets').click()
  await expect(page.getByTestId('night-target')).toHaveCount(3)
})

test('the warnings of the plan are one button in the toolbar, and a target\'s own warning sits on its card', async ({ page }) => {
  const { plan } = await setup(page)
  await page.route(/\/api\/plans\/[0-9a-f-]{36}\/check/, async (route) => {
    const r = await route.fetch()
    const j = await r.json()
    const tid = (await (await page.request.get(`/api/plans/${plan}`)).json()).form.targets[1].id
    // the real check reads the sky at the clock's hour (a target below the horizon is a blocking error or a warning of its own): the test needs exactly this one
    j.blocking = []
    j.warnings = [{ key: 'plan.check.idle_gap', params: { minutes: '10', target: 'Beta Field' }, text: 'The mount waits 10 minutes before Beta Field.', target_id: tid, blocking: false }]
    await route.fulfill({ response: r, json: j })
  })
  await open(page)
  await expect(page.getByTestId('dry-chip-count')).toHaveText('1 warning')
  await expect(page.getByTestId('night-target').nth(1).getByTestId('night-target-issues')).toContainText('waits 10 minutes')
  await expect(page.getByTestId('night-target').nth(1).getByTestId('night-warn-n')).toHaveText('1 warning')
  await page.getByTestId('dry-chip').click()
  await expect(page.getByTestId('dry-chip-pop').getByTestId('dry-warnings-list')).toContainText('waits 10 minutes')
})

test('the Inspector is the only editor: a row only selects, the exposure, a filter and the target are changed there, each saved on the box', async ({ page }) => {
  const { plan } = await setup(page)
  await open(page)
  const card = page.getByTestId('night-target').nth(0)
  await card.getByTestId('night-row').nth(0).click()
  await expect(card.getByTestId('night-row').nth(0)).toHaveAttribute('data-selected', '')
  await expect(card.getByRole('button', { name: /Add a filter|Choose/ })).toHaveCount(0)
  const insp = page.getByTestId('seq-inspector')
  await insp.getByLabel('Seconds', { exact: true }).fill('180')
  await insp.getByLabel('Seconds', { exact: true }).press('Enter')
  await expect(card.getByTestId('night-row').nth(0)).toContainText('180 s')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].exposure_s).toBe(180)
  await insp.getByTestId('ds-add-step').click()
  await expect(card.getByTestId('night-row')).toHaveCount(3)
  await insp.getByTestId('ds-step').nth(2).click()
  await insp.getByTestId('insp-remove-filter').click()
  await expect(card.getByTestId('night-row')).toHaveCount(2)
  // the third target is removed from its row menu, with the undo
  await page.getByTestId('night-target').nth(2).getByTestId('night-target-menu').click()
  await page.getByTestId('plan-remove').click()
  await expect(page.getByTestId('night-target')).toHaveCount(2)
  await expect.poll(async () => (await (await page.request.get(`/api/plans/${plan}`)).json()).form.targets.length).toBe(2)
  await page.getByTestId('plan-undo-remove').click()
  await expect(page.getByTestId('night-target')).toHaveCount(3)
})

test('the order changes from the row menu and by dragging the handle; a target can be switched off', async ({ page }) => {
  await setup(page)
  await open(page)
  const names = async () => (await activePlan(page)).form.targets.map((x: { object: { name: string } }) => x.object.name)
  await page.getByTestId('night-target').nth(0).getByTestId('night-target-menu').click()
  await page.getByTestId('plan-down').click()
  await expect.poll(names).toEqual(['Beta Field', 'Alpha Field', 'Gamma Field'])
  await expect(page.getByTestId('night-target').nth(0)).toContainText('Beta Field')
  const grip = (await page.getByTestId('night-target').nth(0).getByTestId('night-grip').boundingBox())!
  const to = (await page.getByTestId('night-target').nth(1).boundingBox())!
  await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2)
  await page.mouse.down()
  await page.mouse.move(grip.x + grip.width / 2, to.y + to.height / 2, { steps: 4 })
  await page.mouse.up()
  await expect.poll(names).toEqual(['Alpha Field', 'Beta Field', 'Gamma Field'])
  await expect(page.getByTestId('night-target').nth(0)).toContainText('Alpha Field') // the page has it too, not only the box
  await page.getByTestId('night-target').nth(1).getByTestId('night-target-menu').click()
  await page.getByTestId('plan-enable').click()
  await expect.poll(async () => (await activePlan(page)).form.targets[1].enabled).toBe(false)
  await expect(page.getByTestId('night-target').nth(1).getByTestId('night-badge')).toHaveText('Off')
})

test('+ Add to the night goes to Targets, which shows the way back', async ({ page }) => {
  await setup(page)
  await open(page)
  await page.getByTestId('night-add-target').click()
  await expect(page).toHaveURL(/#\/plan$/)
  await page.getByTestId('back-to-night').click()
  await expect(page).toHaveURL(/#\/sequence$/)
  await expect(page.getByTestId('night')).toBeVisible()
})

test('the night strip\'s hour labels do not overlap, at the laptop and the upright iPad', async ({ page }) => {
  await setup(page)
  for (const size of [{ width: 1180, height: 820 }, { width: 820, height: 1180 }]) {
    await page.setViewportSize(size)
    await open(page)
    await expect(page.locator('.tn-night-hours > span').first()).toBeVisible()
    const boxes = await page.locator('.tn-night-hours > span').evaluateAll((els) => els.map((e) => { const r = e.getBoundingClientRect(); return [r.left, r.right] }))
    for (let i = 1; i < boxes.length; i++) expect(boxes[i][0]).toBeGreaterThan(boxes[i - 1][1])
  }
})

test('an iPad held upright: tapping a target opens its Inspector as a sheet inside the Night, and Close puts it away', async ({ page }) => {
  const { plan } = await setup(page)
  await page.setViewportSize({ width: 820, height: 1180 })
  await open(page)
  await expect(page.getByTestId('night-sheet')).toHaveCount(0)
  await page.getByTestId('night-target-pick').first().click()
  const sheet = page.getByTestId('night-sheet')
  await expect(sheet.getByTestId('seq-inspector')).toBeVisible()
  await sheet.getByTestId('insp-frames').fill('33')
  await sheet.getByTestId('insp-frames').press('Enter')
  await expect.poll(async () => (await (await page.request.get(`/api/plans/${plan}`)).json()).form.targets[0].blocks[0].count).toBe(33)
  await page.getByTestId('night-sheet-close').click()
  await expect(sheet).toHaveCount(0)
})
