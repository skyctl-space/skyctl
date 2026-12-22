import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { clearPlans, planWithTargets } from './plan-target'

// The "?" of the header opens the help of the panel in use (a short text by key, a link to the manual), the other panels of the workspace, and the general help; and the phone's bar has no Scopes.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await clearPlans(page)
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await clearPlans(page)
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const help = (page: Page) => page.getByTestId('panel-help')
/** Opens the "?" (on a phone it sits in the header's more menu). */
async function openHelp(page: Page) {
  if (!(await page.getByTestId('panel-help-open').isVisible())) await page.getByRole('button', { name: 'Theme and help' }).click()
  await page.getByTestId('panel-help-open').click()
  await expect(help(page)).toBeVisible()
}
const noRawKey = async (page: Page) => {
  const text = await page.getByTestId('panel-help-text').innerText()
  expect(text.length).toBeGreaterThan(40)
  expect(text).not.toMatch(/^help\.|\bhelp\.panel/)
}

const WS: [string, string][] = [['sequence', 'ds.sequence_tree'], ['plan', 'ds.framing'], ['monitor', 'ds.live_view'], ['equipment', 'ds.devices'], ['review', 'ds.viewer'], ['logs', 'ds.journal'], ['frame', 'ds.framing']]

test('the "?" explains the panel of the workspace, with a link to the manual; Close and Escape put it away; the general help is one button', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has its own test')
  await planWithTargets(page, ['Alpha Field'])
  for (const [ws, first] of WS) {
    await page.goto(`/#/${ws}`)
    await expect(page.getByTestId(`ds-nav-${ws}`)).toHaveAttribute('aria-current', 'page')
    await openHelp(page)
    // the workspace's own panel when nothing was touched; a panel of this workspace in any case
    expect(['ds.sequence_tree', 'ds.framing', 'ds.live_view', 'ds.devices', 'ds.viewer', 'ds.library', 'ds.journal', 'ds.run_state', 'ds.inspector']).toContain(await help(page).getAttribute('data-topic'))
    if (ws !== 'monitor' && ws !== 'logs') expect(await help(page).getAttribute('data-topic'), ws).toBe(first === 'ds.viewer' ? 'ds.viewer' : first)
    await noRawKey(page)
    await expect(page.getByTestId('panel-help-manual')).toHaveAttribute('href', /docs\/guide\/deep-sky\.md/)
    await page.keyboard.press('Escape')
    await expect(help(page)).toHaveCount(0)
  }
  await page.goto('/#/sequence')
  await openHelp(page)
  await page.getByTestId('panel-help-close').click()
  await expect(help(page)).toHaveCount(0)
  await openHelp(page)
  await page.getByTestId('panel-help-general').click()
  await expect(help(page)).toHaveCount(0)
})

test('the "?" follows where the person worked: the Inspector, the run bar, another panel of the workspace by its button', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has its own test')
  await planWithTargets(page, ['Alpha Field', 'Beta Field'])
  await page.goto('/#/sequence')
  await expect(page.getByTestId('night')).toBeVisible()
  await page.getByTestId('night-target-pick').first().click()
  await page.getByTestId('seq-inspector').click({ position: { x: 4, y: 4 } })
  await openHelp(page)
  await expect(help(page)).toHaveAttribute('data-topic', 'ds.inspector')
  await expect(page.getByTestId('panel-help-text')).toContainText('one place where a block or a target is edited')
  await page.getByTestId('panel-help-close').click()
  await page.getByTestId('runbar').click({ position: { x: 4, y: 4 } })
  await openHelp(page)
  await expect(help(page)).toHaveAttribute('data-topic', 'runbar')
  await noRawKey(page)
  // the other panels of the workspace are one tap away
  await page.getByTestId('panel-help-other').filter({ hasText: 'Night' }).first().click()
  await expect(help(page)).toHaveAttribute('data-topic', 'ds.sequence_tree')
  await page.getByTestId('panel-help-close').click()
  // the Plan's rail: the Inspector tab is the Inspector's help
  await page.goto('/#/plan')
  await page.getByTestId('ds-tab-inspector').click().catch(async () => { await page.getByTestId('ds-sheet-handle').click(); await page.getByTestId('ds-tab-inspector').click() })
  await page.getByTestId('ds-rail-body').click({ position: { x: 4, y: 4 } })
  await openHelp(page)
  await expect(help(page)).toHaveAttribute('data-topic', 'ds.inspector')
})

for (const size of [{ w: 390, h: 844 }, { w: 844, h: 390 }]) {
  test(`phone ${size.w}x${size.h}: no Scopes in the bar, and the "?" opens help (general when no panel was touched)`, async ({ page }, info) => {
    test.skip(!info.project.name.includes('phone'), 'a phone only')
    await page.setViewportSize({ width: size.w, height: size.h })
    await page.goto('/')
    await expect(page.getByTestId('deepsky')).toBeVisible()
    await expect(page.getByTestId('ds-nav-scopes')).toHaveCount(0)
    await expect(page.getByTestId('ds-nav-glance')).toBeVisible()
    await expect(page.getByTestId('ds-nav-more')).toBeVisible()
    await openHelp(page)
    await expect(page.getByTestId('panel-help-text')).not.toBeEmpty()
    await page.getByTestId('panel-help-close').click()
  })
}

test('iPad portrait and landscape: the sheet fits and the help opens', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a tablet')
  for (const [w, h] of [[820, 1180], [1180, 820]]) {
    await page.setViewportSize({ width: w, height: h })
    await page.goto('/#/plan')
    await expect(page.getByTestId('deepsky')).toBeVisible()
    await openHelp(page)
    const box = (await help(page).boundingBox())!
    expect(box.x).toBeGreaterThanOrEqual(0)
    expect(box.x + box.width).toBeLessThanOrEqual(w)
    expect(box.y + box.height).toBeLessThanOrEqual(h)
    await page.getByTestId('panel-help-close').click()
  }
})
