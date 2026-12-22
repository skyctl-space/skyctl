import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { clearPlans, makeObject } from './plan-target'

// First-night hardening B4: a new plan's default block takes its filter from the connected wheel (its first named filter, none when no slot has a name), and the
// check says a block that names a filter the wheel does not have is a blocking problem, before the run bar says READY.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.post('/api/filter-wheel/close')
})
test.afterEach(async ({ page }) => {
  await page.request.post('/api/filter-wheel/close')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const planOf = async (page: import('@playwright/test').Page, form: object = {}) => {
  const id = await makeObject(page, 'Alpha Field')
  const made = await page.request.post('/api/plans', { data: { name: 'Plan 1', form: { targets: [{ object: { id }, blocks: [{ filter: 'L', exposure_s: 60, count: 5 }] }], ...form } } })
  expect(made.status()).toBe(201)
  return (await made.json()).id as string
}

test('with no wheel a new plan with no form names no filter; with named slots the first name', async ({ page }) => {
  const bare = await page.request.post('/api/plans', { data: { name: 'Bare' } })
  expect((await bare.json()).form.defaults.blocks[0].filter).toBeNull()
  expect((await page.request.post('/api/filter-wheel/open', { data: { driver: 'simulator', id: '0' } })).ok()).toBe(true)
  await page.request.put('/api/filter-wheel/settings', { data: { names: ['L', 'R', 'G', 'B', 'Ha'] } })
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).filter_wheel?.filters?.[0]).toBe('L')
  const named = await page.request.post('/api/plans', { data: { name: 'Named' } })
  expect((await named.json()).form.defaults.blocks[0].filter).toBe('L')
})

test('a block whose filter the wheel lacks is a blocking problem of the check until the wheel has it', async ({ page }, info) => {
  const plan = await planOf(page)
  await page.request.put('/api/plans/active', { data: { id: plan } })
  expect((await page.request.post('/api/filter-wheel/open', { data: { driver: 'simulator', id: '0' } })).ok()).toBe(true)
  await page.request.put('/api/filter-wheel/settings', { data: { names: ['Ha', 'OIII'] } })
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).filter_wheel?.filters?.[0]).toBe('Ha')
  const check = await (await page.request.get(`/api/plans/${plan}/check`)).json()
  expect(check.blocking.map((i: { key: string }) => i.key)).toContain('plan.check.filter_not_in_wheel')
  if (!info.project.name.includes('phone')) {
    await page.goto('/#/sequence')
    await expect(page.getByTestId('runbar')).toHaveAttribute('data-state', 'cannot')
  }
  await page.request.put('/api/filter-wheel/settings', { data: { names: ['L', 'Ha'] } })
  await expect.poll(async () => ((await (await page.request.get(`/api/plans/${plan}/check`)).json()).blocking as { key: string }[]).map((i) => i.key)).not.toContain('plan.check.filter_not_in_wheel')
})
