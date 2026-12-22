import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Image history panel of the Deep sky screen on the simulators: the route answers 404 for a run that is not there, and with no run the panel says so.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/camera/close')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('the frames route has no such run for an unknown id, and the panel says so or lists the last run', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  // `active` is the plan run or the last hand run: an earlier spec on this server may have left one, so only an unknown id is asserted here
  expect((await page.request.get('/api/run/run_nothing/frames')).status()).toBe(404)
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/monitor')
  const p = page.locator('[data-panel="ds.image_history"]')
  await expect(p).toBeVisible()
  const toggle = page.getByTestId('pc-ds.image_history')
  // an open card has no chevron (cohesion K3): only a folded one is opened with it
  if ((await toggle.count()) && (await toggle.getAttribute('aria-expanded')) === 'false') await toggle.click()
  await expect(p.getByTestId('ds-history-none').or(p.getByTestId('ds-history'))).toBeVisible()
  if ((await page.request.get('/api/run/active/frames')).status() === 404) await expect(p.getByTestId('ds-history-none')).toContainText('There is no run to show')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('a hand run is listed: the frames route answers for it and the panel shows its frames', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
  await expect.poll(async () => !!(await (await page.request.get('/api/status')).json()).camera).toBe(true)
  // `status.hand_run` keeps the LAST hand run until the next one starts: an earlier spec on this server left one in state 'done' (its frames are what
  // `/api/run/active/frames` then answers), so wait for THIS run: another id, and done
  const lastId = async () => (await (await page.request.get('/api/status')).json()).hand_run?.run_id ?? null
  const before = await lastId()
  await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 2, seconds: 0.2, format: 'fits' } })).ok(), { timeout: 30_000 }).toBe(true)
  await expect.poll(async () => { const h = (await (await page.request.get('/api/status')).json()).hand_run; return h && h.run_id !== before ? h.state : 'not started' }, { timeout: 60_000 }).toBe('done')
  const r = await page.request.get('/api/run/active/frames')
  expect(r.status()).toBe(200)
  await expect.poll(async () => (await (await page.request.get('/api/run/active/frames')).json()).frames.length, { timeout: 30_000 }).toBe(2)
  // each file once, also while the page and this test read the run at the same time
  const listed = ((await (await page.request.get('/api/run/active/frames')).json()).frames as { file: string }[]).map((f) => f.file)
  expect(new Set(listed).size).toBe(listed.length)
  await page.setViewportSize({ width: 1440, height: 900 })
  // Monitor shows the line and its caption; the table of every frame is Review's (cohesion review K8)
  await page.goto('/#/monitor')
  await expect(page.locator('[data-panel="ds.image_history"]').getByTestId('ds-history')).toHaveAttribute('data-compact', '')
  await expect(page.getByTestId('ds-history-table')).toHaveCount(0)
  await page.goto('/#/review')
  const toggle = page.getByTestId('pc-ds.image_history')
  await expect(page.locator('[data-panel="ds.image_history"]')).toBeVisible()
  if ((await toggle.count()) && (await toggle.getAttribute('aria-expanded')) === 'false') await toggle.click()
  await expect(page.getByTestId('ds-history-table').locator('tbody tr')).toHaveCount(2)
})
