import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { openColumn } from './column'
import { clearPlans, makeObject } from './plan-target'

// The Frame tab of the map panel (ds.framing, ADR 0084, slice S5) and the Last solve card (ds.last_solve): the angle is a draft until it is used, Use this
// framing is one request to the plan with Undo, an object outside the plan offers Use as target, and Solve and Sync are in Last solve only.
const NOW = Math.floor(Date.now() / 1000)
let m42 = { id: 'dso:NGC 1976', name: 'M 42', names: ['M 42', 'Orion Nebula'], kind: 'nebula', group: 'dso', source: 'user', epoch: 'j2000', ra_hours: 5.588, dec_deg: -5.39, mag: 4, size_arcmin: [85, 60], pa_deg: 35, constellation: 'Orion', match: 'designation', copies_catalogue: false }
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the Frame tab is not on a phone')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  // an object of the person's own (the simulators have no sky pack), described with the angle the catalogue would give
  m42 = { ...m42, id: await makeObject(page, 'M 42') }
  await page.route(/\/api\/sky\/objects(\?|\/)/, (r) => {
    const u = new URL(r.request().url())
    return u.pathname === '/api/sky/objects' ? json(r, 200, { objects: [m42] }) : json(r, 200, { object: m42, visibility: vis })
  })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

test('Frame opens on the Frame tab; an object outside the plan offers Use as target, then the angle is used with Undo', async ({ page }) => {
  await page.goto('/#/frame')
  await expect(page.getByTestId('ds-panelbox')).toBeVisible()
  await expect(page.getByTestId('ds-tab-frame').first()).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByTestId('frame-empty')).toBeVisible()
  await page.getByTestId('ds-search-input').fill('m42')
  await page.getByTestId('ds-search-result').click()
  await expect(page.getByTestId('frame-name')).toHaveText('M 42')
  await expect(page.getByTestId('frame-not-in-plan')).toBeVisible()
  await expect(page.getByText(/mosaic/i)).toHaveCount(0) // nothing is promised for later
  // looking changed no plan
  expect(((await (await page.request.get('/api/plans')).json()).plans ?? [])).toHaveLength(0)
  await page.getByTestId('plan-use-target').click()
  await expect(page.getByTestId('frame-use')).toContainText('Use this framing for target 1')
  await expect(page.getByTestId('frame-use')).toBeDisabled()
  // the angle is a draft: nothing is saved until it is used
  await page.getByTestId('frame-angle-more').click()
  await page.getByTestId('frame-angle-more').click()
  await expect(page.getByTestId('frame-angle')).toHaveValue('2')
  const angle = async () => (await (await page.request.get('/api/plans')).json())
  const planAngle = async () => { const l = await angle(); const id = l.active ?? l.plans?.[0]?.id; const d = await (await page.request.get(`/api/plans/${id}`)).json(); return d.form?.targets?.[0]?.framing?.angle_deg ?? null }
  expect(await planAngle()).toBeNull()
  await page.getByTestId('frame-along').click()
  await expect(page.getByTestId('frame-angle')).toHaveValue('35')
  await page.getByTestId('frame-use').click()
  await expect(page.getByTestId('frame-used')).toContainText('target 1')
  await expect.poll(planAngle).toBe(35)
  await page.getByTestId('frame-undo').click()
  await expect.poll(planAngle).toBeNull()
})

test('the Target tab has a Frame this button, Go there now asks first, and Solve and Sync are in Last solve only', async ({ page }) => {
  await page.goto('/#/plan')
  await page.getByTestId('ds-search-input').fill('m42')
  await page.getByTestId('ds-search-result').click()
  await expect(page.getByTestId('ds-tab-target').first()).toHaveAttribute('aria-selected', 'true')
  await page.getByTestId('ds-to-frame').click()
  await expect(page.getByTestId('frame-tab')).toBeVisible()
  const gotos: unknown[] = []
  await page.route('**/api/mount/goto**', (r) => { gotos.push(r.request().postData()); return r.continue() })
  await page.getByTestId('frame-tab').getByRole('button', { name: /Go to/ }).first().click()
  // the first press only asks the server what the Go to would do (check_only): nothing is sent that moves
  for (const b of gotos) expect(String(b)).toContain('check_only')
  await page.goto('/#/frame')
  await openColumn(page)
  await expect(page.getByTestId('ds-last-solve')).toBeVisible()
  await expect(page.getByTestId('ds-solve')).toBeVisible()
  await page.goto('/#/sequence')
  await expect(page.getByTestId('ds-solve')).toHaveCount(0)
})
