import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { activePlan, cardFor, clearPlans, makeObject, planWithTargets } from './plan-target'

// Sky limits and the star-size notice (approved 2026-12-23, docs/project/deep-sky/limits/): the horizon drawn in Settings > Site and clock, the Moon choice of a
// target and how a new target gets it, the Stars line of All night, and *Stars grew* on Monitor. The box's own judging is tested in Rust; the alert itself is a
// status the test makes the box say.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/site', { data: { latitude: 45, longitude: 10 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.put('/api/horizon', { data: { points: [] } })
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const horizon = async (page: Page) => (await (await page.request.get('/api/horizon')).json()).points

test('the horizon is drawn in Site and clock, saved on the box and said on the section; a phone only sees it', async ({ page }, info) => {
  await page.goto('/#settings/site')
  const block = page.getByTestId('horizon-block')
  await expect(block).toContainText('Not drawn')
  if (info.project.name.includes('phone')) {
    await expect(page.getByTestId('horizon-edit')).toBeDisabled()
    await expect(block).toContainText('Edit the horizon on an iPad or a laptop')
    return
  }
  await page.getByTestId('horizon-edit').click()
  await expect(page.getByTestId('horizon-editor')).toBeVisible()
  await expect(page.getByTestId('horizon-save')).toBeDisabled()
  await page.getByTestId('horizon-add').click()
  await page.getByTestId('horizon-alt').fill('36')
  await page.getByTestId('horizon-name').fill('roof')
  await expect(page.getByTestId('horizon-count')).toContainText('1 of 72 points')
  await page.getByTestId('horizon-file').setInputFiles({ name: 'h.hrz', mimeType: 'text/plain', buffer: Buffer.from('# az alt\n0 10\n90 40\n180 8\n270 25\n') })
  await expect(page.getByTestId('horizon-count')).toContainText('4 of 72 points')
  await page.getByTestId('horizon-point').nth(1).click()
  await page.getByTestId('horizon-name').fill('trees')
  await page.getByTestId('horizon-save').click()
  await expect(page.getByTestId('horizon-block')).toContainText('Drawn')
  await expect.poll(async () => (await horizon(page)).map((p: { alt_deg: number; name?: string }) => [p.alt_deg, p.name ?? ''])).toEqual([[10, ''], [40, 'trees'], [8, ''], [25, '']])
  await expect(page.getByTestId('horizon-summary')).toContainText('trees, 40°')
})

test('a new plan has the star alert on, a new target takes its Moon rule from its filters, and both are changed on Night', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone edits nothing')
  const id = await makeObject(page, 'Moon Field')
  // the list's one candidate and its card are answered here (no sky pack on the simulators); *Add to the night* is the page's own
  const object = { id, name: 'Moon Field', names: ['Moon Field'], kind: 'galaxy', group: 'dso', source: 'user', epoch: 'j2000', ra_hours: 0.7, dec_deg: 41.3 }
  await cardFor(page, id, 'Moon Field')
  await page.route('**/api/sky/tonight**', (r) => r.fulfill({ json: { site: { lat_deg: 45, lon_deg: 10 }, objects: [{ id, name: object.name, kind: object.kind, mag: 4, best_time: Date.now() / 1000, max_alt_deg: 60, hours_above: 5, meets: true, moon_separation_deg: 95, warning: null }] } }))
  await page.goto('/#/plan')
  await page.getByTestId('plan-add-to-plan').click()
  await expect.poll(async () => (await activePlan(page))?.form.targets?.[0]?.constraints?.moon_down_only ?? null).toBe(true)
  const plan = await activePlan(page)
  expect(plan.form.targets[0].object.id).toBe(id)
  expect(plan.form.rules).toMatchObject({ hfr_alert: true, hfr_rise_pct: 40, hfr_rise_frames: 5 })
  await page.goto('/#/sequence')
  await page.getByTestId('night-target-pick').click()
  await page.getByTestId('insp-advanced').locator('summary').click()
  await expect(page.getByTestId('insp-moon-down')).toHaveAttribute('aria-pressed', 'true')
  await page.getByTestId('insp-moon-far').click()
  await expect.poll(async () => (await activePlan(page)).form.targets[0].constraints).toMatchObject({ moon_min_sep_deg: 40 })
  expect((await activePlan(page)).form.targets[0].constraints.moon_down_only).toBeUndefined()
  await page.getByTestId('night-triggers').click()
  await expect(page.getByTestId('night-triggers')).toContainText('tell me when stars grow 40 %')
  await expect(page.getByTestId('insp-night')).toContainText('Tell me when they grow')
})

test('Stars grew: said on Monitor with the reason and the offer, silenced by Not now; a phone only reads it', async ({ page }, info) => {
  await planWithTargets(page, ['Beta Field'])
  let asked = 0
  await page.route(/\/api\/run\/[^/]+\/autofocus$/, (r) => { asked++; return r.fulfill({ json: { autofocus: true } }) })
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        s.plan_run = {
          run_id: 'run-g', plan_id: 'p', plan_name: 'Orion night', state: 'imaging', target_index: 1, targets_total: 1, target_id: 't1', target_name: 'Beta Field',
          message: 'Taking the frames of Beta Field', message_key: 'run.imaging', message_params: { target: 'Beta Field' }, started_unix: 1_800_000_000, ended_unix: null,
          hfr_rise: { frames: 5, hfr_px: 3.2, best_px: 2.2, rise_pct: 45, message: 'The stars have grown', message_key: 'night.hfr_rise_run', message_params: { hfr: '3.2', frames: '5', pct: '45', best: '2.2' } },
        }
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
  const frames = Array.from({ length: 12 }, (_, i) => ({ n: i + 1, file: `f${i + 1}.fits`, node: 'n', filter: 'Ha', t: new Date(Date.now() - (12 - i) * 120_000).toISOString().slice(0, 19), exposure_s: 120, temp_c: -10, hfr_px: i < 7 ? 2.2 : 3.2, fwhm_px: 3, stars: 1400, guide_rms_arcsec: 0.6 }))
  await page.route(/\/api\/run\/[^/]+\/frames$/, (r) => r.fulfill({ json: { run_id: 'run-g', frames, pending: 0 } }))
  await page.goto('/#/monitor')
  // a hash change keeps the page, and its socket was opened before the route above: only a reload is sure to be overlaid
  await page.reload()
  // the bar leads with the worst message of the box (another spec's trouble may still be there): the whole list is read. The list covers the page's
  // buttons while it is open: it is seen to open and seen to close, never toggled blindly
  const bar = page.locator('button.sbar-btn')
  await bar.click()
  await expect(page.locator('.sbar-pop').getByText(/Stars grew 45 % on Beta Field/)).toBeVisible()
  await bar.click()
  await expect(page.locator('.sbar-pop')).toHaveCount(0)
  if (info.project.name.includes('phone')) {
    await page.getByTestId('ds-nav-glance').click()
    await expect(page.getByTestId('ps-problems').locator('[data-problem="hfr"]')).toContainText('Stars grew 45 %')
    await expect(page.getByTestId('mon-grew-autofocus')).toHaveCount(0)
    return
  }
  const card = page.getByTestId('mon-grew')
  await expect(card).toContainText('best of this step 2.2')
  await expect(card.getByTestId('mon-grew-autofocus')).toBeDisabled()
  await page.goto('/#/sequence')
  await expect(page.getByTestId('ds-nav-dot-monitor')).toBeVisible()
  await page.goto('/#/monitor')
  await card.getByTestId('mon-grew-not-now').click()
  await expect(page.getByTestId('mon-grew')).toHaveCount(0)
  await expect(page.getByText(/Stars grew 45 % on Beta Field/)).toHaveCount(0)
  expect(asked).toBe(0)
})

test('the box refuses a sweep when no run goes', async ({ page }) => {
  const r = await page.request.post('/api/run/active/autofocus')
  expect(r.status()).toBe(409)
})
