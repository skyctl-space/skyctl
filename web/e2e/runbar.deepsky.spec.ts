import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The run bar (cohesion review K2): one 48 px bar at the foot of every deep-sky workspace, a state badge, one sentence, Stop motion last and never greyed.
// The states that need a run (Running, Waiting, Needs you) are in plan-start, run-recovery, night and plan-run-edit; this is the bar itself.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => { await page.request.put('/api/box', { data: { mode: 'solar' } }) })

test('every workspace has the run bar: 48 px, a badge, Stop motion last, nothing that is not built', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone has no bar: its Run state card keeps the rescue buttons')
  await page.setViewportSize({ width: 1440, height: 900 })
  for (const ws of ['plan', 'frame', 'sequence', 'monitor', 'review', 'equipment', 'logs']) {
    await page.goto(`/#/${ws}`)
    const bar = page.getByTestId('runbar')
    await expect(bar, ws).toBeVisible()
    expect((await bar.boundingBox())!.height, ws).toBeGreaterThanOrEqual(48)
    await expect(page.getByTestId('runbar-badge'), ws).toHaveText(/^(Ready|Cannot start)$/)
    const buttons = bar.getByRole('button')
    await expect(buttons.last(), ws).toHaveText('Stop motion')
    await expect(buttons.last(), ws).toBeEnabled()
    for (const name of ['Park', 'Skip', 'Refocus']) await expect(bar.getByRole('button', { name: new RegExp(`^${name}`) }), ws).toHaveCount(0)
    expect((await overflowing(page)).filter((o) => !o.clippedBy), ws).toEqual([])
  }
})

test('a phone has the compact bar under every screen but Glance (its card has the buttons), and no Start', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone project only')
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
  await expect(page.getByTestId('runbar')).toHaveCount(0)
  for (const d of ['live', 'run', 'alerts', 'more']) {
    await page.getByTestId(`ds-nav-${d}`).click()
    await expect(page.getByTestId('runbar'), d).toBeVisible()
    await expect(page.getByTestId('runbar-badge'), d).toHaveText('Idle')
    await expect(page.getByTestId('plan-start'), d).toHaveCount(0)
    await expect(page.getByTestId('ds-stop-motion'), d).toBeEnabled()
  }
})
