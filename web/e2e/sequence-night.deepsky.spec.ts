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
const open = async (page: Page) => {
  await page.goto('/#/sequence')
  await expect(page.getByTestId('night')).toBeVisible()
}

test('the Night is the main area: the night strip, Start, one card a target with a row a filter, End and All night; there is no map', async ({ page }) => {
  await setup(page)
  await open(page)
  const night = page.locator('[data-slot=main] [data-panel="ds.sequence_tree"]')
  await expect(night).toBeVisible()
  await expect(page.locator('[data-panel="ds.framing"]')).toHaveCount(0)
  await expect(page.getByTestId('night-strip')).toBeVisible()
  await expect(page.getByTestId('night-start')).toContainText('below the horizon')
  const cards = page.getByTestId('night-target')
  await expect(cards).toHaveCount(3)
  await expect(cards.nth(0)).toContainText('Alpha Field')
  await expect(cards.nth(0).getByTestId('night-row')).toHaveCount(2)
  await expect(cards.nth(0).getByTestId('night-row').nth(0)).toContainText('L')
  await expect(cards.nth(0).getByTestId('night-row').nth(0)).toContainText('20 × 120 s')
  await expect(cards.nth(0).getByTestId('night-row').nth(1)).toContainText('Gain 100')
  await expect(page.getByTestId('night-end')).toContainText('Park the mount')
  await expect(page.getByTestId('night-triggers')).toContainText('Meridian flip')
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

test('the Inspector is the only editor: a row only selects, the exposure, a filter and the target are changed in the Inspector, each saved on the box', async ({ page }) => {
  const { plan } = await setup(page)
  await open(page)
  const card = page.getByTestId('night-target').nth(0)
  // a row selects: no field of its own opens in the card, and the card has no add, remove or choose buttons
  await card.getByTestId('night-row').nth(0).click()
  await expect(card.getByTestId('night-row').nth(0)).toHaveAttribute('data-selected', '')
  await expect(page.getByTestId('night-row-edit')).toHaveCount(0)
  await expect(card.getByRole('button', { name: /Remove|Add a filter|Choose/ })).toHaveCount(0)
  const insp = page.getByTestId('seq-inspector')
  await expect(insp).toBeVisible()
  await insp.getByLabel('Seconds 1').fill('180')
  await insp.getByLabel('Seconds 1').press('Enter')
  await expect(card.getByTestId('night-row').nth(0)).toContainText('20 × 180 s')
  await expect.poll(async () => (await activePlan(page)).form.targets[0].blocks[0].exposure_s).toBe(180)
  await insp.getByTestId('ds-add-step').click()
  await expect(card.getByTestId('night-row')).toHaveCount(3)
  await insp.getByRole('button', { name: 'Remove filter 3' }).click()
  await expect(card.getByTestId('night-row')).toHaveCount(2)
  // the third target is removed in the Inspector, and the Inspector offers the undo
  await page.getByTestId('night-target').nth(2).getByTestId('night-target-pick').click()
  await page.getByTestId('seq-inspector').getByTestId('plan-remove').click()
  await expect(page.getByTestId('night-target')).toHaveCount(2)
  await expect.poll(async () => (await (await page.request.get(`/api/plans/${plan}`)).json()).form.targets.length).toBe(2)
  await page.getByTestId('plan-undo-remove').click()
  await expect(page.getByTestId('night-target')).toHaveCount(3)
})
