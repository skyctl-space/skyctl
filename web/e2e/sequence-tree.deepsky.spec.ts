import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { again, activePlan, clearPlans, planWithTargets } from './plan-target'

// The Sequence tree (ds.sequence_tree, docs/project/deep-sky/sequencer.md): the tree the box compiled from the plan, read only, in the side panel's stack. The run is
// stubbed the way plan-run-edit does it (the status says which target is in hand); the page reads, it sends nothing.
const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const nodes = (page: Page) => panel(page, 'sequence_tree').getByTestId('seq-node')
const NOW = 1_800_000_000
const overlay: { plan_run?: unknown; run_recovery?: unknown } = {}
async function patchStatus(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try { const s = JSON.parse(String(m)); for (const k of Object.keys(overlay)) s[k] = (overlay as Record<string, unknown>)[k]; ws.send(JSON.stringify(s)) } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}
const runOf = (planId: string, inHand: string, index: number) => ({
  run_id: 'run-1', plan_id: planId, plan_name: 'Orion night', state: 'imaging', target_index: index, targets_total: 3, target_id: inHand, target_name: 'Beta Field',
  message: 'Taking the frames of Beta Field', message_key: 'run.imaging', message_params: { target: 'Beta Field' }, started_unix: NOW - 600, ended_unix: null,
})

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'there is no Sequence on a phone')
  for (const k of Object.keys(overlay)) delete (overlay as Record<string, unknown>)[k]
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
async function open(page: Page) {
  await page.goto('/#/sequence')
  await page.getByTestId('night-mode-steps').click()
  await expect(panel(page, 'sequence_tree')).toBeVisible()
}

test('the tree has the three areas and the whole night, a line a step, the targets closed until chosen', async ({ page }) => {
  await setup(page)
  await open(page)
  const tree = panel(page, 'sequence_tree')
  for (const a of ['start', 'targets', 'end', 'triggers']) await expect(tree.getByTestId(`seq-area-${a}`)).toBeVisible()
  await expect(tree.getByTestId('seq-area-start')).toContainText('Unpark the mount, only if the computer parked it')
  await expect(tree.getByTestId('seq-area-start')).toContainText('below the horizon')
  await expect(tree.getByTestId('seq-area-end')).toContainText('Park the mount')
  await expect(tree.getByTestId('seq-area-triggers')).toContainText('Meridian flip')
  const targets = tree.getByTestId('seq-area-targets').locator('[data-kind="target"]')
  await expect(targets).toHaveCount(3)
  // the first (selected by default) is open, the others are closed
  await expect(targets.nth(0)).toHaveAttribute('aria-expanded', 'true')
  await expect(targets.nth(1)).toHaveAttribute('aria-expanded', 'false')
  await expect(targets.nth(0)).toContainText('Go to Alpha Field')
  await expect(targets.nth(0)).toContainText('20 × 120 s')
  await expect(targets.nth(0)).toContainText('10 × 300 s')
  await expect(targets.nth(0)).toContainText('Gain 100')
  await expect(targets.nth(0)).toContainText('Filter Ha')
  await expect(targets.nth(0)).toContainText('Dither every 3 frames')
  await expect(targets.nth(0).getByTestId('seq-totals').first()).toHaveText('30 frames, 1 h 30 min')
  await expect(tree.getByTestId('seq-read-only')).toContainText('Change the plan in the Inspector')
  // closing and opening is the person's, and is remembered while the page lives
  await targets.nth(1).getByTestId('seq-toggle').first().click()
  await expect(targets.nth(1)).toHaveAttribute('aria-expanded', 'true')
  await expect(targets.nth(1)).toContainText('Go to Beta Field')
  await targets.nth(0).getByTestId('seq-toggle').first().click()
  await expect(targets.nth(0)).toHaveAttribute('aria-expanded', 'false')
})

test('choosing a step selects its target for the Inspector, and nothing is sent', async ({ page }) => {
  await setup(page)
  const writes: string[] = []
  page.on('request', (r) => { if (r.method() !== 'GET' && r.url().includes('/api/')) writes.push(`${r.method()} ${r.url()}`) })
  await open(page)
  const tree = panel(page, 'sequence_tree')
  const beta = tree.getByTestId('seq-area-targets').locator('[data-kind="target"]').nth(1)
  await beta.getByTestId('seq-pick').first().click()
  await expect(beta.locator('> .seq-row')).toHaveAttribute('data-selected', '')
  await expect(panel(page, 'inspector').getByTestId('insp-title')).toContainText('Beta Field')
  await expect(panel(page, 'inspector').getByTestId('insp-target')).toBeVisible()
  // (the screen itself puts the camera in single exposures: not a write of the tree's)
  expect(writes.filter((w) => !/\/api\/plans\/active|ws|\/api\/camera\/(manual-exposure|control)|\/api\/preview/.test(w))).toEqual([])
})

test('a run marks the target in hand, the ones before it done and the ones after it waiting; a restart that cut it marks it interrupted', async ({ page }) => {
  const { plan, ids } = await setup(page)
  overlay.plan_run = runOf(plan, ids[1], 2)
  await patchStatus(page)
  await page.reload()
  await open(page)
  const tree = panel(page, 'sequence_tree')
  const marks = tree.getByTestId('seq-area-targets').locator('[data-kind="target"]')
  await expect(marks.nth(0)).toHaveAttribute('data-mark', 'done')
  await expect(marks.nth(1)).toHaveAttribute('data-mark', 'running')
  await expect(marks.nth(2)).toHaveAttribute('data-mark', 'waiting')
  await expect(marks.nth(1).getByTestId('seq-mark').first()).toHaveText('Running')
  // the one in hand is open by itself
  await expect(marks.nth(1)).toHaveAttribute('aria-expanded', 'true')
  await expect(tree.getByTestId('seq-read-only')).toContainText('A run holds this plan')
  overlay.run_recovery = { run_id: 'run-1', phase: 'waiting_for_resume', cause: 'power_cut', gap_s: 60, headline: 'x', headline_key: 'run.recovery.waiting', headline_params: {}, checks: [], will_move: [], waiting_for: [] }
  await page.reload()
  await page.getByTestId('night-mode-steps').click()
  await expect(marks.nth(1)).toHaveAttribute('data-mark', 'interrupted')
  await expect(marks.nth(1).getByTestId('seq-mark').first()).toHaveText('Interrupted')
  await expect(marks.nth(0)).toHaveAttribute('data-mark', 'done')
})

test('with no plan the tree says so and offers nothing to press', async ({ page }) => {
  await page.goto('/#/sequence')
  await expect(panel(page, 'sequence_tree').getByTestId('seq-none')).toContainText('No plan yet')
})
