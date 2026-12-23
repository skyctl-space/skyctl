import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The deep-sky top bar (slice T1, docs/project/deep-sky/visual/02-topbar.html): the rig, the night clock, and a chip only when something is not normal.
const setMode = (page: Page, mode: string) => page.request.put('/api/box', { data: { mode } })

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await setMode(page, 'deepsky')
  await page.request.put('/api/site', { data: { latitude: 40, longitude: -3 } })
  await page.goto('/')
  await expect(page.getByTestId('deepsky')).toBeVisible()
})
test.afterEach(async ({ page }) => {
  await page.request.delete('/api/optics/setups/T1%20scope').catch(() => {})
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done' } })
  await setMode(page, 'solar')
})

test('the rig and the night are shown, and nothing that is fine', async ({ page }, info) => {
  const phone = info.project.name.includes('phone')
  const bar = page.locator('[data-slot=topbar]')
  await expect(page.getByTestId('rig')).toContainText('No optical setup')
  await expect(page.getByTestId('night-time')).toHaveText(/\d{1,2}:\d{2}/)
  await expect(bar).not.toContainText(/Online|In control|Deep sky/)
  await expect(page.getByTestId('ds-link')).toHaveCount(0)
  if (!phone) {
    await expect(page.getByTestId('night-sentence')).toHaveText(/(Dark .+ – .+|No dark tonight) · Moon \d+ %/)
    await expect(page.getByTestId('night-band')).toBeVisible()
    // mark and rig are text; the controls are help, theme and the gear
    await expect(bar.getByRole('button')).toHaveCount(3)
  } else {
    await expect(page.getByTestId('night-band')).toHaveCount(0)
    await expect(bar.getByRole('button')).toHaveCount(2)
  }
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('the rig is named after the optical setup in use', async ({ page }) => {
  const r = await page.request.put('/api/optics/setups/T1%20scope', { data: { focal_length_mm: 400, aperture_mm: 80 } })
  expect(r.ok()).toBeTruthy()
  await page.request.post('/api/optics/setups/T1%20scope/apply')
  await expect(page.getByTestId('rig').locator('b')).toHaveText('T1 scope')
})

test('a second screen is said, and a lost link', async ({ page, context }, info) => {
  const phone = info.project.name.includes('phone')
  if (!phone) {
    const other = await context.newPage()
    await other.goto('/')
    await expect(page.getByTestId('ds-watching')).toContainText('watching')
    await other.close()
    await expect(page.getByTestId('ds-watching')).toHaveCount(0)
  }
  // the status socket closes and stays closed: the page says so in one chip
  await page.routeWebSocket(/\/ws/, (ws) => ws.close())
  await page.route('**/api/status', (r) => r.abort())
  await page.reload()
  await expect(page.getByTestId('ds-link')).toContainText('Connection lost')
})

test('in the red theme the top bar has no green and no blue', async ({ page }) => {
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'red' } })
  await page.reload()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'red')
  await expect(page.getByTestId('night-time')).toHaveText(/\d{1,2}:\d{2}/)
  const bad = await page.locator('[data-slot=topbar]').evaluate((bar) => [bar, ...bar.querySelectorAll('*')].flatMap((el) => {
    const cs = getComputedStyle(el)
    const border = parseFloat(cs.borderTopWidth) > 0 ? cs.borderTopColor : ''
    return [el.childElementCount || el.textContent ? cs.color : '', cs.backgroundColor, cs.backgroundImage, border].flatMap((v) => v.match(/rgba?\([^)]*\)/g) ?? [])
      .filter((c) => { const [, g, b, a = 1] = c.match(/[\d.]+/g)!.map(Number); return (g > 0 || b > 0) && a > 0 })
      .map((c) => `${el.tagName}.${el.getAttribute('class')} ${c}`)
  }))
  expect(bad).toEqual([])
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
})
