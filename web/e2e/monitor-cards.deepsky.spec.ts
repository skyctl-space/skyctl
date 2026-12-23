import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'
import { activePlan, clearPlans, planWithTargets } from './plan-target'
import { night, stubNight } from './monitor-night'

// The Monitor as the owner approved it (docs/project/deep-sky/visual, 07-monitor and 08-monitor-focus): chips on the picture, the filmstrip, the Tonight,
// Guiding and Sky and focus cards, and in Focus assist the Focuser, Take frames and Tonight. The night is stubbed (monitor-night.ts); the box is the simulators.
const card = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone shows the picture and the status only')
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
  await page.request.put('/api/profile', { data: { id: 'other' } })
  await page.request.post('/api/focuser/close')
  await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
  const { plan } = await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  const cur = await activePlan(page)
  for (const x of cur.form.targets) x.blocks = [{ enabled: true, filter: null, exposure_s: 120, count: 20, gain: null }]
  expect((await page.request.put(`/api/plans/${plan}`, { data: { name: cur.name, form: cur.form }, headers: { 'If-Match': `"${cur.rev}"` } })).status()).toBe(200)
  night.on = true; night.idle = false
  await stubNight(page)
})
test.afterEach(async ({ page }) => {
  night.on = false
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await clearPlans(page)
  await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

for (const size of [{ name: 'iPad landscape', width: 1180, height: 820 }, { name: 'iPad portrait', width: 820, height: 1180 }, { name: 'laptop', width: 1440, height: 900 }]) {
  test(`${size.name}: a run is on the chips, the filmstrip and the three cards, with nothing cut`, async ({ page }) => {
    await page.setViewportSize({ width: size.width, height: size.height })
    await page.goto('/#/monitor')
    await page.reload() // the stubbed status is wired into a new socket, not the one the page already has
    const live = card(page, 'live_view')
    const chips = live.getByTestId('ds-run-chips')
    await expect(chips.locator('[data-chip=target]')).toContainText('California Nebula')
    await expect(chips.locator('[data-chip=target]').getByTestId('target-disc')).toHaveText('1')
    await expect(chips.locator('[data-chip=filter]')).toContainText('40 of 120')
    await expect(chips.locator('[data-chip=filter] .fil')).toHaveAttribute('data-filter', 'ha')
    await expect(chips.locator('[data-chip=stars]')).toHaveText(/\d+ stars/)
    const foot = live.getByTestId('ds-foot-chips')
    await expect(foot.locator('[data-chip=cooler]')).toHaveText('0.1 °C · 63 %')
    await expect(foot.locator('[data-chip=guide]')).toHaveText('0.62″')
    await expect(foot.locator('[data-chip=flip]')).toContainText('Flip')
    const film = live.getByTestId('ds-film')
    await expect(film.locator('[data-out]')).toHaveCount(1)
    await expect(film.locator('[data-out]')).toHaveAttribute('data-n', '35')
    // a tap shows the frame on the picture, and the chip goes back
    await film.locator('[data-n="38"]').click()
    await expect(live.getByTestId('ds-film-back')).toContainText('38')
    await live.getByTestId('ds-film-back').click()
    await expect(live.getByTestId('ds-film-back')).toHaveCount(0)
    await expect(page.getByTestId('runbar').getByTestId('target-disc')).toHaveText('1')
    if (size.width > 1000) {
      const tonight = card(page, 'monitor_tonight')
      await expect(tonight.getByTestId('tn-lane-one').getByRole('button')).toHaveCount(2)
      await expect(tonight.getByTestId('mon-next')).toContainText('flip at')
      await expect(tonight.getByTestId('mon-then')).toContainText('Beta Field')
      const guide = card(page, 'guiding')
      await expect(guide.getByTestId('pf-badge')).toContainText('Guiding')
      await expect(guide.getByTestId('ds-guide-plot')).toHaveAttribute('data-samples', /[1-9]\d+/)
      await expect(guide.getByTestId('ds-guide-rms')).toContainText('0.62″')
      const sky = card(page, 'sky_focus')
      await expect(sky.getByTestId('ds-history-caption')).toContainText('1 frame left out (cloud at')
    }
    await expect(page.locator('[data-panel="ds.run_state"]')).toHaveCount(0)
    expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  })
}

test('Focus assist swaps the column for the Focuser, Take frames and Tonight', async ({ page }) => {
  night.idle = true
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/monitor')
  await page.reload()
  await card(page, 'live_view').getByTestId('ds-fa-toggle').click()
  await expect(card(page, 'focus').getByTestId('mon-focuser-at')).toBeVisible()
  await expect(card(page, 'take_frames').getByTestId('mon-filter')).toHaveValue('Ha')
  await expect(card(page, 'take_frames').getByTestId('ds-save-frames')).toHaveText('Take 10 frames')
  await expect(card(page, 'monitor_tonight').getByTestId('mon-dark')).toBeVisible()
  await expect(card(page, 'guiding')).toHaveCount(0)
  await expect(card(page, 'sky_focus')).toHaveCount(0)
  await expect(card(page, 'live_view').getByTestId('ds-fa')).toContainText('Focus score')
  const at = await card(page, 'focus').getByTestId('mon-focuser-at').textContent()
  await card(page, 'focus').getByTestId('mon-step-10').click()
  await expect(card(page, 'focus').getByTestId('mon-focuser-at')).not.toHaveText(at!)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await card(page, 'live_view').getByTestId('ds-view-follow').click()
  await expect(card(page, 'guiding')).toBeVisible()
  await expect(card(page, 'take_frames')).toHaveCount(0)
})

test('red night: no green or blue in the Monitor\'s chips, cards and film', async ({ page }) => {
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/monitor')
  await page.reload()
  await expect(page.getByTestId('ds-film')).toBeVisible()
  await page.evaluate(() => { document.documentElement.dataset.theme = 'red' })
  const bad = await page.locator('.lv-run, [data-testid=ds-foot-chips], .film, .ws-right, .runbar').evaluateAll((roots) => {
    const out: string[] = []
    for (const root of roots) for (const el of [root, ...root.querySelectorAll('*')]) {
      const s = getComputedStyle(el)
      for (const v of [s.color, s.backgroundColor, s.borderTopColor, el instanceof SVGElement ? s.fill : '', el instanceof SVGElement ? s.stroke : '']) {
        const m = /rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)/.exec(v)
        if (m && m[4] !== '0' && (+m[2] > 8 || +m[3] > 8)) out.push(`${el.className} ${v}`)
      }
    }
    return out.slice(0, 8)
  })
  expect(bad).toEqual([])
})
